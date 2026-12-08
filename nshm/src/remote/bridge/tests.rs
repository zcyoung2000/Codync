use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

struct Fixture {
    base: String,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
    requests: mpsc::Receiver<(String, Value)>,
    methods: Arc<Mutex<Vec<(String, String)>>>,
}

impl Fixture {
    fn new(mut reply: impl FnMut(&str, &Value) -> Option<(u16, Value)> + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let (sent, requests) = mpsc::channel();
        let methods = Arc::new(Mutex::new(Vec::new()));
        let observing = methods.clone();
        let thread = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            while !stopping.load(Ordering::Acquire) {
                assert!(Instant::now() < deadline, "fixture exceeded total bound");
                let mut stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::park_timeout(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("{error}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let (path, value, method) = request(&stream);
                observing.lock().unwrap().push((
                    method,
                    path.split('?').next().unwrap_or_default().to_owned(),
                ));
                sent.send((path.clone(), value.clone())).unwrap();
                if let Some((status, value)) = reply(&path, &value) {
                    let bytes = serde_json::to_vec(&value).unwrap();
                    let header = format!(
                        "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    stream.write_all(header.as_bytes()).unwrap();
                    stream.write_all(&bytes).unwrap();
                }
            }
        });
        Self {
            base,
            stop,
            thread: Some(thread),
            requests,
            methods,
        }
    }

    fn wait_path(&self, wanted: &str) -> Value {
        loop {
            let (path, body) = self.requests.recv_timeout(Duration::from_secs(3)).unwrap();
            if path.starts_with(wanted) {
                return body;
            }
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let result = thread.join();
            if !thread::panicking() {
                assert!(result.is_ok(), "Remote fixture worker failed");
            }
        }
    }
}

fn request(stream: &TcpStream) -> (String, Value, String) {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let path = first.split_whitespace().nth(1).unwrap().to_owned();
    let method = first.split_whitespace().next().unwrap().to_owned();
    let mut length = 0;
    let mut total = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).unwrap();
        total += header.len();
        assert!(total < 8192);
        if header == "\r\n" {
            break;
        }
        if let Some((key, value)) = header.split_once(':')
            && key.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse::<usize>().unwrap();
        }
    }
    assert!(length <= 32 * 1024);
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes).unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| String::from_utf8(bytes).unwrap().into())
    };
    (path, value, method)
}

fn host_reply(path: &str) -> Value {
    match path {
        "/api/hello" => {
            let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32])
                .verifying_key()
                .to_bytes();
            json!({"computerId":super::super::protocol::computer_id(&key),"signKey":super::super::protocol::b64(&key),"boxKey":super::super::protocol::b64(&[8;32]),"name":"Isolated managed fixture"})
        }
        "/api/cloudStatus" => {
            json!({"enabled":false,"url":null,"tokenSet":false,"connected":false,"owner":null,
            "lastError":null,"approval":"code","relay":"codync","canJoinAccount":false,"joinsAccountOnEnable":false,"assistants":false})
        }
        "/api/devices" => json!({"devices":[]}),
        "/api/accessRequests" | "/api/pairingRequests" => json!({"requests":[]}),
        "/api/setCloud" => json!({"enabled":true}),
        "/api/pairing" => json!({"pairingUrl":"codync://pair?v=3&code=fixture-secret","urls":[],
            "shortCode":"ABC123","expiresAt":super::super::now_ms()+60000}),
        _ => json!({}),
    }
}

fn directory() -> (tempfile::TempDir, PathBuf) {
    let temporary = tempfile::tempdir().unwrap();
    let directory = temporary.path().canonicalize().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    (temporary, directory)
}

fn options(directory: PathBuf, base: &str) -> Options {
    Options {
        directory,
        host: HostSource::Fixed(
            Host::new(
                base,
                super::super::secrets::Secret::new("isolated-remote-token"),
            )
            .unwrap(),
        ),
        account: None,
        callback_scheme: None,
        store: Arc::new(super::super::secrets::MemorySecrets::default()),
    }
}

fn wait(mut predicate: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while !predicate() {
        assert!(Instant::now() < deadline, "Remote barrier deadline");
        thread::park_timeout(Duration::from_millis(2));
    }
}

fn ready(session: &Session) -> (String, Value) {
    wait(|| {
        session.0.shared.state.lock().unwrap().overview["managed"]
            .as_array()
            .is_some_and(|list| list.len() == 1)
    });
    let scope = session.poll()["scope"].as_str().unwrap().to_owned();
    let value = session
        .read("overview".into(), json!({"expectedScope":scope}))
        .unwrap()
        .wait()
        .unwrap()["value"]
        .clone();
    (scope, value)
}

fn close(session: &Session) {
    session.close();
    wait(|| session.0.shared.finished.load(Ordering::Acquire));
}

fn set_cloud(scope: &str, overview: &Value) -> Value {
    let target = &overview["managed"][0];
    json!({"expectedScope":scope,"computerId":target["id"],"revision":target["revision"],"enabled":true})
}

#[test]
fn signed_out_scope_and_cached_reads_do_not_depend_on_a_bot_or_increment_revision() {
    let fixture = Fixture::new(|path, _| Some((200, host_reply(path))));
    let (_temporary, directory) = directory();
    let session = Session::start(options(directory, &fixture.base)).unwrap();
    let (scope, overview) = ready(&session);
    assert_eq!(overview["account"]["phase"], "unconfigured");
    assert_eq!(overview["managed"][0]["transport"], "local");
    let revision = session.poll()["revision"].clone();
    for _ in 0..3 {
        let read = session
            .read("overview".into(), json!({"expectedScope":scope}))
            .unwrap()
            .wait()
            .unwrap();
        assert_eq!(read["scope"], scope);
        assert_eq!(read["value"]["revision"], revision);
        assert_eq!(session.poll()["revision"], revision);
    }
    assert!(
        session
            .read(
                "overview".into(),
                json!({"expectedScope":uuid::Uuid::new_v4().to_string()})
            )
            .is_err()
    );
    close(&session);
}

#[test]
fn managed_dispatch_is_exact_terminal_and_only_terminal_receipts_can_be_acked() {
    let fixture = Fixture::new(|path, _| Some((200, host_reply(path))));
    let (_temporary, directory) = directory();
    let session = Session::start(options(directory.clone(), &fixture.base)).unwrap();
    let (scope, overview) = ready(&session);
    let result = session
        .mutate(
            "setCloud".into(),
            set_cloud(&scope, &overview),
            "Enable Cloud".into(),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(result["outcome"], "succeeded");
    assert_eq!(result["scope"], scope);
    assert_eq!(fixture.wait_path("/api/setCloud"), json!({"enabled":true}));
    let id = result["id"].as_str().unwrap();
    let stored = std::fs::read_to_string(directory.join("remote-ledger.json")).unwrap();
    assert!(!stored.contains("isolated-remote-token"));
    assert!(stored.contains(id));
    let receipt = session
        .read(
            "receipt".into(),
            json!({"expectedScope":scope,"receiptId":id}),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(receipt["value"]["outcome"], "succeeded");
    assert!(receipt["value"].get("value").is_none());
    session
        .acknowledge(json!({"expectedScope":scope,"originalScope":scope,"receiptId":id}))
        .unwrap()
        .wait()
        .unwrap();
    assert!(session.poll()["receipts"].as_array().unwrap().is_empty());
    close(&session);
}

#[test]
fn dropped_http_response_remains_unknown_across_close_and_replacement_without_replay() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let fixture = Fixture::new(move |path, _| {
        if path == "/api/setCloud" {
            observed.fetch_add(1, Ordering::AcqRel);
            None
        } else {
            Some((200, host_reply(path)))
        }
    });
    let (_temporary, directory) = directory();
    let session = Session::start(options(directory.clone(), &fixture.base)).unwrap();
    let (scope, overview) = ready(&session);
    let result = session
        .mutate(
            "setCloud".into(),
            set_cloud(&scope, &overview),
            "Cloud".into(),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(result["outcome"], "unknown");
    assert!(
        session
            .mutate(
                "setCloud".into(),
                set_cloud(&scope, &overview),
                "Retry".into()
            )
            .is_err()
    );
    close(&session);
    drop(session);
    let replacement = Session::start(options(directory, &fixture.base)).unwrap();
    let (next_scope, _) = ready(&replacement);
    assert_ne!(scope, next_scope);
    let receipt = replacement
        .read(
            "receipt".into(),
            json!({"expectedScope":next_scope,"receiptId":result["id"]}),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(receipt["value"]["scope"], scope);
    assert_eq!(receipt["value"]["outcome"], "unknown");
    assert_eq!(calls.load(Ordering::Acquire), 1);
    assert!(
        replacement
            .acknowledge(
                json!({"expectedScope":next_scope,"originalScope":scope,"receiptId":result["id"]})
            )
            .unwrap()
            .wait()
            .is_err()
    );
    close(&replacement);
}

#[test]
fn pairing_capability_is_single_delivery_and_absent_from_overview_ledger_and_receipt_reads() {
    let fixture = Fixture::new(|path, _| Some((200, host_reply(path))));
    let (_temporary, directory) = directory();
    let session = Session::start(options(directory.clone(), &fixture.base)).unwrap();
    let (scope, overview) = ready(&session);
    let result = session.mutate("pairingOffer".into(),json!({"expectedScope":scope,"computerId":overview["managed"][0]["id"],"revision":overview["managed"][0]["revision"],"shortCode":true}),"Pair".into()).unwrap().wait().unwrap();
    assert_eq!(result["outcome"], "succeeded");
    assert!(
        result["value"]["pairingUrl"]
            .as_str()
            .unwrap()
            .contains("fixture-secret")
    );
    let receipt = session
        .read(
            "receipt".into(),
            json!({"expectedScope":scope,"receiptId":result["id"]}),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert!(!receipt.to_string().contains("fixture-secret"));
    assert!(!session.poll().to_string().contains("fixture-secret"));
    assert!(
        !std::fs::read_to_string(directory.join("remote-ledger.json"))
            .unwrap()
            .contains("fixture-secret")
    );
    close(&session);
}

#[test]
fn strict_schema_rejects_raw_routes_wrong_types_extra_fields_and_unsupported_ssh() {
    let scope = uuid::Uuid::new_v4().to_string();
    for body in [
        json!({"expectedScope":scope,"provider":"github","url":"https://evil.invalid"}),
        json!({"expectedScope":scope,"provider":"shell"}),
    ] {
        assert!(schema::action("beginSignIn", &body).is_err());
    }
    assert!(
        schema::action(
            "setCloud",
            &json!({"expectedScope":scope,"computerId":"x","revision":"r","enabled":"true"})
        )
        .is_err()
    );
    assert!(
        schema::action(
            "sshConnect",
            &json!({"expectedScope":scope,"profileId":"x","revision":"r"})
        )
        .is_err()
    );
    assert!(schema::read("https://evil.invalid", &json!({"expectedScope":scope})).is_err());
    assert!(schema::action("setRelay",&json!({"expectedScope":scope,"computerId":"x","revision":"r","url":"https://u:p@evil.invalid"})).is_err());
}

#[test]
fn stale_target_is_proven_not_sent_and_read_permits_and_worker_are_released_on_close() {
    let fixture = Fixture::new(|path, _| Some((200, host_reply(path))));
    let (_temporary, directory) = directory();
    let session = Session::start(options(directory, &fixture.base)).unwrap();
    let (scope, overview) = ready(&session);
    let mut body = set_cloud(&scope, &overview);
    body["revision"] = "stale".into();
    let result = session
        .mutate("setCloud".into(), body, "Stale".into())
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(result["outcome"], "notSent");
    let mut pending = Vec::new();
    for _ in 0..CAPACITY {
        pending.push(
            session
                .read("overview".into(), json!({"expectedScope":scope}))
                .unwrap(),
        );
    }
    assert!(
        session
            .read("overview".into(), json!({"expectedScope":scope}))
            .is_err()
    );
    session.close();
    for read in pending {
        assert!(read.wait().is_err());
    }
    wait(|| session.0.shared.finished.load(Ordering::Acquire));
    wait(|| session.0.shared.count.load(Ordering::Acquire) == 0);
    assert!(session.poll()["scope"].is_null());
    assert!(
        !fixture
            .requests
            .try_iter()
            .any(|(path, _)| path == "/api/setCloud")
    );
}

fn signed_in_client() -> Value {
    json!({"sessions":[{"id":"session_native_fixture","status":"active","user":{"id":"user_native_fixture",
        "image_url":null,"primary_email_address_id":"email_fixture","email_addresses":[{"id":"email_fixture","email_address":"native@example.invalid"}]}}],
        "last_active_session_id":"session_native_fixture"})
}

fn clerk_reply(path: &str) -> Value {
    if path.starts_with("/v1/client/sign_ins/si_native/prepare_first_factor") {
        json!({"response":{"first_factor_verification":{"external_verification_redirect_url":"https://accounts.example.invalid/browser-capability"}}})
    } else if path.starts_with("/v1/client/sign_ins/si_native?") {
        json!({"response":{"id":"si_native","status":"complete"},"client":signed_in_client()})
    } else if path.starts_with("/v1/client/sign_ins?") {
        json!({"response":{"id":"si_native"}})
    } else if path.starts_with("/v1/client?") {
        json!({"response":signed_in_client()})
    } else if path.starts_with("/v1/me?") {
        json!({"response":{}})
    } else {
        host_reply(path)
    }
}

#[test]
fn browser_completion_invalidates_scope_before_dispatch_and_late_reads_cannot_enter_new_identity() {
    let (release, gate) = mpsc::sync_channel(1);
    let fixture = Fixture::new(move |path, _| {
        if path.starts_with("/v1/client/sign_ins/si_native?") {
            assert!(path.contains("rotating_token_nonce=native-fixture"));
            gate.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        Some((200, clerk_reply(path)))
    });
    let (_temporary, directory) = directory();
    let mut config = options(directory.clone(), &fixture.base);
    config.account = Some(
        AccountConfig::loopback_test(&fixture.base, &fixture.base, "test.codync://callback")
            .unwrap(),
    );
    config.callback_scheme = Some("test.codync".into());
    let session = Session::start(config).unwrap();
    let (scope, overview) = ready(&session);
    assert_eq!(overview["account"]["phase"], "signedOut");
    assert_eq!(overview["account"]["ready"], true);
    let begin = session
        .mutate(
            "beginSignIn".into(),
            json!({"expectedScope":scope,"provider":"github"}),
            "Sign in".into(),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(begin["outcome"], "succeeded");
    assert_eq!(session.poll()["scope"], scope);
    let old_read = session
        .read("overview".into(), json!({"expectedScope":scope}))
        .unwrap();
    let finish = session.mutate("finishSignIn".into(),json!({"expectedScope":scope,"attempt":begin["value"]["attempt"],"callback":"test.codync://callback?rotating_token_nonce=native-fixture"}),"Complete".into()).unwrap();
    assert!(session.poll()["scope"].is_null());
    fixture.wait_path("/v1/client/sign_ins/si_native?");
    assert!(session.poll()["scope"].is_null());
    release.send(()).unwrap();
    let result = finish.wait().unwrap();
    assert_eq!(result["scope"], scope);
    assert_eq!(result["outcome"], "succeeded");
    let next_scope = result["nextScope"].as_str().unwrap();
    assert_ne!(next_scope, scope);
    assert_eq!(session.poll()["scope"], next_scope);
    assert!(old_read.wait().is_err());
    let next = session
        .read("overview".into(), json!({"expectedScope":next_scope}))
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(
        next["value"]["account"]["user"]["userId"],
        "user_native_fixture"
    );
    let stored = std::fs::read_to_string(directory.join("remote-ledger.json")).unwrap();
    assert!(!stored.contains("browser-capability"));
    assert!(!stored.contains("rotating_token_nonce"));
    assert!(!stored.contains("native@example.invalid"));
    close(&session);
}

#[test]
fn delete_account_uses_official_me_route_with_current_clerk_session_and_then_clears_local_identity()
{
    let fixture = Fixture::new(|path, _| Some((200, clerk_reply(path))));
    let config =
        AccountConfig::loopback_test(&fixture.base, &fixture.base, "test.codync://callback")
            .unwrap();
    let mut account = AccountSession::new(
        config,
        Arc::new(super::super::secrets::MemorySecrets::default()),
    )
    .unwrap();
    let browser = account.begin_sign_in(Provider::GitHub).unwrap();
    assert_eq!(
        account
            .finish_callback(
                browser.attempt,
                "test.codync://callback?rotating_token_nonce=fixture"
            )
            .unwrap(),
        CallbackOutcome::SignedIn
    );
    assert!(account.user().is_some());
    account.delete_account().unwrap();
    assert!(account.user().is_none());
    let (path, _) = fixture
        .requests
        .try_iter()
        .find(|(path, _)| path.starts_with("/v1/me?"))
        .unwrap();
    assert!(path.contains("_clerk_session_id=session_native_fixture"));
    assert!(path.contains("_is_native=true"));
    assert!(
        fixture
            .methods
            .lock()
            .unwrap()
            .contains(&("DELETE".into(), "/v1/me".into()))
    );
}

#[test]
fn pending_mutation_locks_admission_and_close_does_not_replay_or_leave_worker_resources() {
    let (release, gate) = mpsc::sync_channel(1);
    let fixture = Fixture::new(move |path, _| {
        if path == "/api/setCloud" {
            gate.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        Some((200, host_reply(path)))
    });
    let (_temporary, directory) = directory();
    let session = Session::start(options(directory.clone(), &fixture.base)).unwrap();
    let (scope, overview) = ready(&session);
    let pending = session
        .mutate(
            "setCloud".into(),
            set_cloud(&scope, &overview),
            "Cloud".into(),
        )
        .unwrap();
    fixture.wait_path("/api/setCloud");
    assert!(session.poll()["locked"].as_bool().unwrap());
    assert!(
        session
            .mutate(
                "setCloud".into(),
                set_cloud(&scope, &overview),
                "Again".into()
            )
            .is_err()
    );
    session.close();
    assert!(session.poll()["scope"].is_null());
    release.send(()).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["outcome"], "succeeded");
    wait(|| session.0.shared.finished.load(Ordering::Acquire));
    wait(|| session.0.shared.count.load(Ordering::Acquire) == 0);
    let ledger = Ledger::open(directory).unwrap();
    assert_eq!(
        ledger
            .receipt(result["id"].as_str().unwrap(), &scope)
            .unwrap()
            .outcome,
        Outcome::Succeeded
    );
}

fn cloud_inventory(name: &str) -> Value {
    json!({"available":true,"limit":3,"providers":[{"provider":"fixture","name":"Fixture provider","region":"test",
        "keyPrompt":"fixture_…","setup":{"page":"https://provider.example.invalid/setup","commands":"","steps":[]},
        "credential":{"hint":"fixture_…1234","problem":null}}],
        "cloudComputers":[{"cloudComputerId":"cm_fixture","provider":"fixture","providerName":"Fixture provider","region":"test",
            "name":name,"computerId":null,"state":"failed","snapshots":true,"backupAt":null}]})
}

fn cloud_reply(path: &str, body: &Value) -> Value {
    if path.starts_with("/v1/client/sessions/session_native_fixture/tokens?") {
        json!({"response":{"jwt":"isolated-cloud-token"}})
    } else if path == "/v1/cloud-computers" && body.get("provider").is_none() {
        cloud_inventory("Cloud fixture")
    } else if path == "/v1/computers" {
        json!({"computers":[]})
    } else {
        clerk_reply(path)
    }
}

fn signed_session(directory: PathBuf, fixture: &Fixture) -> (Session, String, Value) {
    let mut config = options(directory, &fixture.base);
    config.account = Some(
        AccountConfig::loopback_test(&fixture.base, &fixture.base, "test.codync://callback")
            .unwrap(),
    );
    config.callback_scheme = Some("test.codync".into());
    let session = Session::start(config).unwrap();
    let (scope, _) = ready(&session);
    let begin = session
        .mutate(
            "beginSignIn".into(),
            json!({"expectedScope":scope,"provider":"github"}),
            "Sign in".into(),
        )
        .unwrap()
        .wait()
        .unwrap();
    let finish=session.mutate("finishSignIn".into(),json!({"expectedScope":scope,"attempt":begin["value"]["attempt"],"callback":"test.codync://callback?rotating_token_nonce=fixture"}),"Complete".into()).unwrap().wait().unwrap();
    assert_eq!(finish["outcome"], "succeeded");
    let next = finish["nextScope"].as_str().unwrap().to_owned();
    wait(|| session.0.shared.state.lock().unwrap().overview["cloud"]["loaded"] == true);
    let view = session
        .read("overview".into(), json!({"expectedScope":next}))
        .unwrap()
        .wait()
        .unwrap()["value"]
        .clone();
    (session, next, view)
}

#[test]
fn cloud_create_and_write_only_key_use_scoped_official_routes_and_typed_receipts() {
    let fixture = Fixture::new(|path, body| {
        let value = if path == "/v1/cloud-computers" && body.get("provider").is_some() {
            let mut machine = cloud_inventory("Created fixture")["cloudComputers"][0].clone();
            machine["name"] = body["name"].clone();
            json!({"cloudComputer":machine})
        } else if path == "/v1/cloud-credentials/fixture" {
            json!({"credential":{"hint":"fixture_…1234","problem":null,"secret":"must-not-project"}})
        } else {
            cloud_reply(path, body)
        };
        Some((200, value))
    });
    let (_temporary, directory) = directory();
    let (session, scope, _) = signed_session(directory.clone(), &fixture);
    let result = session
        .mutate(
            "cloudCreate".into(),
            json!({"expectedScope":scope,"provider":"fixture","name":"New fixture"}),
            "Create".into(),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(result["outcome"], "succeeded");
    assert_eq!(result["value"]["cloudComputer"]["name"], "New fixture");
    let created = fixture
        .requests
        .try_iter()
        .find(|(path, body)| path == "/v1/cloud-computers" && body.get("provider").is_some())
        .unwrap();
    assert_eq!(
        created.1,
        json!({"provider":"fixture","name":"New fixture"})
    );
    assert!(
        fixture
            .methods
            .lock()
            .unwrap()
            .contains(&("POST".into(), "/v1/cloud-computers".into()))
    );
    wait(|| session.0.shared.state.lock().unwrap().overview["cloud"]["loaded"] == true);
    let fixture_key = format!("isolated-provider-{}", uuid::Uuid::new_v4());
    let result = session
        .mutate(
            "cloudSaveKey".into(),
            json!({"expectedScope":scope,"provider":"fixture","key":fixture_key}),
            "Save key".into(),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(result["outcome"], "succeeded");
    assert!(!result.to_string().contains("must-not-project"));
    assert!(
        fixture
            .methods
            .lock()
            .unwrap()
            .contains(&("PUT".into(), "/v1/cloud-credentials/fixture".into()))
    );
    assert!(
        !std::fs::read_to_string(directory.join("remote-ledger.json"))
            .unwrap()
            .contains(&fixture_key)
    );
    close(&session);
}

#[test]
fn cloud_changed_revision_is_not_sent_and_lost_create_receipt_never_uses_inventory_as_success() {
    let changed = Arc::new(AtomicBool::new(false));
    let state = changed.clone();
    let creates = Arc::new(AtomicUsize::new(0));
    let seen = creates.clone();
    let fixture = Fixture::new(move |path, body| {
        if path == "/v1/cloud-computers" && body.get("provider").is_some() {
            seen.fetch_add(1, Ordering::AcqRel);
            return None;
        }
        let value = if path == "/v1/cloud-computers" {
            cloud_inventory(if state.load(Ordering::Acquire) {
                "Changed fixture"
            } else {
                "Cloud fixture"
            })
        } else {
            cloud_reply(path, body)
        };
        Some((200, value))
    });
    let (_temporary, directory) = directory();
    let (session, scope, view) = signed_session(directory, &fixture);
    changed.store(true, Ordering::Release);
    let result=session.mutate("cloudRename".into(),json!({"expectedScope":scope,"cloudComputerId":"cm_fixture","revision":view["cloud"]["machines"][0]["revision"],"name":"Renamed"}),"Rename".into()).unwrap().wait().unwrap();
    assert_eq!(result["outcome"], "notSent");
    assert!(
        !fixture
            .requests
            .try_iter()
            .any(|(path, _)| path == "/v1/cloud-computers/cm_fixture")
    );
    let result = session
        .mutate(
            "cloudCreate".into(),
            json!({"expectedScope":scope,"provider":"fixture","name":"Unknown fixture"}),
            "Create".into(),
        )
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(result["outcome"], "unknown");
    assert_eq!(creates.load(Ordering::Acquire), 1);
    assert!(
        session
            .mutate(
                "cloudCreate".into(),
                json!({"expectedScope":scope,"provider":"fixture","name":"Again"}),
                "Create again".into()
            )
            .is_err()
    );
    close(&session);
}

#[test]
fn cloud_public_whitelist_and_native_budgets_reject_secret_fields_paths_and_invalid_quota() {
    let mut value = cloud_inventory("Cloud fixture");
    value["providers"][0]["credential"]["key"] = "private-provider-key".into();
    value["cloudComputers"][0]["token"] = "private-host-token".into();
    let inventory: cloud::Inventory = serde_json::from_value(value.clone()).unwrap();
    let public = inventory.public().unwrap().to_string();
    assert!(!public.contains("private-provider-key"));
    assert!(!public.contains("private-host-token"));
    value["limit"] = 501.into();
    assert!(
        serde_json::from_value::<cloud::Inventory>(value.clone())
            .unwrap()
            .public()
            .is_err()
    );
    value["limit"] = 3.into();
    value["providers"][0]["provider"] = "../devices".into();
    assert!(
        serde_json::from_value::<cloud::Inventory>(value)
            .unwrap()
            .public()
            .is_err()
    );
    let scope = uuid::Uuid::new_v4().to_string();
    assert!(
        schema::action(
            "cloudCreate",
            &json!({"expectedScope":scope,"provider":"fixture","name":"😀".repeat(33)})
        )
        .is_err()
    );
    assert!(
        schema::action(
            "cloudSaveKey",
            &json!({"expectedScope":scope,"provider":"fixture","key":"x".repeat(4097)})
        )
        .is_err()
    );
    let mut value = cloud_inventory("Cloud fixture");
    value["limit"] = 0.into();
    let inventory: cloud::Inventory = serde_json::from_value(value).unwrap();
    assert!(
        inventory
            .validate(Action::CloudCreate, &json!({"provider":"fixture"}))
            .is_err()
    );
    assert!(
        inventory
            .validate(Action::CloudRemoveKey, &json!({"provider":"fixture"}))
            .is_err()
    );
}

#[test]
fn changed_impact_names_invalidate_join_preview_before_any_claim_or_enable_side_effect() {
    let changed = Arc::new(AtomicBool::new(false));
    let state = changed.clone();
    let fixture = Fixture::new(move |path, body| {
        Some((
            200,
            if path == "/api/joinWouldRemove" {
                if state.load(Ordering::Acquire) {
                    json!({"names":["Phone","Another phone"]})
                } else {
                    json!({"names":["Phone"]})
                }
            } else {
                cloud_reply(path, body)
            },
        ))
    });
    let (_temporary, directory) = directory();
    let (session, scope, view) = signed_session(directory, &fixture);
    let target = &view["managed"][0];
    let preview = session
        .read(
            "joinPreview".into(),
            json!({"expectedScope":scope,"computerId":target["id"],"revision":target["revision"]}),
        )
        .unwrap()
        .wait()
        .unwrap()["value"]
        .clone();
    assert_eq!(preview["names"], json!(["Phone"]));
    changed.store(true, Ordering::Release);
    let result=session.mutate("joinAccount".into(),json!({"expectedScope":scope,"computerId":target["id"],"revision":target["revision"],"userId":"user_native_fixture","previewToken":preview["token"]}),"Join".into()).unwrap().wait().unwrap();
    assert_eq!(result["outcome"], "notSent");
    assert!(
        !fixture
            .requests
            .try_iter()
            .any(|(path, _)| path == "/v1/claims"
                || path == "/api/setCloud"
                || path == "/api/claimSign")
    );
    close(&session);
}

#[test]
fn join_account_verifies_host_signature_and_exact_claim_completion_through_loopback() {
    let address = Arc::new(Mutex::new(String::new()));
    let base = address.clone();
    let fixture = Fixture::new(move |path, body| {
        let value = match path {
            "/api/joinWouldRemove" => json!({"names":[]}),
            "/api/setCloud" => {
                json!({"enabled":true,"relay":"codync","url":base.lock().unwrap().clone()})
            }
            "/v1/claims" => {
                json!({"claimId":"claim_native_fixture","nonce":"nonce-native-fixture"})
            }
            "/api/claimSign" => {
                assert_eq!(body["userId"], "user_native_fixture");
                let identity = host_reply("/api/hello");
                let input = super::super::protocol::claim_input(
                    body["claimId"].as_str().unwrap(),
                    body["nonce"].as_str().unwrap(),
                    body["userId"].as_str().unwrap(),
                    identity["computerId"].as_str().unwrap(),
                    identity["boxKey"].as_str().unwrap(),
                );
                let key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
                json!({"computerId":identity["computerId"],"signKey":identity["signKey"],"boxKey":identity["boxKey"],
                    "name":"Isolated managed fixture","platform":"macos","version":"2.56.0","device":null,
                    "sig":super::super::protocol::b64(&super::super::protocol::sign(&key,input.as_bytes()))})
            }
            "/v1/claims/claim_native_fixture/complete" => {
                json!({"computer":host_reply("/api/hello")})
            }
            _ => cloud_reply(path, body),
        };
        Some((200, value))
    });
    *address.lock().unwrap() = fixture.base.clone();
    let (_temporary, directory) = directory();
    let (session, scope, view) = signed_session(directory, &fixture);
    let target = &view["managed"][0];
    let preview = session
        .read(
            "joinPreview".into(),
            json!({"expectedScope":scope,"computerId":target["id"],"revision":target["revision"]}),
        )
        .unwrap()
        .wait()
        .unwrap()["value"]
        .clone();
    let result=session.mutate("joinAccount".into(),json!({"expectedScope":scope,"computerId":target["id"],"revision":target["revision"],"userId":"user_native_fixture","previewToken":preview["token"]}),"Join".into()).unwrap().wait().unwrap();
    assert_eq!(result["outcome"], "succeeded");
    assert_eq!(result["value"]["computerId"], target["id"]);
    let requests = fixture.requests.try_iter().collect::<Vec<_>>();
    assert_eq!(
        requests
            .iter()
            .filter(|(path, _)| path == "/v1/claims")
            .count(),
        1
    );
    let complete = &requests
        .iter()
        .find(|(path, _)| path == "/v1/claims/claim_native_fixture/complete")
        .unwrap()
        .1;
    assert!(complete.get("expectedScope").is_none());
    assert!(complete.get("previewToken").is_none());
    close(&session);
}
