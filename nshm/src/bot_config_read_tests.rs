use super::*;

type Fixture = (
    tempfile::TempDir,
    Config,
    mpsc::Receiver<()>,
    mpsc::Sender<(u16, String)>,
    thread::JoinHandle<()>,
);

fn fixture() -> Fixture {
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("token");
    std::fs::write(&token_path, "self-owned-read-fixture").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (seen, incoming) = mpsc::channel();
    let (reply, response) = mpsc::channel();
    let server = thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "fresh read not received"
            );
            thread::sleep(Duration::from_millis(2));
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("GET /events?since=0&client=desktop HTTP/1.1"));
        let mut uncached = false;
        let mut authenticated = false;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            uncached |= line.eq_ignore_ascii_case("cache-control: no-cache\r\n");
            authenticated |=
                line.eq_ignore_ascii_case("authorization: Bearer self-owned-read-fixture\r\n");
        }
        assert!(uncached && authenticated);
        seen.send(()).unwrap();
        let (status, body): (u16, String) = response.recv_timeout(Duration::from_secs(5)).unwrap();
        write!(stream, "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    });
    (
        directory,
        Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "unused".into(),
            token_path,
        },
        incoming,
        reply,
        server,
    )
}

fn payload(events: &[Value]) -> String {
    events
        .iter()
        .map(|event| format!("data: {event}\n\n"))
        .collect()
}

fn row(rev: i64, pinned: bool) -> Value {
    json!({"type":"bot","rev":rev,"bot":{"id":"row","name":"Row","rev":rev,"pinned":pinned,"hidden":false}})
}

fn state() -> Arc<Mutex<Snapshot>> {
    Arc::new(Mutex::new(Snapshot {
        online: true,
        selected_bot: Some("other".into()),
        bots: vec![bot_from_value(&row(1, false)["bot"]).unwrap()],
        ..Snapshot::default()
    }))
}

fn run(status: u16, events: &[Value], live: Option<Value>) -> Snapshot {
    let (_directory, config, incoming, reply, server) = fixture();
    let state = state();
    let pending = state.clone();
    let worker =
        thread::spawn(move || bot_config_read::execute(&config, &pending, 91, "row".into()));
    incoming.recv_timeout(Duration::from_secs(5)).unwrap();
    if let Some(event) = live {
        apply_event(&state, &event);
    }
    reply.send((status, payload(events))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    state.lock().unwrap().clone()
}

#[test]
fn fresh_read_uses_own_completed_snapshot_and_never_selects_a_bot() {
    let current = run(
        200,
        &[
            json!({"type":"hello","rev":4,"catchUp":2}),
            row(3, true),
            json!({"type":"icons"}),
        ],
        None,
    );
    let observation = current.bot_config_reads[&91].as_ref().unwrap();
    assert_eq!(observation.revision, 4);
    assert_eq!(observation.bot.as_ref().unwrap().config["pinned"], true);
    assert_eq!(current.selected_bot.as_deref(), Some("other"));
    assert_eq!(current.bots[0].config["pinned"], true);
    assert_eq!(
        current.api_action_receipts[&91].target_bot_id.as_deref(),
        Some("row")
    );
    assert_eq!(
        current.api_action_receipts[&91].label,
        bot_config_read::LABEL
    );
}

#[test]
fn incomplete_failed_or_invalid_read_never_falls_back_to_cached_roster() {
    for (status, events) in [
        (503, vec![]),
        (
            200,
            vec![json!({"type":"hello","rev":4,"catchUp":2}), row(3, true)],
        ),
        (200, vec![row(3, true)]),
        (
            200,
            vec![json!({"type":"hello","rev":2,"catchUp":1}), row(3, true)],
        ),
    ] {
        let current = run(status, &events, None);
        assert!(current.bot_config_reads[&91].is_err());
        assert_ne!(
            current.api_action_receipts[&91].outcome,
            ApiActionOutcome::Succeeded
        );
        assert_eq!(current.bots[0].config["pinned"], false);
        assert!(current.online);
    }
}

#[test]
fn malformed_catchup_must_not_report_a_deleted_or_absent_bot() {
    for event in [
        json!({"type":"bot","bot":{"rev":3}}),
        json!({"bot":{"id":"row","rev":3}}),
    ] {
        let current = run(
            200,
            &[json!({"type":"hello","rev":4,"catchUp":1}), event],
            None,
        );
        assert!(
            current.bot_config_reads[&91].is_err(),
            "malformed snapshot reported successful absence"
        );
    }
}

#[test]
fn completed_absence_or_deleted_bot_is_not_a_cached_successful_configuration() {
    for events in [
        vec![json!({"type":"hello","rev":4,"catchUp":0})],
        vec![
            json!({"type":"hello","rev":4,"catchUp":1}),
            json!({"type":"bot","rev":4,"bot":{"id":"row","rev":4,"deleted":true}}),
        ],
    ] {
        let current = run(200, &events, None);
        assert!(
            current.bot_config_reads[&91]
                .as_ref()
                .unwrap()
                .bot
                .is_none()
        );
        assert_eq!(current.selected_bot.as_deref(), Some("other"));
    }
}

#[test]
fn newer_live_configuration_and_deletion_cannot_be_replaced_by_read_projection() {
    let events = [json!({"type":"hello","rev":4,"catchUp":1}), row(3, true)];
    let current = run(200, &events, Some(row(5, false)));
    assert_eq!(current.bots[0].config["rev"], 5);
    assert_eq!(current.bots[0].config["pinned"], false);
    let current = run(200, &events, Some(json!({"type":"botDeleted","id":"row"})));
    assert!(current.bots.is_empty());
    assert!(
        current.bot_config_reads[&91]
            .as_ref()
            .unwrap()
            .bot
            .is_some()
    );
}

#[test]
fn public_read_command_receipt_and_ack_share_bounded_admission() {
    let (_directory, config, incoming, reply, server) = fixture();
    let state = state();
    let (commands, receiver) = mpsc::channel();
    let runtime = Runtime(Arc::new(RuntimeCore {
        shared_file_worker: shared_files::Worker::disabled(),
        state: state.clone(),
        commands,
        next_send_id: AtomicU64::new(1),
        next_api_action_id: AtomicU64::new(1),
        remote: RemoteRuntime::new(
            remote::host::LocalHost::new(
                "http://127.0.0.1:1",
                remote::secrets::Secret::new("fixture"),
            )
            .unwrap(),
            Arc::new(remote::secrets::MemorySecrets::default()),
        ),
        host_process: Arc::new(HostProcess(Mutex::new(None))),
        shutdown: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        send_receipt_store: test_send_receipt_store(),
        memory_read_permits: Arc::new(AtomicUsize::new(0)),
        routine_webhook_permits: Arc::new(AtomicUsize::new(0)),
    }));
    let pending = state.clone();
    let host_process = runtime.0.host_process.clone();
    let worker = thread::spawn(move || {
        command_loop(
            config,
            pending,
            host_process,
            receiver,
            test_send_receipt_store(),
        )
    });
    let id = runtime.read_bot_configuration("row".into()).unwrap();
    incoming.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(state.lock().unwrap().api_action_reservations.contains(&id));
    reply
        .send((
            200,
            payload(&[json!({"type":"hello","rev":4,"catchUp":1}), row(3, true)]),
        ))
        .unwrap();
    server.join().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !runtime.snapshot().api_action_receipts.contains_key(&id) {
        assert!(std::time::Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(runtime.snapshot().bot_config_reads[&id].is_ok());
    runtime.acknowledge_api_action(id);
    runtime.0.commands.send(Command::Shutdown).unwrap();
    worker.join().unwrap();
    assert!(runtime.snapshot().bot_config_reads.is_empty());
    assert!(runtime.snapshot().api_action_receipts.is_empty());
    assert!(runtime.snapshot().api_action_reservations.is_empty());
    state
        .lock()
        .unwrap()
        .api_action_reservations
        .extend(1..=MAX_TRACKED_API_ACTIONS as u64);
    runtime.0.next_api_action_id.store(1000, Ordering::Relaxed);
    assert_eq!(
        runtime.read_bot_configuration("row".into()),
        Err(ApiActionAdmissionError::CapacityReached)
    );
}
