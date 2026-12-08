//! Clerk native Frontend API, matching the official Electron account service.
//! Browser presentation and custom URL delivery belong to the native app. The callback
//! is accepted only after Clerk verifies it against the current sign-in resource.

use super::cloud::{CloudClient, DeviceIdentity};
use super::secrets::{Secret, SecretStore};
use super::{endpoint, http_client};
use anyhow::{Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use reqwest::{Method, Url, blocking::Client};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct AccountConfig {
    frontend: Url,
    pub cloud: String,
    callback: Url,
    pub bundle_id: String,
}
impl AccountConfig {
    /// The native build must register this callback with Clerk and its own URL handler.
    /// Never take over the installed official app's URL scheme.
    pub fn new(
        publishable_key: &str,
        cloud: &str,
        callback: &str,
        bundle_id: &str,
    ) -> Result<Self> {
        let payload = publishable_key
            .strip_prefix("pk_live_")
            .or_else(|| publishable_key.strip_prefix("pk_test_"))
            .ok_or_else(|| anyhow::anyhow!("invalid Clerk publishable key"))?;
        let decoded = STANDARD
            .decode(payload)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(payload))?;
        let host = std::str::from_utf8(&decoded)?
            .strip_suffix('$')
            .ok_or_else(|| anyhow::anyhow!("invalid Clerk key payload"))?;
        ensure!(
            !host.is_empty()
                && host.contains('.')
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.')),
            "invalid Clerk Frontend API hostname"
        );
        let frontend = endpoint(&format!("https://{host}"))?;
        Self::with_frontend(frontend, cloud, callback, bundle_id)
    }
    fn with_frontend(frontend: Url, cloud: &str, callback: &str, bundle_id: &str) -> Result<Self> {
        endpoint(cloud)?;
        let callback = Url::parse(callback)?;
        ensure!(
            !matches!(callback.scheme(), "http" | "https" | "file" | "javascript")
                && callback.host_str() == Some("callback")
                && callback.username().is_empty()
                && callback.password().is_none()
                && callback.port().is_none()
                && matches!(callback.path(), "" | "/")
                && callback.query().is_none()
                && callback.fragment().is_none(),
            "invalid native callback URL"
        );
        ensure!(!bundle_id.is_empty(), "native bundle identity is missing");
        Ok(Self {
            frontend,
            cloud: cloud.trim_end_matches('/').into(),
            callback,
            bundle_id: bundle_id.into(),
        })
    }
    /// Explicit fake Clerk endpoint; only a literal local address is accepted.
    pub fn loopback_test(frontend: &str, cloud: &str, callback: &str) -> Result<Self> {
        let url = endpoint(frontend)?;
        ensure!(
            super::loopback(&url),
            "test Clerk endpoint must be loopback"
        );
        Self::with_frontend(url, cloud, callback, "dev.codync.desktop.nsh.test")
    }
}

#[derive(Clone, Copy)]
pub enum Provider {
    Apple,
    Google,
    GitHub,
}
impl Provider {
    fn strategy(self) -> &'static str {
        match self {
            Self::Apple => "oauth_apple",
            Self::Google => "oauth_google",
            Self::GitHub => "oauth_github",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccountUser {
    pub id: String,
    pub image_url: Option<String>,
    pub primary_email_address_id: Option<String>,
    #[serde(default)]
    pub email_addresses: Vec<Email>,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Email {
    pub id: String,
    pub email_address: String,
}
#[derive(Clone, Deserialize)]
struct Session {
    id: String,
    status: String,
    user: Option<AccountUser>,
}
#[derive(Clone, Default, Deserialize)]
struct ClerkClient {
    #[serde(default)]
    sessions: Vec<Session>,
    last_active_session_id: Option<String>,
}

/// Contains a browser capability; do not put it in application logs.
pub struct BrowserSignIn {
    pub attempt: u64,
    pub url: String,
}
struct Attempt {
    generation: u64,
    resource_id: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CallbackOutcome {
    Ignored,
    SignedIn,
    VerificationRequired,
}

pub struct AccountSession {
    config: AccountConfig,
    http: Client,
    store: Arc<dyn SecretStore>,
    token: Option<Secret>,
    client: Option<ClerkClient>,
    generation: u64,
    attempt: Option<Attempt>,
    deadline: Option<Instant>,
}
struct ClerkRefusal(u16);
impl std::fmt::Debug for ClerkRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Clerk refusal (HTTP {})", self.0)
    }
}
impl std::fmt::Display for ClerkRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Clerk refused request (HTTP {})", self.0)
    }
}
impl std::error::Error for ClerkRefusal {}

struct Reply {
    response: Value,
    client: Option<Option<ClerkClient>>,
    token: Option<Option<Secret>>,
}

impl AccountSession {
    pub fn new(config: AccountConfig, store: Arc<dyn SecretStore>) -> Result<Self> {
        Ok(Self {
            config,
            http: http_client(Duration::from_secs(20))?,
            store,
            token: None,
            client: None,
            generation: 0,
            attempt: None,
            deadline: None,
        })
    }
    fn store_name(&self) -> String {
        format!(
            "clerk/{}/{}",
            self.config.frontend.host_str().unwrap_or_default(),
            self.config.bundle_id
        )
    }
    /// Network failures preserve the saved session token; only a verified Clerk refusal clears it.
    pub fn restore(&mut self) -> Result<()> {
        self.token = self.store.get(&self.store_name())?;
        if self.token.is_some()
            && let Err(error) = self.refresh()
        {
            if error
                .downcast_ref::<ClerkRefusal>()
                .is_some_and(|e| matches!(e.0, 401 | 403 | 404))
            {
                self.store.delete(&self.store_name())?;
                self.token = None;
                self.client = None;
            } else {
                return Err(error);
            }
        }
        Ok(())
    }
    pub fn user(&self) -> Option<&AccountUser> {
        self.active().and_then(|s| s.user.as_ref())
    }
    fn active(&self) -> Option<&Session> {
        let client = self.client.as_ref()?;
        client
            .sessions
            .iter()
            .find(|s| Some(&s.id) == client.last_active_session_id.as_ref() && s.status == "active")
    }
    fn exchange(
        &self,
        method: Method,
        path: &str,
        form: Option<&[(&str, &str)]>,
        nonce: Option<&str>,
    ) -> Result<Reply> {
        self.exchange_scoped(method, path, form, nonce, None)
    }
    fn exchange_scoped(
        &self,
        method: Method,
        path: &str,
        form: Option<&[(&str, &str)]>,
        nonce: Option<&str>,
        session_id: Option<&str>,
    ) -> Result<Reply> {
        ensure!(
            path.starts_with("v1/")
                && !path.contains("..")
                && !path.contains(['?', '#', '\\', '%']),
            "invalid Clerk path"
        );
        let mut url = self.config.frontend.join(path)?;
        url.query_pairs_mut().append_pair("_is_native", "true");
        if let Some(nonce) = nonce {
            url.query_pairs_mut()
                .append_pair("rotating_token_nonce", nonce);
        }
        if let Some(session_id) = session_id {
            url.query_pairs_mut()
                .append_pair("_clerk_session_id", session_id);
        }
        let mut req = self
            .http
            .request(method, url)
            .header("x-device-type", std::env::consts::OS)
            .header("x-app-version", "2.56.0")
            .header("x-bundle-id", &self.config.bundle_id);
        if let Some(deadline) = self.deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            ensure!(!remaining.is_zero(), "Account operation deadline expired");
            req = req.timeout(remaining.min(Duration::from_secs(20)));
        }
        if let Some(token) = &self.token {
            req = req.header("Authorization", token.expose());
        }
        if let Some(form) = form {
            req = req.form(form);
        }
        let res = req
            .send()
            .map_err(|_| anyhow::anyhow!("Clerk sign-in is unreachable"))?;
        let status = res.status();
        // Capture rotation but don't persist until the body and callback have been accepted.
        let token = res
            .headers()
            .get("authorization")
            .map(|h| h.to_str())
            .transpose()?
            .map(|raw| {
                let raw = raw.trim();
                if raw.is_empty() || raw.eq_ignore_ascii_case("bearer") {
                    None
                } else {
                    Some(Secret::new(raw))
                }
            });
        use std::io::Read as _;
        let mut bytes = Vec::new();
        res.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 1024 * 1024, "Clerk response too large");
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("Clerk returned invalid JSON"))?;
        // No server text or tokens in error output, including malicious proxy responses.
        if !status.is_success() {
            return Err(ClerkRefusal(status.as_u16()).into());
        }
        let client = value
            .get("client")
            .map(|v| {
                if v.is_null() {
                    Ok(None)
                } else {
                    serde_json::from_value(v.clone()).map(Some)
                }
            })
            .transpose()?;
        Ok(Reply {
            response: value.get("response").cloned().unwrap_or(value),
            client,
            token,
        })
    }
    fn accept(&mut self, reply: Reply) -> Result<Value> {
        if let Some(token) = reply.token {
            match &token {
                Some(token) => self.store.put(&self.store_name(), token)?,
                None => self.store.delete(&self.store_name())?,
            }
            self.token = token;
        }
        if let Some(client) = reply.client {
            self.client = client;
        }
        Ok(reply.response)
    }
    fn request(
        &mut self,
        method: Method,
        path: &str,
        form: Option<&[(&str, &str)]>,
    ) -> Result<Value> {
        let reply = self.exchange(method, path, form, None)?;
        self.accept(reply)
    }
    pub fn refresh(&mut self) -> Result<()> {
        let reply = self.exchange(Method::GET, "v1/client", None, None)?;
        let client = if reply.response.is_null() {
            None
        } else {
            Some(serde_json::from_value(reply.response.clone())?)
        };
        self.accept(reply)?;
        self.client = client;
        Ok(())
    }
    /// Return URL to the OS browser; store attempt for finish_callback. Replaces older waits.
    pub fn begin_sign_in(&mut self, provider: Provider) -> Result<BrowserSignIn> {
        self.cancel_sign_in();
        let strategy = provider.strategy();
        let callback = self.config.callback.as_str().to_owned();
        let form = [("strategy", strategy), ("redirect_url", callback.as_str())];
        let created = self.request(Method::POST, "v1/client/sign_ins", Some(&form))?;
        let id = created["id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Clerk sign-in resource missing"))?
            .to_owned();
        let prepared = self.request(
            Method::POST,
            &format!("v1/client/sign_ins/{id}/prepare_first_factor"),
            Some(&form),
        )?;
        let url = prepared["first_factor_verification"]["external_verification_redirect_url"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Clerk browser URL missing"))?;
        let parsed = Url::parse(url)?;
        ensure!(
            parsed.scheme() == "https"
                && parsed.username().is_empty()
                && parsed.password().is_none(),
            "Clerk browser URL must use HTTPS"
        );
        self.attempt = Some(Attempt {
            generation: self.generation,
            resource_id: id,
        });
        Ok(BrowserSignIn {
            attempt: self.generation,
            url: url.into(),
        })
    }
    pub fn cancel_sign_in(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.attempt = None;
    }
    pub fn finish_callback(&mut self, attempt: u64, callback: &str) -> Result<CallbackOutcome> {
        let Some(current) = &self.attempt else {
            return Ok(CallbackOutcome::Ignored);
        };
        if current.generation != attempt {
            return Ok(CallbackOutcome::Ignored);
        }
        let url = Url::parse(callback)?;
        if url.scheme() != self.config.callback.scheme()
            || url.host_str() != Some("callback")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || !matches!(url.path(), "" | "/")
            || url.fragment().is_some()
        {
            return Ok(CallbackOutcome::Ignored);
        }
        let nonces: Vec<_> = url
            .query_pairs()
            .filter(|(k, _)| k == "rotating_token_nonce")
            .map(|(_, v)| v.into_owned())
            .collect();
        if nonces.len() > 1 {
            return Ok(CallbackOutcome::Ignored);
        }
        let nonce = nonces.first().map(String::as_str);
        let resource_id = current.resource_id.clone();
        let reply = self.exchange(
            Method::GET,
            &format!("v1/client/sign_ins/{resource_id}"),
            None,
            nonce,
        )?;
        let value = &reply.response;
        // Exactly the current resource, verified by Clerk using this attempt's device token and nonce.
        if value["id"] != resource_id {
            return Ok(CallbackOutcome::Ignored);
        }
        let transferable = ["first_factor_verification", "second_factor_verification"]
            .iter()
            .any(|factor| value[factor]["status"] == "transferable");
        let accepted = value["status"] == "complete"
            || value["status"] == "needs_second_factor"
            || transferable
            || ["first_factor_verification", "second_factor_verification"]
                .iter()
                .any(|factor| !value[factor]["error"].is_null());
        if !accepted {
            return Ok(CallbackOutcome::Ignored);
        }
        let status = value["status"].as_str().unwrap_or_default().to_owned();
        self.accept(reply)?;
        self.attempt = None;
        if transferable && nonce.is_none() {
            let sign_up = self.request(
                Method::POST,
                "v1/client/sign_ups",
                Some(&[("transfer", "true")]),
            )?;
            if sign_up["status"] != "complete" {
                return Ok(CallbackOutcome::VerificationRequired);
            }
        } else if status != "complete" {
            return Ok(CallbackOutcome::VerificationRequired);
        }
        self.refresh()?;
        Ok(if self.user().is_some() {
            CallbackOutcome::SignedIn
        } else {
            CallbackOutcome::VerificationRequired
        })
    }
    pub fn session_token(&mut self) -> Result<Secret> {
        let id = self
            .active()
            .ok_or_else(|| anyhow::anyhow!("sign in before requesting an account token"))?
            .id
            .clone();
        let value = self.request(
            Method::POST,
            &format!("v1/client/sessions/{id}/tokens"),
            None,
        )?;
        let jwt = value["jwt"]
            .as_str()
            .filter(|jwt| !jwt.is_empty())
            .ok_or_else(|| anyhow::anyhow!("Clerk session token missing"))?;
        Ok(Secret::new(jwt))
    }
    /// Obtains this verified account's signing identity without minting a Cloud JWT.
    pub fn device_identity(&self) -> Result<Arc<DeviceIdentity>> {
        let user = self
            .user()
            .ok_or_else(|| anyhow::anyhow!("sign in first"))?;
        Ok(Arc::new(DeviceIdentity::load_or_create(
            self.store.as_ref(),
            &user.id,
        )?))
    }
    pub fn cloud_url(&self) -> &str {
        &self.config.cloud
    }
    pub fn cloud_client(&mut self) -> Result<CloudClient> {
        let user_id = self
            .user()
            .ok_or_else(|| anyhow::anyhow!("sign in first"))?
            .id
            .clone();
        let token = self.session_token()?;
        ensure!(
            self.user().is_some_and(|user| user.id == user_id),
            "account changed while requesting a session token"
        );
        let identity = self.device_identity()?;
        CloudClient::new(&self.config.cloud, token, identity)
    }
    /// Revoke this NSH install's device before dropping its key. If a network step fails,
    /// keep state so the UI can show the failure and retry; never reuse a known revoked key.
    pub fn sign_out(&mut self) -> Result<()> {
        self.cancel_sign_in();
        let Some(active) = self.active() else {
            bail!("account is not signed in");
        };
        let id = active.id.clone();
        let user_id = active
            .user
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("account user is missing"))?
            .id
            .clone();
        let cloud = self.cloud_client()?;
        cloud.revoke_this_device()?;
        DeviceIdentity::drop_saved(self.store.as_ref(), &user_id)?;
        self.request(
            Method::POST,
            &format!("v1/client/sessions/{id}/remove"),
            None,
        )?;
        self.store.delete(&self.store_name())?;
        self.token = None;
        self.client = None;
        Ok(())
    }

    pub fn delete_account(&mut self) -> Result<()> {
        let active = self
            .active()
            .ok_or_else(|| anyhow::anyhow!("account is not signed in"))?;
        let session_id = active.id.clone();
        let user_id = active
            .user
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("account user is missing"))?
            .id
            .clone();
        let reply = self.exchange_scoped(Method::DELETE, "v1/me", None, None, Some(&session_id))?;
        self.accept(reply)?;
        self.cancel_sign_in();
        self.client = None;
        self.token = None;
        DeviceIdentity::drop_saved(self.store.as_ref(), &user_id)?;
        self.store.delete(&self.store_name())?;
        Ok(())
    }

    pub(crate) fn sign_out_native(&mut self) -> Result<()> {
        let active = self
            .active()
            .ok_or_else(|| anyhow::anyhow!("Account is not signed in"))?;
        let session = active.id.clone();
        let user = active
            .user
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Account user is missing"))?
            .id
            .clone();
        self.cancel_sign_in();
        self.request(
            Method::POST,
            &format!("v1/client/sessions/{session}/remove"),
            None,
        )?;
        self.client = None;
        self.token = None;
        DeviceIdentity::drop_saved(self.store.as_ref(), &user)?;
        self.store.delete(&self.store_name())?;
        Ok(())
    }

    pub(crate) fn set_deadline(&mut self, deadline: Instant) {
        self.deadline = Some(deadline);
    }
}
