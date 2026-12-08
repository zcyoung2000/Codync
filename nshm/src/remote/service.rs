use super::{endpoint, http_client, loopback, secrets::Secret};
use anyhow::{Result, bail, ensure};
use reqwest::{Method, Url, blocking::Client};
use serde_json::Value;
use std::io::Read;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub(super) struct Refusal;

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Remote service refused this operation")
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone)]
pub(super) struct Host {
    base: Url,
    token: Secret,
    client: Client,
}

impl Host {
    pub(super) fn new(base: &str, token: Secret) -> Result<Self> {
        let base = endpoint(base)?;
        ensure!(
            loopback(&base),
            "Remote management needs a literal loopback Host"
        );
        ensure!(!token.expose().trim().is_empty(), "Host token absent");
        Ok(Self {
            base,
            token,
            client: http_client(Duration::from_secs(20))?,
        })
    }

    pub(super) fn call(&self, method: &str, body: &Value, deadline: Instant) -> Result<Value> {
        ensure!(
            matches!(
                method,
                "hello"
                    | "cloudStatus"
                    | "devices"
                    | "accessRequests"
                    | "pairingRequests"
                    | "joinWouldRemove"
                    | "setCloud"
                    | "setCloudUrl"
                    | "setApproval"
                    | "setAssistants"
                    | "pairing"
                    | "decidePairing"
                    | "decideAccessRequest"
                    | "revokeDevice"
                    | "unclaim"
                    | "claimSign"
            ),
            "Unsupported Remote Host method"
        );
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(
            !remaining.is_zero(),
            "Remote deadline expired before request"
        );
        let response = self
            .client
            .request(Method::POST, self.base.join(&format!("api/{method}"))?)
            .bearer_auth(self.token.expose())
            .json(body)
            .timeout(remaining.min(Duration::from_secs(20)))
            .send()
            .map_err(|_| anyhow::anyhow!("Remote Host request uncertain"))?;
        public_response(response)
    }
}

pub(super) fn public_response(response: reqwest::blocking::Response) -> Result<Value> {
    let status = response.status();
    if matches!(status.as_u16(), 400 | 401 | 403 | 404 | 409 | 422) {
        return Err(Refusal.into());
    }
    ensure!(status.is_success(), "Remote service response uncertain");
    let mut bytes = Vec::new();
    response.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 4 * 1024 * 1024,
        "Remote response exceeds budget"
    );
    if bytes.is_empty() {
        return Ok(serde_json::json!({}));
    }
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("Remote response invalid"))?;
    if !value["error"].is_null() {
        bail!("Remote operation response uncertain");
    }
    Ok(value)
}
