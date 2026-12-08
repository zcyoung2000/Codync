use super::*;

struct Request {
    body: Value,
    reply: mpsc::Sender<(u16, Value)>,
}

fn fixture() -> (
    tempfile::TempDir,
    Config,
    mpsc::Receiver<Request>,
    thread::JoinHandle<()>,
) {
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("token");
    std::fs::write(&token_path, "isolated-history-fixture").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "history request missing"
            );
            thread::sleep(Duration::from_millis(2));
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("POST /api/history "), "{line}");
        let mut length = 0;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let (reply, answer) = mpsc::channel();
        sender
            .send(Request {
                body: serde_json::from_slice(&body).unwrap(),
                reply,
            })
            .unwrap();
        let (code, body) = answer.recv_timeout(Duration::from_secs(5)).unwrap();
        let bytes = serde_json::to_vec(&body).unwrap();
        write!(stream, "HTTP/1.1 {code} Fixture\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n", bytes.len()).unwrap();
        stream.write_all(&bytes).unwrap();
    });
    (
        directory,
        Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "unused-fixture-host".into(),
            token_path,
        },
        receiver,
        worker,
    )
}

fn entry(id: &str, seq: i64, text: &str) -> Value {
    json!({"id":id,"botId":"a","seq":seq,"kind":"user","data":{"text":text}})
}

#[test]
fn main_history_update_journal_is_bounded_and_reports_evicted_sequence() {
    let mut updates = main_history::UpdateJournal::default();
    for seq in 1..=40 {
        updates.observe_entry(&entry(&format!("entry-{seq}"), seq, "message"));
    }
    let projected = updates.project();
    assert_eq!(projected["through"], "40");
    assert_eq!(projected["droppedThrough"], "8");
    assert_eq!(projected["records"].as_array().unwrap().len(), 32);
    assert_eq!(projected["records"][0]["sequence"], "9");
    assert_eq!(projected["records"][0]["kind"], "upsert");
}

#[test]
fn main_history_update_journal_sends_removals_and_invalidation_instead_of_stale_rows() {
    let mut updates = main_history::UpdateJournal::default();
    updates.observe_entry(&json!({"id":"removed","botId":"a","seq":3,"rev":2,
        "kind":"user","data":{"removed":true}}));
    updates.observe_entry(&json!({"id":"oversized","botId":"a","seq":4,"kind":"user",
        "data":{"text":"x".repeat(17 * 1024)}}));
    updates.observe_entry(&json!({"type":"malformed"}));
    updates.observe_entry(&json!({"id":"x".repeat(17 * 1024),"botId":"a","seq":5,
        "kind":"user","data":{"removed":true}}));
    updates.observe_entry(&json!({"botId":"x".repeat(17 * 1024)}));
    let projected = updates.project();
    assert_eq!(projected["records"][0]["kind"], "remove");
    assert_eq!(projected["records"][0]["rev"], 2);
    assert_eq!(projected["records"][1]["kind"], "invalidate");
    assert_eq!(projected["records"][1]["botId"], "a");
    assert_eq!(projected["records"][2]["kind"], "invalidate");
    assert_eq!(projected["records"][2]["botId"], Value::Null);
    assert_eq!(projected["records"][3]["kind"], "invalidate");
    assert_eq!(projected["records"][4]["botId"], Value::Null);
    for record in projected["records"].as_array().unwrap() {
        assert!(serde_json::to_vec(record).unwrap().len() <= 16 * 1024);
    }
}

#[test]
fn failed_same_bot_reload_preserves_window_identity_but_successful_reload_replaces_it() {
    let mut retained = main_history::MainHistory::initial("a".into(), 1);
    retained.finish_initial(&json!({"entries":[entry("first",10,"first")]}));
    let mut failed_attempt = main_history::MainHistory::initial("a".into(), 2);
    retained.restore_after_selection(&failed_attempt, true, 2);
    assert_eq!(retained.window_id, Some(1));
    assert!(retained.belongs_to_main_chat(&Snapshot {
        selected_bot: Some("a".into()), history_request_generation: 2,
        ..Snapshot::default()
    }));
    failed_attempt.finish_initial(&json!({"entries":[entry("replacement",20,"replacement")]}));
    assert_eq!(failed_attempt.window_id, Some(2));
    assert_ne!(failed_attempt.window_id, retained.window_id);
}

fn state() -> Arc<Mutex<Snapshot>> {
    let mut history = main_history::MainHistory::initial("a".into(), 0);
    history.finish_initial(&json!({"entries":[entry("existing",20,"existing")]}));
    Arc::new(Mutex::new(Snapshot {
        online: true,
        selected_bot: Some("a".into()),
        main_history: history,
        messages: vec![message_from_entry(&entry("existing", 20, "existing")).unwrap()],
        trace_messages: vec![trace_message_from_entry(&entry("existing", 20, "existing")).unwrap()],
        ..Snapshot::default()
    }))
}

fn request_older(config: &Config, state: &Arc<Mutex<Snapshot>>) {
    main_history::enqueue(state, None, |request| {
        main_history::load(config, state, request);
        true
    });
}

#[test]
fn older_page_keeps_newer_live_entry_and_tombstone() {
    let (_directory, config, requests, server) = fixture();
    let state = state();
    let pending = state.clone();
    let worker = thread::spawn(move || request_older(&config, &pending));
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        request.body,
        json!({"botId":"a","beforeSeq":20,"limit":200})
    );
    apply_event(
        &state,
        &json!({"type":"entry","entry":entry("overlap", 10, "live wins")}),
    );
    apply_event(
        &state,
        &json!({"type":"entry","entry":{"id":"removed","botId":"a","seq":9,"kind":"user","data":{"removed":true}}}),
    );
    request.reply.send((200, json!({"entries":[entry("overlap",10,"stale history"), entry("removed",9,"removed history"),entry("older",8,"older")]}))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert_eq!(
        current
            .messages
            .iter()
            .find(|message| message.id == "overlap")
            .unwrap()
            .text,
        "live wins"
    );
    assert!(
        !current
            .messages
            .iter()
            .any(|message| message.id == "removed")
    );
    assert_eq!(
        current
            .messages
            .iter()
            .map(|message| message.seq)
            .collect::<Vec<_>>(),
        [8, 10, 20]
    );
}

fn runtime(state: Arc<Mutex<Snapshot>>) -> (Runtime, mpsc::Receiver<Command>) {
    let (commands, receiver) = mpsc::channel();
    let remote = RemoteRuntime::new(
        remote::host::LocalHost::new(
            "http://127.0.0.1:1",
            remote::secrets::Secret::new("isolated-fixture"),
        )
        .unwrap(),
        Arc::new(remote::secrets::MemorySecrets::default()),
    );
    (
        Runtime(Arc::new(RuntimeCore {
            shared_file_worker: shared_files::Worker::disabled(),
            state,
            commands,
            next_send_id: AtomicU64::new(1),
            next_api_action_id: AtomicU64::new(1),
            remote,
            host_process: Arc::new(HostProcess(Mutex::new(None))),
            shutdown: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            send_receipt_store: test_send_receipt_store(),
            memory_read_permits: Arc::new(AtomicUsize::new(0)),
            routine_webhook_permits: Arc::new(AtomicUsize::new(0)),
        })),
        receiver,
    )
}

#[test]
fn public_runtime_reserves_once_and_rejects_stale_bot_and_generation() {
    let state = state();
    let (runtime, receiver) = runtime(state.clone());
    assert!(!runtime.load_older_for("b", 0));
    assert!(!runtime.load_older_for("a", 1));
    assert!(matches!(
        receiver.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    state.lock().unwrap().selected_thread = Some(ThreadSelection {
        bot_id: "a".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    assert!(runtime.load_older_for("a", 0));
    assert!(!runtime.load_older());
    assert!(state.lock().unwrap().main_history.loading);
    assert!(matches!(receiver.try_recv(), Ok(Command::LoadOlder(_))));
    assert!(matches!(
        receiver.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
}

fn page(state: &Arc<Mutex<Snapshot>>, code: u16, answer: Value) -> Value {
    let (_directory, config, requests, server) = fixture();
    let pending = state.clone();
    let worker = thread::spawn(move || request_older(&config, &pending));
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    request.reply.send((code, answer)).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    request.body
}

#[test]
fn short_page_advances_raw_cursor_and_empty_page_ends_without_another_command() {
    let state = state();
    page(
        &state,
        200,
        json!({"entries":[{"id":"invisible","botId":"a","seq":7,"kind":"tool","data":{}}]}),
    );
    assert_eq!(state.lock().unwrap().messages.len(), 1);
    assert_eq!(state.lock().unwrap().main_history.before_seq, 7);
    assert!(!state.lock().unwrap().main_history.exhausted);
    assert_eq!(page(&state, 200, json!({"entries":[]}))["beforeSeq"], 7);
    let before = state.lock().unwrap().clone();
    assert!(before.main_history.exhausted);
    let (runtime, receiver) = runtime(state.clone());
    assert!(!runtime.load_older());
    assert!(matches!(
        receiver.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    assert_eq!(*state.lock().unwrap(), before);
}

#[test]
fn host_has_more_false_is_authoritative_and_empty_true_is_retryable_error() {
    let state = state();
    page(&state, 200, json!({"entries":[],"hasMore":true}));
    let history = state.lock().unwrap().main_history.clone();
    assert!(history.error.is_some());
    assert!(!history.loading && !history.exhausted);
    assert_eq!(history.before_seq, 20);
    page(
        &state,
        200,
        json!({"entries":[entry("last",5,"last")],"hasMore":false}),
    );
    let current = state.lock().unwrap();
    assert!(current.main_history.exhausted);
    assert!(current.main_history.error.is_none());
    assert_eq!(current.main_history.before_seq, 5);
}

#[test]
fn failed_page_retains_existing_and_live_messages_then_retries_the_same_cursor() {
    let (_directory, config, requests, server) = fixture();
    let state = state();
    let pending = state.clone();
    let worker = thread::spawn(move || request_older(&config, &pending));
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    apply_event(
        &state,
        &json!({"type":"entry","entry":entry("live",25,"while waiting")}),
    );
    request
        .reply
        .send((503, json!({"error":"controlled unavailable"})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    {
        let current = state.lock().unwrap();
        assert!(current.online);
        assert_eq!(current.messages.len(), 2);
        assert!(!current.main_history.loading);
        assert!(current.main_history.error.as_ref().unwrap().contains("503"));
        assert_eq!(current.main_history.before_seq, 20);
    }
    assert_eq!(
        page(&state, 200, json!({"entries":[entry("older",10,"older")]}))["beforeSeq"],
        20
    );
    let current = state.lock().unwrap();
    assert_eq!(
        current
            .messages
            .iter()
            .map(|message| message.id.as_str())
            .collect::<Vec<_>>(),
        ["older", "existing", "live"]
    );
    assert!(current.main_history.error.is_none());
}

#[test]
fn late_success_or_failure_does_not_mutate_changed_bot_or_generation() {
    for code in [200, 503] {
        for change in ["bot", "generation"] {
            let (_directory, config, requests, server) = fixture();
            let state = state();
            let pending = state.clone();
            let worker = thread::spawn(move || request_older(&config, &pending));
            let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
            let before = {
                let mut current = state.lock().unwrap();
                let bot = if change == "bot" { "b" } else { "a" };
                current.selected_bot = Some(bot.into());
                current.history_request_generation = 2;
                current.main_history = main_history::MainHistory::initial(bot.into(), 2);
                current.main_history.finish_initial(&json!({"entries":[]}));
                current.notice = "new target notice".into();
                current.clone()
            };
            request
                .reply
                .send((code, json!({"entries":[entry("stale",10,"stale")]})))
                .unwrap();
            worker.join().unwrap();
            server.join().unwrap();
            assert_eq!(*state.lock().unwrap(), before, "{code}: {change}");
        }
    }
}

#[test]
fn main_pagination_preserves_independently_changed_thread_details() {
    for code in [200, 503] {
        let (_directory, config, requests, server) = fixture();
        let state = state();
        state.lock().unwrap().selected_thread = Some(ThreadSelection {
            bot_id: "a".into(),
            task_id: "task-before".into(),
            thread_id: "thread-before".into(),
        });
        let pending = state.clone();
        let worker = thread::spawn(move || request_older(&config, &pending));
        let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        let details = {
            let mut current = state.lock().unwrap();
            current.selected_thread = Some(ThreadSelection {
                bot_id: "b".into(),
                task_id: "task-after".into(),
                thread_id: "thread-after".into(),
            });
            current.thread_messages = vec![Message {
                bot_id: "b".into(),
                ..message_from_entry(&entry("thread-live", 40, "thread only")).unwrap()
            }];
            current.thread_title = "independent title".into();
            current.thread_status = "working".into();
            current.clone()
        };
        request
            .reply
            .send((code, json!({"entries":[entry("older",10,"older")]})))
            .unwrap();
        worker.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(request.body["botId"], "a");
        assert_eq!(current.selected_bot.as_deref(), Some("a"));
        assert_eq!(current.selected_thread, details.selected_thread);
        assert_eq!(current.thread_messages, details.thread_messages);
        assert_eq!(current.thread_title, details.thread_title);
        assert_eq!(current.thread_status, details.thread_status);
        assert!(!current.main_history.loading);
        assert_eq!(current.main_history.error.is_some(), code == 503);
        assert_eq!(current.messages.len(), if code == 200 { 2 } else { 1 });
    }
}

#[test]
fn invalid_owner_cursor_and_page_shape_preserve_messages_and_retry_gate() {
    for answer in [
        json!({"entries":[{"id":"wrong","botId":"b","seq":5}]}),
        json!({"entries":[entry("nonprogress",20,"same cursor")]}),
        json!({"entries":[entry("optimistic",0,"no stable cursor")]}),
        json!({"invalid":"missing entries"}),
    ] {
        let state = state();
        let messages = state.lock().unwrap().messages.clone();
        page(&state, 200, answer);
        let current = state.lock().unwrap();
        assert_eq!(current.messages, messages);
        assert_eq!(current.main_history.before_seq, 20);
        assert!(!current.main_history.exhausted && !current.main_history.loading);
        assert!(current.main_history.error.is_some());
        assert!(current.main_history.can_load(&current));
    }
}

#[test]
fn missing_token_and_closed_command_queue_release_the_loading_gate() {
    let state = state();
    let config = Config {
        base_url: "http://127.0.0.1:1".into(),
        port: 1,
        host_bin: "unused".into(),
        token_path: PathBuf::from("/nonexistent/nsh-history-token"),
    };
    request_older(&config, &state);
    assert!(!state.lock().unwrap().main_history.loading);
    assert!(state.lock().unwrap().main_history.error.is_some());
    let (runtime, receiver) = runtime(state.clone());
    drop(receiver);
    assert!(!runtime.load_older());
    let current = state.lock().unwrap();
    assert!(!current.main_history.loading);
    assert!(current.main_history.can_load(&current));
    assert_eq!(current.messages.len(), 1);
}

#[test]
fn initial_load_reads_raw_cursor_and_failure_restores_retryable_history_identity() {
    let (_directory, config, requests, server) = fixture();
    let state = state();
    let pending = state.clone();
    let worker = thread::spawn(move || {
        select_bot_with_token(&config, &pending, "a".into(), "isolated-fixture")
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(state.lock().unwrap().main_history.initial_loading);
    apply_event(
        &state,
        &json!({"type":"entry","entry":{"id":"existing","botId":"a","seq":20,"kind":"user","data":{"removed":true}}}),
    );
    request
        .reply
        .send((503, json!({"error":"controlled unavailable"})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    {
        let mut current = state.lock().unwrap();
        assert!(current.messages.is_empty());
        assert!(current.main_history.belongs_to_main_chat(&current));
        current.online = true;
        assert!(current.main_history.can_load(&current));
    }
    page(
        &state,
        200,
        json!({"entries":[entry("existing",19,"must stay removed"),entry("first",8,"older")]}),
    );
    assert_eq!(
        state
            .lock()
            .unwrap()
            .messages
            .iter()
            .map(|message| message.id.as_str())
            .collect::<Vec<_>>(),
        ["first"]
    );
    assert_eq!(state.lock().unwrap().main_history.before_seq, 8);
}

#[test]
fn duplicate_ids_collapse_and_a_live_restore_after_removal_wins() {
    let (_directory, config, requests, server) = fixture();
    let state = state();
    let pending = state.clone();
    let worker = thread::spawn(move || request_older(&config, &pending));
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    apply_event(
        &state,
        &json!({"type":"entry","entry":{"id":"restored","botId":"a","seq":10,"kind":"user","data":{"removed":true}}}),
    );
    apply_event(
        &state,
        &json!({"type":"entry","entry":entry("restored",10,"live restored")}),
    );
    request.reply.send((200, json!({"entries":[entry("duplicate",5,"first"),entry("duplicate",5,"last"),{"id":"restored","botId":"a","seq":10,"kind":"user","data":{"removed":true}}]}))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert_eq!(
        current
            .messages
            .iter()
            .filter(|message| message.id == "duplicate")
            .count(),
        1
    );
    assert_eq!(
        current
            .messages
            .iter()
            .find(|message| message.id == "duplicate")
            .unwrap()
            .text,
        "last"
    );
    assert_eq!(
        current
            .messages
            .iter()
            .find(|message| message.id == "restored")
            .unwrap()
            .text,
        "live restored"
    );
}

#[test]
fn initial_page_deduplicates_and_keeps_raw_cursor_when_entries_are_not_chat_rows() {
    let (_directory, config, requests, server) = fixture();
    let state = state();
    let pending = state.clone();
    let worker = thread::spawn(move || {
        select_bot_with_token(&config, &pending, "a".into(), "isolated-fixture")
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(request.body["beforeSeq"], i64::MAX);
    request.reply.send((200,json!({"entries":[entry("duplicate",7,"first"),entry("duplicate",7,"last"),{"id":"tool","botId":"a","seq":2,"kind":"tool","data":{}}]}))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert_eq!(current.messages.len(), 1);
    assert_eq!(current.messages[0].text, "last");
    assert_eq!(current.main_history.before_seq, 2);
    assert!(!current.main_history.exhausted);
    assert!(!current.main_history.initial_loading);
}

#[test]
fn failed_same_chat_reload_keeps_a_live_restore_after_an_earlier_tombstone() {
    let (_directory, config, requests, server) = fixture();
    let state = state();
    apply_event(
        &state,
        &json!({"type":"entry","entry":{"id":"restore","botId":"a","seq":10,"kind":"user","data":{"removed":true}}}),
    );
    let pending = state.clone();
    let worker = thread::spawn(move || {
        select_bot_with_token(&config, &pending, "a".into(), "isolated-fixture")
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    apply_event(
        &state,
        &json!({"type":"entry","entry":entry("restore",10,"live restore during reload")}),
    );
    request
        .reply
        .send((503, json!({"error":"controlled unavailable"})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert!(
        current
            .messages
            .iter()
            .any(|message| message.id == "restore" && message.text == "live restore during reload")
    );
    assert!(!current.main_history.removed("restore"));
}

#[test]
fn failed_main_reload_with_retained_thread_keeps_live_main_tombstone() {
    let (_directory, config, requests, server) = fixture();
    let state = state();
    let target = ThreadSelection {
        bot_id: "a".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    };
    state.lock().unwrap().selected_thread = Some(target.clone());
    let pending = state.clone();
    let worker = thread::spawn(move || {
        select_bot_with_token(&config, &pending, "a".into(), "isolated-fixture")
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    apply_event(
        &state,
        &json!({"type":"entry","entry":{"id":"existing","botId":"a","seq":20,"kind":"user","data":{"removed":true}}}),
    );
    request
        .reply
        .send((503, json!({"error":"controlled unavailable"})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert_eq!(current.selected_thread.as_ref(), Some(&target));
    assert!(current.messages.is_empty(), "deleted main row reappeared");
    assert!(current.main_history.removed("existing"));
}
