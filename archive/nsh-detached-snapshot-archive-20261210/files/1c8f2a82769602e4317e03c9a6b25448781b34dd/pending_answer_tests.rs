use super::*;
use std::net::TcpListener;

fn card() -> Message {
    Message {
        id: "question".into(),
        bot_id: "owner".into(),
        seq: 10,
        kind: "notice".into(),
        text: "Which result?".into(),
        status: "pending".into(),
        data: json!({"decision":true,"status":"pending","question":"Which result?","choices":["A","B"]}),
    }
}

fn current() -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some("owner".into()),
        messages: vec![card()],
        bots: vec![BotSummary {
            id: "owner".into(),
            name: "Owner".into(),
            backend: "fixture".into(),
            status: "waiting".into(),
            activity: String::new(),
            unread: 0,
            config: json!({}),
        }],
        ..Snapshot::default()
    }
}

fn runtime(config: Config, snapshot: Snapshot) -> (Runtime, thread::JoinHandle<()>) {
    let state = Arc::new(Mutex::new(snapshot));
    let (commands, receiver) = mpsc::channel();
    let runtime = Runtime(Arc::new(RuntimeCore {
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
    }));
    let host = runtime.0.host_process.clone();
    let worker = thread::spawn(move || command_loop(config, state, host, receiver));
    (runtime, worker)
}

fn stop(runtime: Runtime, worker: thread::JoinHandle<()>) -> Snapshot {
    runtime.0.commands.send(Command::Shutdown).unwrap();
    worker.join().unwrap();
    runtime.snapshot()
}

type WireFixture = (
    tempfile::TempDir,
    Config,
    mpsc::Receiver<Value>,
    mpsc::Sender<(u16, Value)>,
    thread::JoinHandle<()>,
);

fn fixture() -> WireFixture {
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("self-owned-token");
    std::fs::write(&token_path, "pending-question-fixture").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let (incoming, seen) = mpsc::channel();
    let (reply, response) = mpsc::channel::<(u16, Value)>();
    let server = thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "No public Runtime send reached controlled server"
                    );
                    thread::yield_now();
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "POST /api/send HTTP/1.1\r\n");
        let mut length = 0;
        let mut authenticated = false;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            authenticated |=
                line.eq_ignore_ascii_case("authorization: Bearer pending-question-fixture\r\n");
            if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse::<usize>().unwrap();
            }
        }
        assert!(authenticated);
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        incoming
            .send(serde_json::from_slice(&body).unwrap())
            .unwrap();
        let (status, body) = response.recv_timeout(Duration::from_secs(5)).unwrap();
        let body = body.to_string();
        write!(stream, "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    });
    (
        directory,
        Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "unused".into(),
            token_path,
        },
        seen,
        reply,
        server,
    )
}

fn event(card: &Message) -> Value {
    json!({"type":"entry","entry":{"id":card.id,"botId":card.bot_id,"kind":card.kind,"seq":card.seq,"data":card.data}})
}

fn accepted_events(body: &Value) -> (Value, Value) {
    let user = json!({"type":"entry","entry":{"id":"answer-user","botId":"owner","kind":"user","seq":11,
        "data":{"text":body["text"],"status":"sent","from":"decision","clientNonce":body["clientNonce"],"decisionId":"question","decisionChoice":"my answer"}}});
    let mut answered = card();
    answered.data["status"] = json!("answered");
    answered.data["selected"] = json!("my answer");
    (user, event(&answered))
}

#[test]
fn public_runtime_answer_uses_exact_plain_text_wire_and_requires_two_confirming_events() {
    for reverse in [false, true] {
        let (_directory, config, incoming, reply, server) = fixture();
        let (runtime, worker) = runtime(config, current());
        let target = Target::from_card(&card()).unwrap();
        let id = runtime
            .answer_pending_question(target.clone(), " my answer ".into())
            .unwrap();
        let body = incoming.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(body["botId"], "owner");
        assert_eq!(body["text"], "my answer");
        assert_eq!(
            body.as_object().unwrap().len(),
            3,
            "No invented typed respondDecision, taskId, attachments, or quoted command"
        );
        assert!(
            body["clientNonce"]
                .as_str()
                .unwrap()
                .starts_with("nsh-question-")
        );
        let duplicate = runtime
            .answer_pending_question(target, "different words".into())
            .unwrap();
        let (user, answered) = accepted_events(&body);
        let (first, second) = if reverse {
            (&answered, &user)
        } else {
            (&user, &answered)
        };
        apply_event(&runtime.0.state, first);
        assert_eq!(
            runtime.snapshot().pending_answers[&id].outcome,
            ApiActionOutcome::Unknown
        );
        apply_event(&runtime.0.state, second);
        runtime.acknowledge_api_action(id);
        reply.send((200, json!({}))).unwrap();
        let snapshot = stop(runtime, worker);
        server.join().unwrap();
        assert_eq!(
            snapshot.pending_answers[&id].outcome,
            ApiActionOutcome::Succeeded
        );
        assert_eq!(
            snapshot.api_action_receipts[&duplicate].outcome,
            ApiActionOutcome::NotSent
        );
        assert!(
            !snapshot.api_action_receipts.contains_key(&id),
            "ACK does not recreate a receipt after late HTTP"
        );
        assert!(
            snapshot.send_receipts.is_empty(),
            "Question state does not rewrite main Composer delivery"
        );
    }
}

#[test]
fn http_200_or_wrong_card_nonce_owner_version_and_thread_do_not_prove_an_answer() {
    let (_directory, config, incoming, reply, server) = fixture();
    let (runtime, worker) = runtime(config, current());
    let id = runtime
        .answer_pending_question(Target::from_card(&card()).unwrap(), "my answer".into())
        .unwrap();
    let body = incoming.recv_timeout(Duration::from_secs(5)).unwrap();
    let (user, answered) = accepted_events(&body);
    for wrong in ["botId", "nonce", "decisionId", "task", "thread"] {
        let mut stale = user.clone();
        match wrong {
            "botId" => stale["entry"]["botId"] = json!("other"),
            "nonce" => stale["entry"]["data"]["clientNonce"] = json!("old-request"),
            "decisionId" => stale["entry"]["data"]["decisionId"] = json!("other-question"),
            "task" => stale["entry"]["data"]["task"] = json!("another-task"),
            _ => stale["entry"]["data"]["thread"] = json!({"id":"another-lane"}),
        }
        apply_event(&runtime.0.state, &stale);
        apply_event(&runtime.0.state, &answered);
        assert_eq!(
            runtime.snapshot().pending_answers[&id].outcome,
            ApiActionOutcome::Unknown
        );
    }
    let mut changed = answered.clone();
    changed["entry"]["data"]["question"] = json!("New question");
    apply_event(&runtime.0.state, &changed);
    apply_event(&runtime.0.state, &user);
    assert_eq!(
        runtime.snapshot().pending_answers[&id].outcome,
        ApiActionOutcome::Unknown
    );
    reply.send((200, json!({"entry":user["entry"]}))).unwrap();
    let snapshot = stop(runtime, worker);
    server.join().unwrap();
    assert_eq!(
        snapshot.api_action_receipts[&id].outcome,
        ApiActionOutcome::Unknown
    );
    assert!(blocked(&snapshot, "owner"));
}

#[test]
fn public_callback_rechecks_stale_offline_deleted_and_unsupported_questions_without_transport() {
    let target = Target::from_card(&card()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    for mutation in [
        "offline",
        "other-bot",
        "question",
        "deleted",
        "terminal",
        "type",
        "thread",
        "choices-only",
        "new-question",
    ] {
        let mut state = current();
        match mutation {
            "offline" => state.online = false,
            "other-bot" => state.selected_bot = Some("other".into()),
            "question" => state.messages[0].data["question"] = json!("Changed"),
            "deleted" => state.messages.clear(),
            "terminal" => state.messages[0].data["status"] = json!("answered"),
            "type" => state.messages[0].kind = "permission".into(),
            "thread" => state.messages[0].data["thread"] = json!({"id":"lane"}),
            "choices-only" => state.messages[0].data["ownWords"] = json!(false),
            _ => {
                let mut newer = card();
                newer.id = "new-question".into();
                newer.seq = 12;
                state.messages.push(newer);
            }
        }
        let config = Config {
            base_url: "http://127.0.0.1:1".into(),
            port: 1,
            host_bin: "unused".into(),
            token_path: directory.path().join("absent"),
        };
        let (runtime, worker) = runtime(config, state);
        let id = runtime
            .answer_pending_question(target.clone(), "my answer".into())
            .unwrap();
        let snapshot = stop(runtime, worker);
        assert_eq!(
            snapshot.api_action_receipts[&id].outcome,
            ApiActionOutcome::NotSent,
            "{mutation}"
        );
        assert!(snapshot.pending_answers.is_empty());
    }
}

#[test]
fn deterministic_rejection_is_retryable_but_unknown_cannot_be_replayed_or_ack_unlocked() {
    for status in [400, 503] {
        let (_directory, config, incoming, reply, server) = fixture();
        let (runtime, worker) = runtime(config, current());
        let id = runtime
            .answer_pending_question(Target::from_card(&card()).unwrap(), "my answer".into())
            .unwrap();
        incoming.recv_timeout(Duration::from_secs(5)).unwrap();
        runtime.acknowledge_pending_question(id);
        reply
            .send((status, json!({"error":"controlled refusal"})))
            .unwrap();
        let mut snapshot = stop(runtime, worker);
        server.join().unwrap();
        if status == 400 {
            assert!(!blocked(&snapshot, "owner"));
            assert!(!snapshot.pending_answers.contains_key(&id));
        } else {
            assert!(blocked(&snapshot, "owner"));
            assert_eq!(
                snapshot.pending_answers[&id].outcome,
                ApiActionOutcome::Unknown
            );
            assert!(
                validate(
                    &snapshot,
                    &Target::from_card(&card()).unwrap(),
                    "edited answer"
                )
                .is_err()
            );
            let mut next = card();
            next.id = "new-question".into();
            next.seq = 13;
            snapshot.messages = vec![next.clone()];
            assert!(validate(&snapshot, &Target::from_card(&next).unwrap(), "new answer").is_err());
        }
    }
}

#[test]
fn typed_option_labels_and_numbers_keep_official_priority_and_commands_are_not_dispatched() {
    let state = current();
    let target = Target::from_card(&card()).unwrap();
    assert_eq!(validate(&state, &target, "2"), Ok("B".into()));
    assert_eq!(validate(&state, &target, "a"), Ok("A".into()));
    assert!(validate(&state, &target, "  ").is_err());
    assert!(validate(&state, &target, "/run anything").is_err());
}
