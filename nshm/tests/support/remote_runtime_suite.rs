use super::{Reply, Server, active_client};
use codync_nshm::remote::{
    account::{AccountConfig, Provider},
    channel::PinnedComputer,
    host::{LocalHost, PairingDecision},
    protocol,
    runtime::{AccountPhase, RemoteOperation as Op, RemoteReply, RemoteRuntime, SubmitError},
    secrets::{MemorySecrets, Secret},
};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

struct Running(RemoteRuntime);
impl Drop for Running {
    fn drop(&mut self) {
        self.0.close_and_join();
    }
}
fn wait(runtime: &RemoteRuntime, id: u64) -> RemoteReply {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(reply) = runtime.snapshot().replies.get(&id) {
            return reply.clone();
        }
        assert!(Instant::now() < deadline, "worker result deadline");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn run(runtime: &RemoteRuntime, operation: Op) -> RemoteReply {
    let id = runtime.submit(operation).unwrap();
    let reply = wait(runtime, id);
    assert!(reply.succeeded, "{reply:?}");
    runtime.acknowledge(id);
    reply
}
fn status() -> Value {
    json!({"enabled":false,"url":null,"tokenSet":false,"registered":false,"connected":false,"owner":null,"lastError":null,"approval":"code","relay":"off","canJoinAccount":true,"joinsAccountOnEnable":false})
}

#[test]
fn runtime_never_blocks_snapshot_on_network_requires_fresh_approval_and_bounds_retained_results() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let approved = Arc::new(AtomicUsize::new(0));
    let server_approved = approved.clone();
    let first = Arc::new(AtomicBool::new(true));
    let deadline = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        + 90_000;
    let pending = json!({"requestId":"request-test","deviceName":"Fake phone","platform":"ios","email":null,"code":"123456","canJoin":false,"phoneOnly":true,"removes":[],"expiresAt":deadline});
    let server = Server::new(move |req| {
        assert_eq!(req.headers["authorization"], "Bearer temporary-test-token");
        match req.target.as_str() {
            "/api/cloudStatus" => {
                if first.swap(false, Ordering::SeqCst) {
                    entered_tx.send(()).unwrap();
                    release_rx.recv_timeout(Duration::from_secs(3)).unwrap();
                }
                Reply::json(status())
            }
            "/api/pairingRequests" => Reply::json(
                json!({"requests":if server_approved.load(Ordering::SeqCst)==0 {vec![pending.clone()]} else {vec![]}}),
            ),
            "/api/devices" => Reply::json(
                json!({"devices":if server_approved.load(Ordering::SeqCst)==0 {vec![]} else {vec![json!({"key":"fake-public-device-key","name":"Fake phone"})]}}),
            ),
            "/api/pairing" => Reply::json(
                json!({"pairingUrl":"codync://pair/SHORT-LIVED-CAPABILITY","urls":[],"expiresAt":deadline,"shortCode":null}),
            ),
            "/api/decidePairing" => {
                let body: Value = serde_json::from_slice(&req.body).unwrap();
                assert_eq!(
                    body,
                    json!({"requestId":"request-test","approve":true,"join":false})
                );
                server_approved.fetch_add(1, Ordering::SeqCst);
                Reply::json(json!({}))
            }
            _ => panic!("unexpected fake local method"),
        }
    });
    let running = Running(RemoteRuntime::new(
        LocalHost::new(&server.url, Secret::new("temporary-test-token")).unwrap(),
        Arc::new(MemorySecrets::default()),
    ));
    let runtime = &running.0;
    let id = runtime.submit(Op::RefreshLocal).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let before = Instant::now();
    let while_waiting = runtime.snapshot();
    let elapsed = before.elapsed();
    release_tx.send(()).unwrap();
    assert!(
        elapsed < Duration::from_millis(500),
        "snapshot was blocked by network IO"
    );
    assert!(while_waiting.pending.contains_key(&id));
    assert!(wait(runtime, id).succeeded);
    runtime.acknowledge(id);
    assert_eq!(
        approved.load(Ordering::SeqCst),
        0,
        "receiving a request must not approve it"
    );
    let expected = runtime.snapshot().pairing_requests[0].clone();
    let mut stale = expected.clone();
    stale.code = "000000".into();
    let stale_id = runtime
        .submit(Op::DecidePairing {
            expected: stale,
            decision: PairingDecision::PhoneOnly,
        })
        .unwrap();
    assert!(!wait(runtime, stale_id).succeeded);
    runtime.acknowledge(stale_id);
    assert_eq!(
        approved.load(Ordering::SeqCst),
        0,
        "stale displayed code never reaches approval API"
    );
    run(runtime, Op::PairingOffer { short_code: false });
    let snapshot = runtime.snapshot();
    assert!(snapshot.pairing_offer.is_some());
    assert!(!format!("{snapshot:?}").contains("SHORT-LIVED-CAPABILITY"));
    let root = codync_nshm::Snapshot {
        remote: snapshot,
        ..Default::default()
    };
    assert!(!format!("{root:?}").contains("SHORT-LIVED-CAPABILITY"));
    run(
        runtime,
        Op::DecidePairing {
            expected,
            decision: PairingDecision::PhoneOnly,
        },
    );
    assert_eq!(approved.load(Ordering::SeqCst), 1);
    assert_eq!(runtime.snapshot().devices.len(), 1);
    let mut ids = Vec::new();
    for _ in 0..32 {
        ids.push(runtime.submit(Op::ClearPairingOffer).unwrap());
    }
    assert_eq!(
        runtime.submit(Op::ClearPairingOffer),
        Err(SubmitError::Busy)
    );
    assert!(wait(runtime, *ids.last().unwrap()).succeeded);
    assert_eq!(runtime.snapshot().replies.len(), 32);
    for id in ids {
        runtime.acknowledge(id);
    }
    run(runtime, Op::ClearPairingOffer);
    runtime.close_and_join();
    assert_eq!(runtime.submit(Op::RefreshLocal), Err(SubmitError::Closed));
}

struct WsHost {
    base: String,
    computer: PinnedComputer,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    mutations: Arc<AtomicUsize>,
}
impl WsHost {
    fn new() -> Self {
        use std::net::TcpListener;
        use tungstenite::Message;
        use x25519_dalek::StaticSecret;
        let signing = ed25519_dalek::SigningKey::from_bytes(&[17; 32]);
        let host_key = signing.verifying_key().to_bytes();
        let id = protocol::computer_id(&host_key);
        let computer = PinnedComputer::new(&id, &protocol::b64(&host_key)).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let server_stop = stop.clone();
        let mutations = Arc::new(AtomicUsize::new(0));
        let server_mutations = mutations.clone();
        let thread = std::thread::spawn(move || {
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if server_stop.load(Ordering::SeqCst) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("fake websocket listener: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut socket = tungstenite::accept(stream).unwrap();
            let hello: Value =
                serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
            let dk = protocol::unb64_n(hello["dk"].as_str().unwrap()).unwrap();
            let ek = protocol::unb64_n(hello["ek"].as_str().unwrap()).unwrap();
            let nonce = protocol::unb64_n(hello["n"].as_str().unwrap()).unwrap();
            let signature = protocol::unb64_n(hello["sig"].as_str().unwrap()).unwrap();
            protocol::verify(
                &dk,
                &protocol::hs1_input(&protocol::computer_id_raw(&host_key), &dk, &ek, &nonce),
                &signature,
            )
            .unwrap();
            let ephemeral = StaticSecret::from([29; 32]);
            let public = protocol::x25519_pub(&ephemeral);
            let th = protocol::transcript_hash(
                &protocol::computer_id_raw(&host_key),
                &dk,
                &ek,
                &nonce,
                &public,
            );
            let shared = protocol::x25519(&ephemeral, &ek).unwrap();
            let keys = protocol::channel_keys(&shared, &th);
            let mut opener = protocol::Opener::new(keys.d2h, 1024 * 1024);
            let mut sealer = protocol::Sealer::new(keys.h2d);
            socket.send(Message::Text(json!({"t":"welcome","v":1,"ek":protocol::b64(&public),"sig":protocol::b64(&protocol::sign(&signing,&th))}).to_string().into())).unwrap();
            loop {
                let message = match socket.read() {
                    Ok(message) => message,
                    Err(_) => break,
                };
                if message.is_close() {
                    break;
                }
                let wire: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
                let Some(bytes) = opener.open(&wire).unwrap() else {
                    continue;
                };
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                let response = if request["m"] == "hello" {
                    json!({"id":request["id"],"ok":{"computerId":id}})
                } else if request["sub"] == "events" {
                    json!({"id":request["id"],"ev":{"test":"one","rev":7}})
                } else if request["m"] == "probe" {
                    assert_eq!(request["b"]["input"], "test payload");
                    json!({"id":request["id"],"ok":{"answer":"ENCRYPTED-PRIVATE-PAYLOAD"}})
                } else if request["m"] == "mutate" {
                    server_mutations.fetch_add(1, Ordering::SeqCst);
                    let _ = socket.close(None);
                    break;
                } else {
                    panic!("unexpected encrypted fake RPC");
                };
                for frame in sealer
                    .seal(&serde_json::to_vec(&response).unwrap())
                    .unwrap()
                {
                    socket
                        .send(Message::Text(frame.to_string().into()))
                        .unwrap();
                }
            }
        });
        Self {
            base,
            computer,
            stop,
            thread: Some(thread),
            mutations,
        }
    }
}
impl Drop for WsHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !std::thread::panicking() {
                result.unwrap();
            }
        }
    }
}

#[test]
fn runtime_browser_callback_cloud_and_encrypted_channel_flow_preserves_idle_and_never_replays_mutations()
 {
    let nonce_requests = Arc::new(AtomicUsize::new(0));
    let count_nonce = nonce_requests.clone();
    let server = Server::new(move |req| {
        if req.target.starts_with("/v1/client/sign_ins?") {
            Reply::json(json!({"response":{"id":"signin_current"}})).rotation("FAKE-DEVICE-TOKEN")
        } else if req
            .target
            .starts_with("/v1/client/sign_ins/signin_current/prepare_first_factor?")
        {
            Reply::json(
                json!({"response":{"first_factor_verification":{"external_verification_redirect_url":"https://accounts.example.test/PRIVATE-BROWSER-CAPABILITY"}}}),
            )
        } else if req
            .target
            .starts_with("/v1/client/sign_ins/signin_current?")
        {
            count_nonce.fetch_add(1, Ordering::SeqCst);
            assert!(req.target.contains("rotating_token_nonce=verified"));
            Reply::json(json!({"response":{"id":"signin_current","status":"complete"},"client":active_client()})).rotation("FAKE-VERIFIED-TOKEN")
        } else if req.target.starts_with("/v1/client?") {
            Reply::json(json!({"response":active_client()}))
        } else if req
            .target
            .starts_with("/v1/client/sessions/sess_test/tokens?")
        {
            Reply::json(json!({"response":{"jwt":"FAKE-SESSION-JWT"}}))
        } else if req.target == "/v1/computers" {
            assert_eq!(req.headers["authorization"], "Bearer FAKE-SESSION-JWT");
            assert!(req.headers.contains_key("codync-sig"));
            Reply::json(json!({"computers":[]}))
        } else {
            panic!("unexpected fake account route");
        }
    });
    let running = Running(RemoteRuntime::new(
        LocalHost::new(&server.url, Secret::new("fake-local-token")).unwrap(),
        Arc::new(MemorySecrets::default()),
    ));
    let runtime = &running.0;
    let config =
        AccountConfig::loopback_test(&server.url, &server.url, "dev.codync.nsh.test://callback")
            .unwrap();
    run(runtime, Op::ConfigureAccount(config));
    run(runtime, Op::BeginSignIn(Provider::GitHub));
    let state = runtime.snapshot();
    let browser = state.browser.as_ref().unwrap();
    let attempt = browser.attempt;
    assert_eq!(state.account_phase, AccountPhase::WaitingForBrowser);
    assert!(!format!("{state:?}").contains("PRIVATE-BROWSER-CAPABILITY"));
    assert!(!format!("{browser:?}").contains("PRIVATE-BROWSER-CAPABILITY"));
    runtime.browser_opened(attempt);
    assert!(runtime.snapshot().browser.is_none());
    assert_eq!(runtime.snapshot().sign_in_attempt, Some(attempt));
    run(
        runtime,
        Op::FinishSignIn {
            attempt: attempt.wrapping_sub(1),
            callback: Secret::new("dev.codync.nsh.test://callback?rotating_token_nonce=stale"),
        },
    );
    assert_eq!(
        nonce_requests.load(Ordering::SeqCst),
        0,
        "stale UI callback never contacts Clerk"
    );
    run(
        runtime,
        Op::FinishSignIn {
            attempt,
            callback: Secret::new("dev.codync.nsh.test://callback?rotating_token_nonce=verified"),
        },
    );
    assert_eq!(runtime.snapshot().account_phase, AccountPhase::SignedIn);
    assert_eq!(runtime.snapshot().sign_in_attempt, None);
    assert_eq!(runtime.snapshot().user.unwrap().id, "user_test");
    run(runtime, Op::RefreshComputers);
    assert_eq!(runtime.snapshot().computers, Some(json!({"computers":[]})));
    let host = WsHost::new();
    run(
        runtime,
        Op::ConnectDirect {
            computer: host.computer.clone(),
            base: host.base.clone(),
        },
    );
    // Repeated worker polls must leave an authenticated but idle socket usable.
    std::thread::sleep(Duration::from_millis(220));
    assert_eq!(
        runtime.snapshot().connected_computer.as_deref(),
        Some(host.computer.id.as_str())
    );
    run(runtime, Op::SubscribeEvents { since: 0 });
    let deadline = Instant::now() + Duration::from_secs(3);
    let event = loop {
        if let Some(event) = runtime.snapshot().channel_events.values().next() {
            break event.clone();
        }
        assert!(
            Instant::now() < deadline,
            "encrypted subscription event deadline"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(event.computer_id, host.computer.id);
    assert_eq!(event.payload["ev"]["rev"], 7);
    runtime.acknowledge_events(event.sequence);
    assert!(runtime.snapshot().channel_events.is_empty());
    let reply = run(
        runtime,
        Op::ChannelCall {
            method: "probe".into(),
            body: json!({"input":"test payload"}),
        },
    );
    assert_eq!(
        reply.value.as_ref().unwrap()["answer"],
        "ENCRYPTED-PRIVATE-PAYLOAD"
    );
    assert!(!format!("{reply:?}").contains("ENCRYPTED-PRIVATE-PAYLOAD"));
    assert!(!format!("{:?}", runtime.snapshot()).contains("FAKE-VERIFIED-TOKEN"));
    let id = runtime
        .submit(Op::ChannelCall {
            method: "mutate".into(),
            body: json!({}),
        })
        .unwrap();
    assert!(!wait(runtime, id).succeeded);
    assert_eq!(host.mutations.load(Ordering::SeqCst), 1);
    let state = runtime.snapshot();
    assert!(state.connected_computer.is_none() && state.channel_needs_resync);
    assert!(!format!("{state:?}").contains("FAKE-SESSION-JWT"));
    runtime.close_and_join();
    assert_eq!(
        host.mutations.load(Ordering::SeqCst),
        1,
        "ambiguous mutation never retried"
    );
}
