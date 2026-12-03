//! Opt-in actual official Host / official private Relay protocol round trips.
//! All data, identities and bearer/registration tokens belong to throwaway test processes.
//! No real account, Keychain or iPhone is involved.

use codync_nshm::remote::{
    channel::{Channel, PinnedComputer},
    cloud::DeviceIdentity,
    host::{LocalHost, PairingDecision},
    protocol,
    runtime::{RemoteOperation, RemoteRuntime},
    secrets::{MemorySecrets, Secret},
};
use serde_json::json;
use std::collections::BTreeMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
fn wait(mut condition: impl FnMut() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(
            start.elapsed() < Duration::from_secs(25),
            "isolated service did not become ready"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
struct Host {
    api: LocalHost,
    base: String,
    _process: Process,
    _home: TempDir,
}
impl Host {
    fn start(relay: Option<(&str, &str)>) -> Self {
        let home = tempfile::Builder::new()
            .prefix("codync-nsh-remote-test-")
            .tempdir()
            .unwrap();
        // Disable telemetry before the Host opens its temporary database. This is the public kv schema.
        let status = Command::new("python3").args(["-c", "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('CREATE TABLE kv(k TEXT PRIMARY KEY,v TEXT NOT NULL)'); c.execute(\"INSERT INTO kv VALUES('analytics_enabled','false')\"); c.commit()"])
            .arg(home.path().join("codync.db")).status().unwrap();
        assert!(status.success());
        let port = port();
        let base = format!("http://127.0.0.1:{port}");
        let binary = std::env::var_os("CODYNC_TEST_HOST_BIN")
            .unwrap_or_else(|| "/opt/homebrew/bin/codync-host".into());
        let mut command = Command::new(binary);
        command
            .env_clear()
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
            .env("HOME", home.path())
            .env("CODYNC_HOME", home.path())
            .env(
                "CODYNC_CLOUD_URL",
                relay.map_or("http://127.0.0.1:1", |r| r.0),
            )
            .args(["serve", "--bind", "127.0.0.1", "--port", &port.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some((_, token)) = relay {
            command.env("CODYNC_CLOUD_TOKEN", token);
        } else {
            command.env("CODYNC_CLOUD", "off");
        }
        let process = Process(command.spawn().unwrap());
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(1))
            .no_proxy()
            .build()
            .unwrap();
        wait(|| {
            home.path().join("token").exists() && http.get(format!("{base}/health")).send().is_ok()
        });
        let token = std::fs::read_to_string(home.path().join("token")).unwrap();
        let api = LocalHost::new(&base, Secret::new(token.trim())).unwrap();
        Self {
            api,
            base,
            _process: process,
            _home: home,
        }
    }
}

struct Desktop(RemoteRuntime);
impl Drop for Desktop {
    fn drop(&mut self) {
        self.0.close_and_join();
    }
}
fn remote_action(runtime: &RemoteRuntime, operation: RemoteOperation) {
    let id = runtime.submit(operation).unwrap();
    wait(|| runtime.snapshot().replies.contains_key(&id));
    let reply = runtime.snapshot().replies[&id].clone();
    assert!(reply.succeeded, "{reply:?}");
    runtime.acknowledge(id);
}

fn round_trip(host: &Host, relay: Option<&str>) {
    let desktop = Desktop(RemoteRuntime::new(
        host.api.clone(),
        Arc::new(MemorySecrets::default()),
    ));
    remote_action(&desktop.0, RemoteOperation::RefreshLocal);
    let hello = host.api.call("hello", json!({})).unwrap();
    let computer = PinnedComputer::new(
        hello["computerId"].as_str().unwrap(),
        hello["signKey"].as_str().unwrap(),
    )
    .unwrap();
    let identity = DeviceIdentity::generate();
    assert!(host.api.devices().unwrap().is_empty());
    assert!(
        Channel::direct(&host.base, &computer, &identity, false).is_err(),
        "unpaired device cannot authenticate"
    );
    remote_action(
        &desktop.0,
        RemoteOperation::PairingOffer { short_code: false },
    );
    let offer = desktop.0.snapshot().pairing_offer.unwrap();
    let url = reqwest::Url::parse(&offer.pairing_url).unwrap();
    let query: BTreeMap<_, _> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let code = query.get("code").unwrap();
    let dial = |pair: bool| match relay {
        Some(relay) => Channel::relay(relay, &computer, &identity, pair.then_some(code.as_str())),
        None => Channel::direct(&host.base, &computer, &identity, pair),
    };
    // Asking alone never creates a device. Declining preserves that invariant.
    let mut declined = if relay.is_some() {
        // An offer is local state first; the signed ACL reaches the relay asynchronously.
        let mut connected = None;
        wait(|| {
            connected = dial(true).ok();
            connected.is_some()
        });
        connected.unwrap()
    } else {
        dial(true).unwrap()
    };
    declined
        .request(
            "pair",
            json!({"code": code, "name": "isolated test phone", "platform": "ios"}),
        )
        .unwrap();
    wait(|| {
        remote_action(&desktop.0, RemoteOperation::RefreshLocal);
        !desktop.0.snapshot().pairing_requests.is_empty()
    });
    let request = desktop.0.snapshot().pairing_requests.remove(0);
    assert_eq!(
        request.code,
        protocol::pair_check_code(&identity.public_key(), &computer.sign_key)
    );
    assert!(request.phone_only && !request.can_join);
    assert!(
        host.api.devices().unwrap().is_empty(),
        "waiting for a decision never grants access"
    );
    remote_action(
        &desktop.0,
        RemoteOperation::DecidePairing {
            expected: request.clone(),
            decision: PairingDecision::Decline,
        },
    );
    let refused = declined.receive(Duration::from_secs(3)).unwrap();
    assert_eq!(refused["err"]["status"], 403);
    assert!(host.api.devices().unwrap().is_empty());
    // Same still-live offer, explicit user-equivalent PhoneOnly approval.
    let mut pairing = dial(true).unwrap();
    let pair_id = pairing
        .request(
            "pair",
            json!({"code": code, "name": "isolated test phone", "platform": "ios"}),
        )
        .unwrap();
    wait(|| {
        remote_action(&desktop.0, RemoteOperation::RefreshLocal);
        !desktop.0.snapshot().pairing_requests.is_empty()
    });
    let pending = desktop.0.snapshot().pairing_requests.remove(0);
    assert_eq!(pending.code, request.code);
    remote_action(
        &desktop.0,
        RemoteOperation::DecidePairing {
            expected: pending,
            decision: PairingDecision::PhoneOnly,
        },
    );
    let paired = pairing.receive(Duration::from_secs(5)).unwrap();
    assert_eq!(paired["id"], pair_id);
    assert_eq!(paired["ok"]["computerId"], computer.id);
    assert_eq!(host.api.devices().unwrap().len(), 1);
    drop(pairing);
    // Private relay needs the Host to publish its revised signed ACL first.
    if relay.is_some() {
        std::thread::sleep(Duration::from_millis(300));
    }
    let mut channel = dial(false).unwrap();
    let encrypted = channel
        .call("hello", json!({}), Duration::from_secs(5))
        .unwrap();
    assert_eq!(encrypted["computerId"], computer.id);
    assert!(
        channel
            .call("pairing", json!({}), Duration::from_secs(3))
            .is_err(),
        "paired device cannot call local-only APIs"
    );
    let subscription = channel.subscribe_events(0).unwrap();
    let first = channel.receive(Duration::from_secs(5)).unwrap();
    assert_eq!(first["id"], subscription);
    assert_eq!(first["ev"]["type"], "hello");
    let created = channel.call("createBot", json!({"name": "isolated encrypted QA", "backend": "custom", "command": "/usr/bin/false", "cwd": host._home.path(), "permission": "ask", "mode": "auto", "skills": [], "connectors": [], "projects": [host._home.path()]}), Duration::from_secs(5)).unwrap();
    let id = created["bot"]["id"].as_str().unwrap();
    let sent = channel.call("send", json!({"botId": id, "text": "temporary encrypted test message", "clientNonce": uuid::Uuid::new_v4().to_string()}), Duration::from_secs(5)).unwrap();
    assert!(!sent.is_null());
    let history = host.api.call("history", json!({"botId": id})).unwrap();
    assert!(
        history
            .to_string()
            .contains("temporary encrypted test message")
    );
    // Reject new and existing encrypted sessions immediately after explicit revocation.
    remote_action(
        &desktop.0,
        RemoteOperation::RevokeDevice {
            key: identity.public_key_b64(),
        },
    );
    assert!(desktop.0.snapshot().devices.is_empty());
    assert!(host.api.devices().unwrap().is_empty());
    assert!(
        channel
            .call("hello", json!({}), Duration::from_secs(3))
            .is_err()
    );
    assert!(dial(false).is_err());
}

#[test]
#[ignore = "explicit isolated official Host process; run the documented command"]
fn official_direct_pair_approve_encrypted_rpc_events_and_revoke() {
    let host = Host::start(None);
    assert!(!host.api.cloud_status().unwrap().enabled);
    round_trip(&host, None);
}

#[test]
#[ignore = "requires prepared target/remote-relay-fixture; no real cloud account"]
fn official_private_relay_pair_encrypted_rpc_events_and_revoke() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let fixture = std::env::var_os("CODYNC_TEST_RELAY_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/remote-relay-fixture"));
    assert!(
        fixture.join("node_modules/ws/package.json").exists(),
        "run tools/prepare_remote_relay_fixture.py and npm ci in its output directory"
    );
    let data = tempfile::tempdir().unwrap();
    let port = port();
    let url = format!("http://127.0.0.1:{port}");
    let token = "isolated-test-relay-registration-token";
    let relay = Process(
        Command::new("node")
            .arg("--experimental-strip-types")
            .arg(fixture.join("src/index.ts"))
            .env_clear()
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
            .env("PORT", port.to_string())
            .env("CODYNC_PRIVATE_RELAY_DATA", data.path())
            .env("CODYNC_PRIVATE_RELAY_TOKEN", token)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(1))
        .no_proxy()
        .build()
        .unwrap();
    wait(|| {
        http.get(format!("{url}/health"))
            .send()
            .is_ok_and(|r| r.status().is_success())
    });
    let host = Host::start(Some((&url, token)));
    wait(|| host.api.cloud_status().is_ok_and(|s| s.connected));
    assert_eq!(host.api.cloud_status().unwrap().relay, "private");
    round_trip(&host, Some(&url));
    drop(host);
    drop(relay);
    drop(data);
}
