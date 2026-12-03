//! Signed Codync Cloud API, device identity, and explicit Host claim flow.

use super::host::LocalHost;
use super::secrets::{Secret, SecretStore};
use super::{APP_HEADER, endpoint, http_client, now_ms, protocol, response_json};
use anyhow::{Result, ensure};
use ed25519_dalek::SigningKey;
use reqwest::{Method, Url, blocking::Client};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

pub struct DeviceIdentity {
    key: SigningKey,
}
impl DeviceIdentity {
    /// A fresh ephemeral identity (tests, or a session that explicitly doesn't persist).
    pub fn generate() -> Self {
        Self::from_seed(protocol::random())
    }
    pub fn from_seed(seed: [u8; 32]) -> Self {
        Self {
            key: SigningKey::from_bytes(&seed),
        }
    }
    pub fn load_or_create(store: &dyn SecretStore, user_id: &str) -> Result<Self> {
        ensure!(!user_id.is_empty(), "account identity is required");
        let name = Self::store_name(user_id);
        let seed = match store.get(&name)? {
            Some(saved) => Zeroizing::new(protocol::unb64_n::<32>(saved.expose())?),
            None => {
                let seed = Zeroizing::new(protocol::random::<32>());
                store.put(&name, &Secret::new(protocol::b64(seed.as_ref())))?;
                seed
            }
        };
        Ok(Self::from_seed(*seed))
    }
    pub fn drop_saved(store: &dyn SecretStore, user_id: &str) -> Result<()> {
        store.delete(&Self::store_name(user_id))
    }
    fn store_name(user_id: &str) -> String {
        format!(
            "device/{}",
            protocol::b64(&protocol::sha256(&[user_id.as_bytes()]))
        )
    }
    pub fn public_key(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }
    pub fn public_key_b64(&self) -> String {
        protocol::b64(&self.public_key())
    }
    pub(crate) fn sign(&self, bytes: &[u8]) -> [u8; 64] {
        protocol::sign(&self.key, bytes)
    }
    pub fn signature_header(&self, method: &str, url: &Url, body: &[u8]) -> String {
        self.signature_at(
            method,
            url,
            body,
            now_ms(),
            &protocol::b64(&protocol::random::<16>()),
        )
    }
    pub fn signature_at(
        &self,
        method: &str,
        url: &Url,
        body: &[u8],
        ts: i64,
        nonce: &str,
    ) -> String {
        // Url preserves the encoded path/query that reqwest/tungstenite sends.
        let authority = &url[url::Position::BeforeHost..url::Position::AfterPort];
        let path_query = &url[url::Position::BeforePath..url::Position::AfterQuery];
        let input = protocol::request_sig_input(method, authority, path_query, ts, nonce, body);
        protocol::request_sig_header(&self.key, ts, nonce, &input)
    }
}

#[derive(Clone)]
pub struct CloudClient {
    client: Client,
    base: Url,
    token: Secret,
    identity: Arc<DeviceIdentity>,
}
impl CloudClient {
    pub fn new(base: &str, session_jwt: Secret, identity: Arc<DeviceIdentity>) -> Result<Self> {
        ensure!(
            !session_jwt.expose().is_empty(),
            "account session is missing"
        );
        Ok(Self {
            client: http_client(Duration::from_secs(20))?,
            base: endpoint(base)?,
            token: session_jwt,
            identity,
        })
    }
    pub fn identity(&self) -> &Arc<DeviceIdentity> {
        &self.identity
    }
    pub fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        signed: bool,
    ) -> Result<Value> {
        ensure!(
            path.starts_with("v1/")
                && !path.contains("..")
                && !path.contains(['?', '#', '\\', '%']),
            "invalid cloud API path"
        );
        let url = self.base.join(path)?;
        ensure!(
            url.origin() == self.base.origin(),
            "cloud request escaped its origin"
        );
        let payload = body
            .map(serde_json::to_vec)
            .transpose()?
            .unwrap_or_default();
        let mut request = self
            .client
            .request(method.clone(), url.clone())
            .bearer_auth(self.token.expose())
            .header("Codync-App", APP_HEADER);
        if signed {
            request = request.header(
                "Codync-Sig",
                self.identity
                    .signature_header(method.as_str(), &url, &payload),
            );
        }
        if body.is_some() {
            request = request
                .header("Content-Type", "application/json")
                .body(payload);
        }
        response_json(
            request
                .send()
                .map_err(|_| anyhow::anyhow!("Codync cloud is unreachable"))?,
        )
    }
    pub fn register_device(&self, name: &str, platform: &str) -> Result<Value> {
        ensure!(
            !name.trim().is_empty() && matches!(platform, "macos" | "windows" | "linux"),
            "invalid device identity"
        );
        self.request(Method::POST, "v1/devices", Some(&json!({"deviceKey": self.identity.public_key_b64(), "name": name, "platform": platform})), true)
    }
    pub fn computers(&self) -> Result<Value> {
        self.request(Method::GET, "v1/computers", None, true)
    }
    pub fn revoke_this_device(&self) -> Result<()> {
        let response = self.request(Method::GET, "v1/devices", None, false)?;
        let own_key = self.identity.public_key_b64();
        for device in response["devices"].as_array().into_iter().flatten() {
            if device["deviceKey"] == own_key {
                let id = device["deviceId"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("invalid device response"))?;
                self.request(Method::DELETE, &format!("v1/devices/{id}"), None, false)?;
            }
        }
        Ok(())
    }
    /// Call only after the UI has shown join_would_remove and received the user's decision.
    /// This does not move a computer out of another account or change its approval policy.
    pub fn claim_local_host(&self, host: &LocalHost, user_id: &str) -> Result<Value> {
        let status = host.cloud_status()?;
        ensure!(
            status.enabled && status.relay == "codync",
            "enable the Codync cloud before claiming"
        );
        ensure!(
            status
                .url
                .as_deref()
                .is_some_and(|raw| endpoint(raw).is_ok_and(|url| url == self.base)),
            "Host and account use different clouds"
        );
        ensure!(
            status
                .owner
                .as_ref()
                .is_none_or(|owner| owner.user_id == user_id),
            "computer belongs to another account"
        );
        let challenge = self.request(Method::POST, "v1/claims", Some(&json!({})), false)?;
        let claim_id = challenge["claimId"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("invalid claim response"))?;
        let nonce = challenge["nonce"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("invalid claim nonce"))?;
        let signed = host.call(
            "claimSign",
            json!({"claimId": claim_id, "nonce": nonce, "userId": user_id}),
        )?;
        self.request(
            Method::POST,
            &format!("v1/claims/{claim_id}/complete"),
            Some(&signed),
            false,
        )
    }
}
