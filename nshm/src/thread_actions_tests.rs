use super::*;

fn target() -> ThreadSelection {
    ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    }
}

fn snapshot() -> Snapshot {
    let mut snapshot = Snapshot {
        online: true,
        selected_bot: Some("other".into()),
        selected_thread: Some(target()),
        thread_title: "Old".into(),
        ..Snapshot::default()
    };
    snapshot.bots.push(bot_from_value(&json!({"id":"owner","name":"Owner","work":[{"id":"task","thread":"thread","title":"Old","status":"done"},{"id":"keep","thread":"keep-thread","title":"Keep","status":"done"}]})).unwrap());
    snapshot
        .page_data
        .insert("hello".into(), json!({"renameThreads":true}).to_string());
    snapshot
}

#[test]
fn lifecycle_dispatch_rejects_unknown_host_capability_before_any_request() {
    let mut snapshot = snapshot();
    snapshot.page_data.clear();
    let state = Arc::new(Mutex::new(snapshot));
    let config = Config {
        base_url: "http://127.0.0.1:1".into(),
        port: 1,
        host_bin: String::new(),
        token_path: std::env::temp_dir().join(format!("missing-{}", uuid::Uuid::new_v4())),
    };
    api_action(
        &config,
        &state,
        "renameWork".into(),
        json!({"botId":"owner","taskId":"task","title":"New"}),
        "重命名线程".into(),
        Some(1),
    );
    assert_eq!(
        state.lock().unwrap().api_action_receipts[&1].outcome,
        ApiActionOutcome::Rejected
    );
}

struct Request {
    path: String,
    body: Value,
    respond: mpsc::Sender<(u16, Value)>,
}

fn fixture(
    count: usize,
) -> (
    Config,
    tempfile::TempDir,
    mpsc::Receiver<Request>,
    thread::JoinHandle<()>,
) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let (sender, receiver) = mpsc::channel();
    let server = thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        for _request in 0..count {
            let (mut stream, _) = loop {
                match listener.accept() {
                    Ok(connection) => break connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "missing controlled request"
                        );
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let path = first.split_whitespace().nth(1).unwrap().to_owned();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            let (respond, result) = mpsc::channel();
            sender
                .send(Request {
                    path,
                    body: serde_json::from_slice(&bytes).unwrap(),
                    respond,
                })
                .unwrap();
            let (status, body) = result.recv_timeout(Duration::from_secs(5)).unwrap();
            let body = body.to_string();
            write!(stream,"HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("token");
    std::fs::write(&token_path, "isolated-fixture-token").unwrap();
    (
        Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "unused".into(),
            token_path,
        },
        directory,
        receiver,
        server,
    )
}

#[test]
fn lifecycle_real_api_payload_receipt_and_projection_are_target_specific() {
    for (method, body) in [
        (
            "renameWork",
            json!({"botId":"owner","taskId":"task","title":"  New\n Name  "}),
        ),
        ("dropWork", json!({"botId":"owner","taskId":"task"})),
    ] {
        let (config, _directory, requests, server) = fixture(1);
        let state = Arc::new(Mutex::new(snapshot()));
        let sending_state = state.clone();
        let payload = body.clone();
        let sending = thread::spawn(move || {
            api_action(
                &config,
                &sending_state,
                method.into(),
                payload,
                "lifecycle".into(),
                Some(7),
            )
        });
        let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(request.path, format!("/api/{method}"));
        let mut expected = body;
        if method == "renameWork" {
            expected["title"] = json!("New Name");
        }
        assert_eq!(request.body, expected);
        assert_eq!(
            task(&state.lock().unwrap(), &target()).unwrap()["title"],
            "Old"
        );
        request.respond.send((200, json!({}))).unwrap();
        sending.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(
            current.api_action_receipts[&7].outcome,
            ApiActionOutcome::Succeeded
        );
        assert_eq!(
            current.api_action_receipts[&7].target_bot_id.as_deref(),
            Some("owner")
        );
        assert_eq!(current.selected_bot.as_deref(), Some("other"));
        assert_eq!(current.selected_thread, Some(target()));
        let work = current.bots[0].config["work"].as_array().unwrap();
        assert!(
            work.iter()
                .any(|task| task["id"] == "keep" && task["title"] == "Keep")
        );
        if method == "renameWork" {
            assert_eq!(current.thread_title, "New Name");
        } else {
            assert!(task(&current, &target()).is_none());
            assert_eq!(current.thread_status, "dropped");
        }
    }
}

#[test]
fn lifecycle_rejected_and_unknown_do_not_hide_or_retitle_task() {
    for (status, outcome) in [
        (400, ApiActionOutcome::Rejected),
        (503, ApiActionOutcome::Unknown),
    ] {
        let (config, _directory, requests, server) = fixture(1);
        let original = snapshot();
        let state = Arc::new(Mutex::new(original.clone()));
        let worker_state = state.clone();
        let worker = thread::spawn(move || {
            api_action(
                &config,
                &worker_state,
                "dropWork".into(),
                json!({"botId":"owner","taskId":"task"}),
                "drop".into(),
                Some(8),
            )
        });
        requests
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .respond
            .send((status, json!({"error":"controlled refusal"})))
            .unwrap();
        worker.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.bots, original.bots);
        assert_eq!(current.selected_thread, original.selected_thread);
        assert_eq!(current.api_action_receipts[&8].outcome, outcome);
    }
}

fn permission(id: &str, task: &str, seq: i64) -> Value {
    json!({"id":id,"botId":"owner","seq":seq,"kind":"permission","data":{"task":task,"title":"Approve fixture","status":"pending","options":[{"optionId":"once","name":"Allow once"}]}})
}

fn waiting() -> Snapshot {
    let mut current = snapshot();
    current.bots[0].config["work"][0]["status"] = json!("needsYou");
    current
}

#[test]
fn attention_history_lookup_filters_task_owner_preserves_thread_and_accepts_sse_terminal() {
    let (config, _directory, requests, server) = fixture(1);
    let original = waiting();
    let state = Arc::new(Mutex::new(original.clone()));
    let worker_state = state.clone();
    let worker = thread::spawn(move || load_attention(&config, &worker_state, target()));
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(request.path, "/api/history");
    assert_eq!(
        request.body,
        json!({"botId":"owner","beforeSeq":i64::MAX,"limit":100})
    );
    let mut wrong_owner = permission("wrong-owner", "task", 4);
    wrong_owner["botId"] = json!("another-bot");
    request.respond.send((200,json!({"entries":[permission("unrelated","another-task",1),permission("right","task",2),wrong_owner]}))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    {
        let current = state.lock().unwrap();
        let attention = current.task_attention.as_ref().unwrap();
        assert_eq!(attention.entries.len(), 1);
        assert_eq!(attention.card().unwrap().id, "right");
        assert!(!attention.loading);
        assert_eq!(current.selected_bot, original.selected_bot);
        assert_eq!(current.selected_thread, original.selected_thread);
        assert_eq!(current.messages, original.messages);
        assert_eq!(current.thread_messages, original.thread_messages);
        assert!(
            validate_attention_action(
                &current,
                &target(),
                "respondPermission",
                &json!({"entryId":"unrelated","optionId":"once"})
            )
            .is_err()
        );
        assert!(
            validate_attention_action(
                &current,
                &target(),
                "respondPermission",
                &json!({"entryId":"right","optionId":"once"})
            )
            .is_ok()
        );
    }
    let mut answered = permission("right", "task", 2);
    answered["data"]["status"] = json!("answered");
    answered["data"]["selected"] = json!("once");
    apply_event(&state, &json!({"type":"entry","entry":answered}));
    assert!(
        confirm_permission_action(&state, "right", Some("once"), Duration::from_millis(10)).is_ok()
    );
    assert!(
        state
            .lock()
            .unwrap()
            .task_attention
            .as_ref()
            .unwrap()
            .card()
            .is_none()
    );
}

#[test]
fn attention_missing_card_error_and_missing_credentials_are_explicit() {
    let (config, _directory, requests, server) = fixture(1);
    let state = Arc::new(Mutex::new(waiting()));
    let worker_state = state.clone();
    let worker_config = config.clone();
    let worker = thread::spawn(move || load_attention(&worker_config, &worker_state, target()));
    requests
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .respond
        .send((200, json!({"entries":[]})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    assert!(
        state
            .lock()
            .unwrap()
            .task_attention
            .as_ref()
            .unwrap()
            .notice
            .contains("未找到")
    );
    std::fs::remove_file(config.token_path.clone()).unwrap();
    load_attention(&config, &state, target());
    assert!(
        state
            .lock()
            .unwrap()
            .task_attention
            .as_ref()
            .unwrap()
            .notice
            .contains("凭据不可用")
    );
}

#[test]
fn attention_stale_selection_task_or_option_is_rejected() {
    let mut current = waiting();
    let message = task_entry(&permission("right", "task", 1), &target()).unwrap();
    current.task_attention = Some(TaskAttention {
        target: target(),
        generation: 1,
        loading: false,
        notice: String::new(),
        entries: vec![message],
    });
    let body = json!({"entryId":"right","optionId":"once"});
    assert!(
        validate_attention_action(
            &current,
            &target(),
            "respondPermission",
            &json!({"entryId":"right","optionId":"wrong"})
        )
        .is_err()
    );
    current.bots[0].config["work"][0]["status"] = json!("done");
    assert!(validate_attention_action(&current, &target(), "respondPermission", &body).is_err());
    current.bots[0].config["work"][0]["status"] = json!("needsYou");
    current.selected_thread = None;
    assert!(validate_attention_action(&current, &target(), "respondPermission", &body).is_err());
}

#[test]
fn attention_live_removal_overrides_stale_history_and_holding_signin_wins() {
    let (config, _directory, requests, server) = fixture(1);
    let state = Arc::new(Mutex::new(waiting()));
    let worker_state = state.clone();
    let worker = thread::spawn(move || load_attention(&config, &worker_state, target()));
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut removed = permission("right", "task", 1);
    removed["data"]["removed"] = json!(true);
    apply_event(&state, &json!({"type":"entry","entry":removed}));
    request
        .respond
        .send((200, json!({"entries":[permission("right","task",1)]})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    assert!(
        state
            .lock()
            .unwrap()
            .task_attention
            .as_ref()
            .unwrap()
            .card()
            .is_none()
    );
    let mut current = waiting();
    current.task_attention = Some(TaskAttention {
        target: target(),
        generation: 2,
        loading: false,
        notice: String::new(),
        entries: Vec::new(),
    });
    for (id, seq, held) in [("held", 1, vec!["message"]), ("newer", 2, vec![])] {
        observe_entry(
            &mut current,
            &json!({"id":id,"botId":"owner","seq":seq,"kind":"notice","data":{"task":"task","connectionRequest":{"kind":"agent","status":"pending","entryIds":held}}}),
        );
    }
    assert_eq!(
        current.task_attention.as_ref().unwrap().card().unwrap().id,
        "held"
    );
}

#[test]
fn attention_command_dispatches_exact_permission_and_consumes_matching_sse_confirmation() {
    let (config, _directory, requests, server) = fixture(1);
    let mut current = waiting();
    current.task_attention = Some(TaskAttention {
        target: target(),
        generation: 1,
        loading: false,
        notice: String::new(),
        entries: vec![task_entry(&permission("approve", "task", 1), &target()).unwrap()],
    });
    let state = Arc::new(Mutex::new(current));
    let worker_state = state.clone();
    let worker = thread::spawn(move || {
        handle_action(
            &config,
            &worker_state,
            21,
            target(),
            "respondPermission".into(),
            json!({"entryId":"approve","optionId":"once"}),
        )
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(request.path, "/api/respondPermission");
    assert_eq!(request.body, json!({"entryId":"approve","optionId":"once"}));
    assert_eq!(
        state.lock().unwrap().task_attention_actions.get("approve"),
        Some(&21)
    );
    let mut answered = permission("approve", "task", 1);
    answered["data"]["status"] = json!("answered");
    answered["data"]["selected"] = json!("once");
    apply_event(&state, &json!({"type":"entry","entry":answered}));
    state.lock().unwrap().bots[0].config["work"][0]["status"] = json!("working");
    request.respond.send((200, json!({}))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert_eq!(
        current.api_action_receipts[&21].outcome,
        ApiActionOutcome::Succeeded
    );
    assert_eq!(
        current.api_action_receipts[&21].target_bot_id.as_deref(),
        Some("owner")
    );
    assert!(current.task_attention_actions.is_empty());
}

#[test]
fn attention_unknown_blocks_repeat_across_cache_replacement_and_terminal_sse_unlocks() {
    let (config, _directory, requests, server) = fixture(1);
    let mut current = waiting();
    let attention = TaskAttention {
        target: target(),
        generation: 1,
        loading: false,
        notice: String::new(),
        entries: vec![task_entry(&permission("approve", "task", 1), &target()).unwrap()],
    };
    current.task_attention = Some(attention.clone());
    let state = Arc::new(Mutex::new(current));
    let worker_state = state.clone();
    let worker_config = config.clone();
    let worker = thread::spawn(move || {
        handle_action(
            &worker_config,
            &worker_state,
            22,
            target(),
            "respondPermission".into(),
            json!({"entryId":"approve","optionId":"once"}),
        )
    });
    requests
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .respond
        .send((503, json!({"error":"unconfirmed"})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    {
        let mut current = state.lock().unwrap();
        assert_eq!(
            current.api_action_receipts[&22].outcome,
            ApiActionOutcome::Unknown
        );
        current.task_attention = None;
        current.task_attention = Some(attention);
    }
    handle_action(
        &config,
        &state,
        23,
        target(),
        "respondPermission".into(),
        json!({"entryId":"approve","optionId":"once"}),
    );
    assert_eq!(
        state.lock().unwrap().api_action_receipts[&23].outcome,
        ApiActionOutcome::Rejected
    );
    assert_eq!(
        state.lock().unwrap().task_attention_actions.get("approve"),
        Some(&22)
    );
    let mut answered = permission("approve", "task", 1);
    answered["data"]["status"] = json!("expired");
    apply_event(&state, &json!({"type":"entry","entry":answered}));
    assert!(state.lock().unwrap().task_attention_actions.is_empty());
}

#[test]
fn lifecycle_archive_projection_and_unstarted_work_keep_other_bots_and_history() {
    let mut current = snapshot();
    current.page_data.insert("threads".into(),json!({"threads":[{"botId":"owner","id":"archive","thread":"archived-thread","title":"Archived","status":"done"},{"botId":"different","id":"archive","thread":"other","title":"Keep","status":"done"}]}).to_string());
    let history = current.thread_messages.clone();
    let mut body = json!({"botId":"owner","taskId":"archive","title":"Archive new"});
    validate_lifecycle(&current, "renameWork", &mut body).unwrap();
    project_lifecycle(&mut current, "renameWork", &body, None);
    project_lifecycle(
        &mut current,
        "dropWork",
        &json!({"botId":"owner","taskId":"archive"}),
        None,
    );
    let page: Value = serde_json::from_str(&current.page_data["threads"]).unwrap();
    assert_eq!(page["threads"].as_array().unwrap().len(), 1);
    assert_eq!(page["threads"][0]["botId"], "different");
    assert_eq!(current.thread_messages, history);
    assert_eq!(current.selected_thread, Some(target()));
    current.bots[0].config["work"][0]
        .as_object_mut()
        .unwrap()
        .remove("thread");
    current.bots[0].config["work"][0]["status"] = json!("waiting");
    assert!(
        validate_lifecycle(
            &current,
            "dropWork",
            &mut json!({"botId":"owner","taskId":"task"})
        )
        .is_ok()
    );
}

#[test]
fn attention_paginated_history_uses_cursor_and_does_not_publish_other_tasks() {
    let (config, _directory, requests, server) = fixture(2);
    let state = Arc::new(Mutex::new(waiting()));
    let worker_state = state.clone();
    let worker = thread::spawn(move || load_attention(&config, &worker_state, target()));
    let first = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    first.respond.send((200,json!({"entries":(101..201).map(|seq|permission(&format!("other-{seq}"),"other-task",seq)).collect::<Vec<_>>()}))).unwrap();
    let second = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(second.body["beforeSeq"], 101);
    second
        .respond
        .send((200, json!({"entries":[permission("older-card","task",50)]})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    let attention = current.task_attention.as_ref().unwrap();
    assert_eq!(attention.entries.len(), 1);
    assert_eq!(attention.card().unwrap().id, "older-card");
    assert!(current.messages.is_empty());
    assert!(current.thread_messages.is_empty());
}

#[test]
fn attention_decision_http_acceptance_without_card_terminal_remains_unknown() {
    let (config, _directory, requests, server) = fixture(1);
    let mut current = waiting();
    let decision = json!({"id":"decision","botId":"owner","seq":1,"kind":"notice","data":{"task":"task","decision":true,"question":"Choose","choices":["one","two"],"status":"pending"}});
    current.task_attention = Some(TaskAttention {
        target: target(),
        generation: 1,
        loading: false,
        notice: String::new(),
        entries: vec![task_entry(&decision, &target()).unwrap()],
    });
    assert!(
        validate_attention_action(
            &current,
            &target(),
            "respondDecision",
            &json!({"entryId":"decision","option":"not offered"})
        )
        .is_err()
    );
    let state = Arc::new(Mutex::new(current));
    let worker_state = state.clone();
    let worker = thread::spawn(move || {
        handle_action(
            &config,
            &worker_state,
            24,
            target(),
            "respondDecision".into(),
            json!({"entryId":"decision","option":"two"}),
        )
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(request.path, "/api/respondDecision");
    assert_eq!(request.body, json!({"entryId":"decision","option":"two"}));
    request.respond.send((200, json!({}))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    assert_eq!(
        state.lock().unwrap().api_action_receipts[&24].outcome,
        ApiActionOutcome::Unknown
    );
    assert_eq!(
        state.lock().unwrap().task_attention_actions.get("decision"),
        Some(&24)
    );
    let mut terminal = decision;
    terminal["data"]["status"] = json!("answered");
    apply_event(&state, &json!({"type":"entry","entry":terminal}));
    assert!(state.lock().unwrap().task_attention_actions.is_empty());
    assert!(
        state
            .lock()
            .unwrap()
            .task_attention
            .as_ref()
            .unwrap()
            .card()
            .is_none()
    );
}

#[test]
fn attention_lookup_is_bounded_and_obsolete_response_cannot_replace_new_target() {
    let (config, _directory, requests, server) = fixture(5);
    let state = Arc::new(Mutex::new(waiting()));
    let worker_state = state.clone();
    let worker = thread::spawn(move || load_attention(&config, &worker_state, target()));
    for page in 0..5 {
        let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        let end = 1000 - page * 100;
        request.respond.send((200,json!({"entries":(end-100..end).map(|seq|permission(&format!("unrelated-{seq}"),"other-task",seq)).collect::<Vec<_>>()}))).unwrap();
    }
    worker.join().unwrap();
    server.join().unwrap();
    assert!(
        state
            .lock()
            .unwrap()
            .task_attention
            .as_ref()
            .unwrap()
            .notice
            .contains("500")
    );
    let (config, _directory, requests, server) = fixture(1);
    let worker_state = state.clone();
    let worker = thread::spawn(move || load_attention(&config, &worker_state, target()));
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    let other = ThreadSelection {
        bot_id: "other".into(),
        task_id: "other-task".into(),
        thread_id: "other-thread".into(),
    };
    {
        let mut current = state.lock().unwrap();
        current.selected_thread = Some(other.clone());
        current.task_attention = Some(TaskAttention {
            target: other.clone(),
            generation: 99,
            loading: false,
            notice: "New context".into(),
            entries: Vec::new(),
        });
    }
    request
        .respond
        .send((200, json!({"entries":[permission("late","task",1)]})))
        .unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    let attention = current.task_attention.as_ref().unwrap();
    assert_eq!(attention.target, other);
    assert!(attention.entries.is_empty());
    assert_eq!(attention.notice, "New context");
    assert_eq!(current.selected_thread, Some(other));
}

#[test]
fn attention_known_not_sent_retains_card_and_releases_submission_lock() {
    let mut current = waiting();
    current.task_attention = Some(TaskAttention {
        target: target(),
        generation: 1,
        loading: false,
        notice: String::new(),
        entries: vec![task_entry(&permission("approve", "task", 1), &target()).unwrap()],
    });
    let state = Arc::new(Mutex::new(current));
    let config = Config {
        base_url: "http://127.0.0.1:1".into(),
        port: 1,
        host_bin: String::new(),
        token_path: std::env::temp_dir().join(format!("missing-{}", uuid::Uuid::new_v4())),
    };
    handle_action(
        &config,
        &state,
        25,
        target(),
        "respondPermission".into(),
        json!({"entryId":"approve","optionId":"once"}),
    );
    let current = state.lock().unwrap();
    assert_eq!(
        current.api_action_receipts[&25].outcome,
        ApiActionOutcome::NotSent
    );
    assert!(current.task_attention_actions.is_empty());
    assert_eq!(
        current.task_attention.as_ref().unwrap().card().unwrap().id,
        "approve"
    );
}

#[test]
fn lifecycle_late_rename_ack_does_not_overwrite_newer_host_title() {
    let (config, _directory, requests, server) = fixture(1);
    let state = Arc::new(Mutex::new(snapshot()));
    let worker_state = state.clone();
    let worker = thread::spawn(move || {
        api_action(
            &config,
            &worker_state,
            "renameWork".into(),
            json!({"botId":"owner","taskId":"task","title":"First submitted"}),
            "rename".into(),
            Some(30),
        )
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut newer = state.lock().unwrap().bots[0].config.clone();
    newer["work"][0]["title"] = json!("Newer Host title");
    apply_event(&state, &json!({"type":"bot","bot":newer}));
    request.respond.send((200, json!({}))).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert_eq!(
        task(&current, &target()).unwrap()["title"],
        "Newer Host title"
    );
    assert_eq!(current.thread_title, "Newer Host title");
    assert_eq!(
        current.api_action_receipts[&30].outcome,
        ApiActionOutcome::Succeeded
    );
}
