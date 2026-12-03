//! Local-only control of the official Host's existing account/pairing/relay methods.
//! Owning an account does not grant a phone access; decisions are always explicit.

use super::secrets::Secret;
use super::{endpoint, http_client, loopback, response_json};
use anyhow::{Result, ensure};
use reqwest::{Url, blocking::Client};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone)]
pub struct LocalHost {
    client: Client,
    base: Url,
    token: Secret,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    pub user_id: String,
    pub email: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    pub enabled: bool,
    pub url: Option<String>,
    pub token_set: bool,
    pub registered: bool,
    pub connected: bool,
    pub owner: Option<Owner>,
    pub last_error: Option<String>,
    pub approval: String,
    pub relay: String,
    pub can_join_account: bool,
    pub joins_account_on_enable: bool,
}

// No Debug: the one-time pairing URL is a short-lived capability, displayed only to the user.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingOffer {
    pub pairing_url: String,
    pub urls: Vec<String>,
    pub expires_at: i64,
    pub short_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingRequest {
    pub request_id: String,
    pub device_name: String,
    pub platform: String,
    pub email: Option<String>,
    pub code: String,
    pub can_join: bool,
    pub phone_only: bool,
    pub removes: Vec<String>,
    pub expires_at: i64,
}

#[derive(Clone, Copy, Debug)]
pub enum PairingDecision {
    Decline,
    PhoneOnly,
    JoinAccount,
}

impl LocalHost {
    /// Accepts literal loopback only and never follows redirects with the Host token.
    pub fn new(base: &str, token: Secret) -> Result<Self> {
        let base = endpoint(base)?;
        ensure!(
            loopback(&base),
            "local Host control requires a literal loopback address"
        );
        ensure!(!token.expose().trim().is_empty(), "Host token is missing");
        Ok(Self {
            client: http_client(Duration::from_secs(30))?,
            base,
            token,
        })
    }

    /// Called only when the app explicitly starts local control. Tests pass new() explicit values.
    pub fn from_env() -> Result<Self> {
        let port = std::env::var("CODYNC_PORT").unwrap_or_else(|_| "19222".into());
        let base =
            std::env::var("CODYNC_URL").unwrap_or_else(|_| format!("http://127.0.0.1:{port}"));
        // Validate the destination before opening any token file.
        let parsed = endpoint(&base)?;
        ensure!(loopback(&parsed), "local Host control requires loopback");
        let token = if let Ok(token) = std::env::var("CODYNC_TOKEN") {
            token
        } else {
            let path = std::env::var_os("CODYNC_TOKEN_FILE")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("CODYNC_HOME").map(|p| PathBuf::from(p).join("token")))
                .unwrap_or_else(|| {
                    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                        .join(".codync/token")
                });
            std::fs::read_to_string(path).map_err(|_| anyhow::anyhow!("cannot read Host token"))?
        };
        Self::new(&base, Secret::new(token.trim().to_owned()))
    }

    pub fn call(&self, method: &str, body: Value) -> Result<Value> {
        ensure!(
            !method.is_empty() && method.bytes().all(|b| b.is_ascii_alphanumeric()),
            "invalid Host method"
        );
        response_json(
            self.client
                .post(self.base.join(&format!("api/{method}"))?)
                .bearer_auth(self.token.expose())
                .json(&body)
                .send()
                .map_err(|_| anyhow::anyhow!("Host is unreachable"))?,
        )
    }
    pub fn cloud_status(&self) -> Result<CloudStatus> {
        Ok(serde_json::from_value(
            self.call("cloudStatus", json!({}))?,
        )?)
    }
    pub fn pairing(&self, short_code: bool) -> Result<PairingOffer> {
        Ok(serde_json::from_value(
            self.call("pairing", json!({"shortCode": short_code}))?,
        )?)
    }
    pub fn pairing_requests(&self) -> Result<Vec<PairingRequest>> {
        #[derive(Deserialize)]
        struct Pending {
            requests: Vec<PairingRequest>,
        }
        Ok(serde_json::from_value::<Pending>(self.call("pairingRequests", json!({}))?)?.requests)
    }
    /// UI must show request.code and request.removes before calling with a user's decision.
    pub fn decide_pairing(&self, request_id: &str, decision: PairingDecision) -> Result<()> {
        let body = match decision {
            PairingDecision::Decline => json!({"requestId": request_id, "approve": false}),
            PairingDecision::PhoneOnly => {
                json!({"requestId": request_id, "approve": true, "join": false})
            }
            PairingDecision::JoinAccount => {
                json!({"requestId": request_id, "approve": true, "join": true})
            }
        };
        self.call("decidePairing", body)?;
        Ok(())
    }
    pub fn set_cloud_enabled(&self, enabled: bool) -> Result<CloudStatus> {
        Ok(serde_json::from_value(
            self.call("setCloud", json!({"enabled": enabled}))?,
        )?)
    }
    /// None for token preserves the token, Some("") clears it, as in the official API.
    pub fn set_relay(&self, url: &str, token: Option<&Secret>) -> Result<CloudStatus> {
        if !url.is_empty() {
            endpoint(url)?;
        }
        let mut body = json!({"url": url});
        if let Some(token) = token {
            body["token"] = token.expose().into();
        }
        Ok(serde_json::from_value(self.call("setCloudUrl", body)?)?)
    }
    pub fn devices(&self) -> Result<Vec<Value>> {
        Ok(self.call("devices", json!({}))?["devices"]
            .as_array()
            .cloned()
            .unwrap_or_default())
    }
    pub fn revoke_device(&self, key: &str) -> Result<()> {
        self.call("revokeDevice", json!({"key": key}))?;
        Ok(())
    }
    pub fn access_requests(&self) -> Result<Value> {
        self.call("accessRequests", json!({}))
    }
    pub fn decide_access(&self, request_id: &str, approve: bool) -> Result<()> {
        self.call(
            "decideAccessRequest",
            json!({"requestId": request_id, "approve": approve}),
        )?;
        Ok(())
    }
    pub fn join_would_remove(&self, user_id: &str) -> Result<Value> {
        self.call("joinWouldRemove", json!({"userId": user_id}))
    }
}
