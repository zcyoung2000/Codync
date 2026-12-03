//! Local fake HTTP services verify state changes and credential boundaries. No Keychain/network account.
#[path = "support/remote_runtime_suite.rs"]
mod runtime_suite;
use codync_nshm::remote::{
    account::{AccountConfig, AccountSession, CallbackOutcome, Provider},
    cloud::{CloudClient, DeviceIdentity},
    host::LocalHost,
    protocol,
    secrets::{MemorySecrets, Secret, SecretStore},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::Duration;

struct Request {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Value,
}
impl Reply {
    fn json(body: Value) -> Self {
        Self {
            status: 200,
            headers: vec![],
            body,
        }
    }
    fn rotation(mut self, value: &str) -> Self {
        self.headers.push(("Authorization".into(), value.into()));
        self
    }
}
struct Server {
    url: String,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Server {
    fn new(mut handle: impl FnMut(Request) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let worker = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::SeqCst) {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("fake listener: {e}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut input = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                input.read_line(&mut line).unwrap();
                let parts: Vec<_> = line.split_whitespace().collect();
                let (method, target) = (parts[0].to_owned(), parts[1].to_owned());
                let mut headers = BTreeMap::new();
                loop {
                    line.clear();
                    input.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    let (key, value) = line.split_once(':').unwrap();
                    headers.insert(key.to_lowercase(), value.trim().into());
                }
                let size: usize = headers
                    .get("content-length")
                    .map_or(0, |s: &String| s.parse().unwrap());
                assert!(size < 1024 * 1024);
                let mut body = vec![0; size];
                input.read_exact(&mut body).unwrap();
                let reply = handle(Request {
                    method,
                    target,
                    headers,
                    body,
                });
                let payload = serde_json::to_vec(&reply.body).unwrap();
                write!(stream, "HTTP/1.1 {} test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", reply.status, payload.len()).unwrap();
                for (key, value) in reply.headers {
                    write!(stream, "{key}: {value}\r\n").unwrap();
                }
                stream.write_all(b"\r\n").unwrap();
                stream.write_all(&payload).unwrap();
            }
        });
        Self {
            url,
            stop,
            worker: Some(worker),
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            if !std::thread::panicking() {
                worker.join().unwrap();
            } else {
                let _ = worker.join();
            }
        }
    }
}

fn config(server: &Server) -> AccountConfig {
    AccountConfig::loopback_test(&server.url, &server.url, "dev.codync.nsh.test://callback")
        .unwrap()
}
fn active_client() -> Value {
    json!({"sessions":[{"id":"sess_test","status":"active","user":{"id":"user_test","email_addresses":[]}}],"last_active_session_id":"sess_test"})
}

#[test]
fn clerk_nonce_rejection_stale_callbacks_and_token_rotation_are_transactional() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = requests.clone();
    let server = Server::new(move |request| {
        assert!(request.target.contains("_is_native=true"));
        assert_eq!(
            request.headers["x-bundle-id"],
            "dev.codync.desktop.nsh.test"
        );
        recorded
            .lock()
            .unwrap()
            .push((request.method.clone(), request.target.clone()));
        if request.target.starts_with("/v1/client/sign_ins?") {
            assert_eq!(request.method, "POST");
            assert!(
                String::from_utf8(request.body)
                    .unwrap()
                    .contains("strategy=oauth_github")
            );
            Reply::json(json!({"response":{"id":"signin_current"}}))
                .rotation("device_token_initial")
        } else if request
            .target
            .starts_with("/v1/client/sign_ins/signin_current/prepare_first_factor?")
        {
            assert_eq!(request.headers["authorization"], "device_token_initial");
            Reply::json(
                json!({"response":{"first_factor_verification":{"external_verification_redirect_url":"https://accounts.example.test/oauth"}}}),
            )
        } else if request.target.contains("rotating_token_nonce=wrong") {
            assert_eq!(request.headers["authorization"], "device_token_initial");
            // A rejected verification must not rotate the token/client even if headers claim it did.
            Reply {
                status: 401,
                headers: vec![("Authorization".into(), "attacker_token".into())],
                body: json!({"errors":[{"code":"signed_out"}],"client":active_client()}),
            }
        } else if request
            .target
            .contains("rotating_token_nonce=still-waiting")
        {
            Reply::json(json!({"response":{"id":"signin_current","status":"needs_first_factor"},"client":active_client()})).rotation("unaccepted_token")
        } else if request
            .target
            .starts_with("/v1/client/sign_ins/signin_current?")
        {
            assert!(request.target.contains("rotating_token_nonce=correct"));
            assert_eq!(request.headers["authorization"], "device_token_initial");
            Reply::json(json!({"response":{"id":"signin_current","status":"complete"},"client":active_client()})).rotation("device_token_verified")
        } else if request
            .target
            .starts_with("/v1/client/sessions/sess_test/tokens?")
        {
            assert_eq!(request.method, "POST");
            assert_eq!(request.headers["authorization"], "device_token_verified");
            Reply::json(json!({"response":{"jwt":"fake_session_jwt"}}))
        } else {
            assert!(request.target.starts_with("/v1/client?"));
            assert_eq!(request.headers["authorization"], "device_token_verified");
            Reply::json(json!({"response":active_client()}))
        }
    });
    let store = Arc::new(MemorySecrets::default());
    let mut account = AccountSession::new(config(&server), store.clone()).unwrap();
    let old = account.begin_sign_in(Provider::GitHub).unwrap();
    let current = account.begin_sign_in(Provider::GitHub).unwrap();
    let count = requests.lock().unwrap().len();
    assert_eq!(
        account
            .finish_callback(
                old.attempt,
                "dev.codync.nsh.test://callback?rotating_token_nonce=correct"
            )
            .unwrap(),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        account
            .finish_callback(
                current.attempt,
                "dev.codync.nsh.test://evil?rotating_token_nonce=correct"
            )
            .unwrap(),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        account
            .finish_callback(
                current.attempt,
                "dev.codync.nsh.test://callback?rotating_token_nonce=a&rotating_token_nonce=b"
            )
            .unwrap(),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        requests.lock().unwrap().len(),
        count,
        "invalid callback never reaches Clerk"
    );
    assert!(
        account
            .finish_callback(
                current.attempt,
                "dev.codync.nsh.test://callback?rotating_token_nonce=wrong"
            )
            .is_err()
    );
    assert!(account.user().is_none());
    assert_eq!(
        account
            .finish_callback(
                current.attempt,
                "dev.codync.nsh.test://callback?rotating_token_nonce=still-waiting"
            )
            .unwrap(),
        CallbackOutcome::Ignored
    );
    assert!(
        account.user().is_none(),
        "unaccepted client must not sign in"
    );
    assert_eq!(
        account
            .finish_callback(
                current.attempt,
                "dev.codync.nsh.test://callback?rotating_token_nonce=correct"
            )
            .unwrap(),
        CallbackOutcome::SignedIn
    );
    assert_eq!(account.user().unwrap().id, "user_test");
    let jwt = account.session_token().unwrap();
    assert_eq!(jwt.expose(), "fake_session_jwt");
    assert!(!format!("{jwt:?}").contains("fake_session_jwt"));
    drop(account);
    let mut restored = AccountSession::new(config(&server), store).unwrap();
    restored.restore().unwrap();
    assert_eq!(restored.user().unwrap().id, "user_test");
}

#[test]
fn http_redirects_never_forward_a_local_host_token_or_cloud_jwt() {
    let destination = TcpListener::bind("127.0.0.1:0").unwrap();
    destination.set_nonblocking(true).unwrap();
    let target = format!("http://{}/stolen", destination.local_addr().unwrap());
    let server = Server::new(move |_| Reply {
        status: 302,
        headers: vec![("Location".into(), target.clone())],
        body: json!({}),
    });
    let host = LocalHost::new(&server.url, Secret::new("fake_local_host_token")).unwrap();
    assert!(host.cloud_status().is_err());
    let cloud = CloudClient::new(
        &server.url,
        Secret::new("fake_session_jwt"),
        Arc::new(DeviceIdentity::generate()),
    )
    .unwrap();
    assert!(cloud.computers().is_err());
    assert_eq!(
        destination.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert!(LocalHost::new("https://example.com", Secret::new("fake")).is_err());
    for invalid in [
        "http://192.0.2.1",
        "http://localhost",
        "https://user:password@example.com",
        "https://example.com/api",
        "https://example.com?token=oops",
    ] {
        assert!(
            CloudClient::new(
                invalid,
                Secret::new("fake"),
                Arc::new(DeviceIdentity::generate())
            )
            .is_err()
        );
    }
}

#[test]
fn cloud_signs_the_exact_body_authority_and_query_and_keeps_keys_per_account() {
    let store = MemorySecrets::default();
    let identity = Arc::new(DeviceIdentity::load_or_create(&store, "user_test").unwrap());
    assert_eq!(
        identity.public_key(),
        DeviceIdentity::load_or_create(&store, "user_test")
            .unwrap()
            .public_key()
    );
    assert_ne!(
        identity.public_key(),
        DeviceIdentity::load_or_create(&store, "other_test")
            .unwrap()
            .public_key()
    );
    let key = identity.public_key();
    let authority = Arc::new(Mutex::new(String::new()));
    let expected_authority = authority.clone();
    let count = Arc::new(Mutex::new(0));
    let checked = count.clone();
    let server = Server::new(move |request| {
        assert_eq!(request.headers["authorization"], "Bearer fake_session_jwt");
        assert_eq!(
            request.headers["codync-app"],
            codync_nshm::remote::APP_HEADER
        );
        let fields: BTreeMap<_, _> = request.headers["codync-sig"]
            .split(',')
            .map(|field| field.split_once('=').unwrap())
            .collect();
        assert_eq!(protocol::unb64_n::<32>(fields["kid"]).unwrap(), key);
        let ts: i64 = fields["ts"].parse().unwrap();
        assert_eq!(protocol::unb64(fields["nonce"]).unwrap().len(), 16);
        let input = protocol::request_sig_input(
            &request.method,
            &expected_authority.lock().unwrap(),
            &request.target,
            ts,
            fields["nonce"],
            &request.body,
        );
        protocol::verify(
            &key,
            input.as_bytes(),
            &protocol::unb64_n(fields["sig"]).unwrap(),
        )
        .unwrap();
        *checked.lock().unwrap() += 1;
        Reply::json(json!({"ok":true}))
    });
    *authority.lock().unwrap() = server.url.trim_start_matches("http://").into();
    let cloud = CloudClient::new(
        &server.url,
        Secret::new("fake_session_jwt"),
        identity.clone(),
    )
    .unwrap();
    cloud
        .register_device("test native desktop", "macos")
        .unwrap();
    cloud.computers().unwrap();
    assert_eq!(*count.lock().unwrap(), 2);
    DeviceIdentity::drop_saved(&store, "user_test").unwrap();
    assert_ne!(
        identity.public_key(),
        DeviceIdentity::load_or_create(&store, "user_test")
            .unwrap()
            .public_key()
    );
}

#[test]
fn restore_preserves_a_token_during_outage_and_drops_only_a_verified_refusal() {
    let status = Arc::new(Mutex::new(503));
    let response_status = status.clone();
    let server = Server::new(move |request| {
        assert_eq!(request.headers["authorization"], "saved_test_device_token");
        Reply {
            status: *response_status.lock().unwrap(),
            headers: vec![],
            body: json!({"errors":[{"message":"service failure"}]}),
        }
    });
    let store = Arc::new(MemorySecrets::default());
    let name = "clerk/127.0.0.1/dev.codync.desktop.nsh.test";
    store
        .put(name, &Secret::new("saved_test_device_token"))
        .unwrap();
    let mut session = AccountSession::new(config(&server), store.clone()).unwrap();
    assert!(session.restore().is_err());
    assert!(store.get(name).unwrap().is_some());
    *status.lock().unwrap() = 401;
    session.restore().unwrap();
    assert!(session.user().is_none());
    assert!(store.get(name).unwrap().is_none());
}

#[test]
fn sign_out_revokes_only_this_device_and_removes_its_saved_identity() {
    let store = Arc::new(MemorySecrets::default());
    let name = "clerk/127.0.0.1/dev.codync.desktop.nsh.test";
    store
        .put(name, &Secret::new("saved_test_device_token"))
        .unwrap();
    let old_key = DeviceIdentity::load_or_create(store.as_ref(), "user_test")
        .unwrap()
        .public_key_b64();
    let public = old_key.clone();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let server = Server::new(move |request| {
        recorded.lock().unwrap().push(request.target.clone());
        if request.target.starts_with("/v1/client?") {
            Reply::json(json!({"response": active_client()}))
        } else if request
            .target
            .starts_with("/v1/client/sessions/sess_test/tokens?")
        {
            Reply::json(json!({"response":{"jwt":"fake_session_jwt"}}))
        } else if request.target == "/v1/devices" {
            assert_eq!(request.headers["authorization"], "Bearer fake_session_jwt");
            Reply::json(
                json!({"devices":[{"deviceId":"dev_own","deviceKey":public},{"deviceId":"dev_other","deviceKey":"other_key"}]}),
            )
        } else if request.target == "/v1/devices/dev_own" {
            assert_eq!(request.method, "DELETE");
            Reply::json(json!({}))
        } else {
            assert!(
                request
                    .target
                    .starts_with("/v1/client/sessions/sess_test/remove?")
            );
            assert_eq!(request.method, "POST");
            Reply::json(json!({"response":{}})).rotation("")
        }
    });
    let mut session = AccountSession::new(config(&server), store.clone()).unwrap();
    session.restore().unwrap();
    session.sign_out().unwrap();
    assert!(session.user().is_none());
    assert!(store.get(name).unwrap().is_none());
    assert_ne!(
        old_key,
        DeviceIdentity::load_or_create(store.as_ref(), "user_test")
            .unwrap()
            .public_key_b64()
    );
    assert!(
        !calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call.contains("dev_other"))
    );
}

#[test]
fn device_signature_wrapper_matches_official_vector() {
    let vectors: Value = serde_json::from_str(include_str!(
        "../../official-electron/docs/reference/fixtures/remote-relay-vectors.json"
    ))
    .unwrap();
    let r = &vectors["requestSig"];
    let identity = DeviceIdentity::from_seed([3; 32]);
    let url = reqwest::Url::parse(&format!(
        "https://{}{}",
        r["authority"].as_str().unwrap(),
        r["pathAndQuery"].as_str().unwrap()
    ))
    .unwrap();
    let header = identity.signature_at(
        "GET",
        &url,
        b"",
        r["ts"].as_i64().unwrap(),
        r["nonce"].as_str().unwrap(),
    );
    assert_eq!(format!("Codync-Sig: {header}"), r["header"]);
}
