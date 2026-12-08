//! Official account, local pairing control, and encrypted remote transport.
//!
//! No global services start on import. All network endpoints and credentials are explicit.
//! The NSH UI can run blocking operations on its existing worker and publish the typed state.

pub mod account;
pub mod bridge;
pub mod channel;
pub mod cloud;
pub mod configuration;
pub mod host;
pub mod ledger;
pub mod lifecycle;
pub mod runtime;
pub mod secrets;
mod service;

// Reuse the pinned, pure wire implementation directly, including its upstream vector tests.
// This is a read-only source dependency, not a second Host or a fork of its business logic.
// Apache-2.0: see official-electron/LICENSE and NOTICE. Keep the snapshot with this workspace.
#[rustfmt::skip]
#[path = "../../../official-electron/host/src/remote/crypto.rs"]
pub mod protocol;

use anyhow::{Result, bail, ensure};
use reqwest::Url;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Official baseline that this adapter implements; independent of the NSH engine version.
pub const APP_HEADER: &str = "desktop/2.56.0; minHost=2.26.0";

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(i64::MAX)
}

pub(crate) fn http_client(timeout: Duration) -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(timeout)
        .build()?)
}

pub(crate) fn loopback(url: &Url) -> bool {
    url.host_str()
        .and_then(|h| h.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok())
        .is_some_and(|ip| ip.is_loopback())
}

/// HTTPS in normal use; plaintext is allowed only on a literal loopback address for isolated tests.
pub(crate) fn endpoint(raw: &str) -> Result<Url> {
    let mut url = Url::parse(raw)?;
    ensure!(
        url.username().is_empty() && url.password().is_none(),
        "URL credentials are forbidden"
    );
    ensure!(
        url.fragment().is_none() && url.query().is_none(),
        "base URL cannot have query or fragment"
    );
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback(&url)) {
        bail!("HTTPS is required outside literal loopback addresses");
    }
    ensure!(
        url.path() == "/" || url.path().is_empty(),
        "base URL must have no path"
    );
    url.set_path("/");
    Ok(url)
}

pub(crate) fn response_json(response: reqwest::blocking::Response) -> Result<serde_json::Value> {
    let status = response.status();
    // Never include server-controlled bodies, tokens, or response headers in errors/logs.
    ensure!(
        status.is_success(),
        "service refused request (HTTP {})",
        status.as_u16()
    );
    use std::io::Read as _;
    let mut bytes = Vec::new();
    response
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 16 * 1024 * 1024,
        "service response too large"
    );
    if bytes.is_empty() {
        return Ok(serde_json::json!({}));
    }
    serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("service returned invalid JSON"))
}
