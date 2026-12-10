use super::*;

fn target() -> Target {
    Target {
        bot_id: "a".into(),
        entry_id: "entry".into(),
        seq: 12,
    }
}

fn entry(revision: i64, reactions: Value) -> Value {
    json!({"id":"entry","botId":"a","seq":12,"rev":revision,"kind":"agent","data":{"text":"reply","final":true,"reactions":reactions}})
}

fn snapshot() -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some("a".into()),
        bots: vec![BotSummary {
            id: "a".into(),
            name: "same".into(),
            backend: "fixture".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({}),
        }],
        messages: vec![message_from_entry(&entry(1, json!([]))).unwrap()],
        ..Snapshot::default()
    }
}

fn request(operation: Operation) -> Request {
    Request {
        id: 9,
        generation: 3,
        target: target(),
        operation,
    }
}

fn run(operation: Operation, response: Option<(u16, Value)>) -> (Snapshot, Value, String) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let worker = thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let stream = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "request not dispatched"
            );
            thread::sleep(Duration::from_millis(2));
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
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
        if let Some((status, value)) = response {
            let text = value.to_string();
            write!(reader.get_mut(), "HTTP/1.1 {status} result\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/json\r\n\r\n{text}", text.len()).unwrap();
        }
        (serde_json::from_slice(&bytes).unwrap(), first)
    });
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("token");
    std::fs::write(&token_path, "reaction-fixture-only").unwrap();
    let config = Config {
        base_url: format!("http://127.0.0.1:{port}"),
        port,
        host_bin: "unused".into(),
        token_path,
    };
    let state = Arc::new(Mutex::new(snapshot()));
    let request = request(operation);
    enqueue(&state, request.clone(), |_| true).unwrap();
    execute(&config, &state, request);
    let (body, path) = worker.join().unwrap();
    let result = state.lock().unwrap().clone();
    (result, body, path)
}

#[test]
fn canonical_response_is_preserved_without_replacing_message_or_selection() {
    let (snapshot, body, path) = run(
        Operation::Toggle("👍".into()),
        Some((200, json!({"entry":entry(8,json!(["👍"]))}))),
    );
    assert!(path.starts_with("POST /api/react "));
    assert_eq!(body, json!({"entryId":"entry","emoji":"👍"}));
    let slot = &snapshot.reaction_actions.results[&9];
    assert_eq!(slot.request, request(Operation::Toggle("👍".into())));
    let result = slot.completion.as_ref().unwrap();
    assert_eq!(result.outcome, ApiActionOutcome::Succeeded);
    assert_eq!(
        result.observation.as_ref().unwrap().source,
        Source::CanonicalResponse
    );
    assert_eq!(snapshot.messages[0].data["reactions"], json!([]));
    assert_eq!(snapshot.selected_bot.as_deref(), Some("a"));
    assert!(snapshot.api_action_receipts.is_empty());
}

#[test]
fn missing_or_malformed_canonical_is_unknown_despite_http_success() {
    for invalid in [
        json!({}),
        json!({"entry":entry(8,json!(12))}),
        json!({"entry": {"id":"entry","botId":"a","seq":12,"kind":"user","data":{}}}),
    ] {
        let (snapshot, _, _) = run(Operation::Toggle("👍".into()), Some((200, invalid)));
        let result = snapshot.reaction_actions.results[&9]
            .completion
            .as_ref()
            .unwrap();
        assert_eq!(result.outcome, ApiActionOutcome::Unknown);
        assert!(result.observation.is_none());
    }
}

#[test]
fn response_loss_and_host_rejection_are_distinct() {
    for (response, expected) in [
        (None, ApiActionOutcome::Unknown),
        (
            Some((400, json!({"error":"not a message"}))),
            ApiActionOutcome::Rejected,
        ),
    ] {
        let (snapshot, _, _) = run(Operation::Toggle("👍".into()), response);
        assert_eq!(
            snapshot.reaction_actions.results[&9]
                .completion
                .as_ref()
                .unwrap()
                .outcome,
            expected
        );
    }
}

#[test]
fn explicit_read_uses_exact_bounded_history_and_does_not_repeat_toggle() {
    let (snapshot, body, path) = run(
        Operation::Read,
        Some((200, json!({"entries":[entry(9,json!(["👍"]))]}))),
    );
    assert!(path.starts_with("POST /api/history "));
    assert_eq!(body, json!({"botId":"a","beforeSeq":13,"limit":1}));
    assert_eq!(
        snapshot.reaction_actions.results[&9]
            .completion
            .as_ref()
            .unwrap()
            .observation
            .as_ref()
            .unwrap()
            .source,
        Source::ExplicitFreshRead
    );
}

#[test]
fn unlocated_history_result_is_not_reported_deleted_or_confirmed() {
    for response in [
        json!({"entries":[]}),
        json!({"entries":[{"id":"older","seq":11,"botId":"a"}]}),
    ] {
        let (snapshot, _, _) = run(Operation::Read, Some((200, response)));
        let result = snapshot.reaction_actions.results[&9]
            .completion
            .as_ref()
            .unwrap();
        assert_eq!(result.outcome, ApiActionOutcome::Unknown);
        assert!(result.detail.contains("不代表已删除"));
    }
}

#[test]
fn canonical_checks_owner_entry_seq_kind_removed_and_real_revision() {
    for (key, value) in [
        ("id", json!("other")),
        ("botId", json!("b")),
        ("seq", json!(13)),
        ("kind", json!("permission")),
        ("rev", json!(null)),
    ] {
        let mut value_entry = entry(8, json!([]));
        value_entry[key] = value;
        assert!(observation(&value_entry, &target(), Source::CanonicalResponse).is_err());
    }
    let mut removed = entry(8, json!([]));
    removed["data"]["removed"] = json!(true);
    assert!(observation(&removed, &target(), Source::CanonicalResponse).is_err());
}

#[test]
fn real_revision_prevents_late_canonical_overwriting_newer_sse_reactions() {
    let mut snapshot = snapshot();
    snapshot.reaction_actions.observe(
        observation(
            &entry(8, json!(["👍"])),
            &target(),
            Source::CanonicalResponse,
        )
        .unwrap(),
    );
    observe_event(&mut snapshot, &entry(10, json!(["❤️"])));
    snapshot.reaction_actions.observe(
        observation(
            &entry(9, json!(["👍", "👀"])),
            &target(),
            Source::CanonicalResponse,
        )
        .unwrap(),
    );
    assert_eq!(
        snapshot.reaction_actions.observations[&target()].reactions,
        vec!["❤️"]
    );
    assert_eq!(
        snapshot.reaction_actions.observations[&target()].revision,
        10
    );
}

#[test]
fn bounded_admission_and_failed_dispatch_do_not_evict_existing_results() {
    let state = Arc::new(Mutex::new(snapshot()));
    for id in 0..CAPACITY as u64 {
        let mut request = request(Operation::Read);
        request.id = id;
        enqueue(&state, request, |_| false).unwrap();
    }
    assert!(
        enqueue(&state, request(Operation::Read), |_| panic!(
            "full channel dispatched"
        ))
        .is_err()
    );
    assert_eq!(
        state.lock().unwrap().reaction_actions.results.len(),
        CAPACITY
    );
    assert!(
        state
            .lock()
            .unwrap()
            .reaction_actions
            .results
            .values()
            .all(|slot| slot.completion.as_ref().unwrap().outcome == ApiActionOutcome::NotSent)
    );
}

#[test]
fn preflight_rechecks_deleted_or_offline_target_without_transport() {
    let directory = tempfile::tempdir().unwrap();
    let config = Config {
        base_url: "http://127.0.0.1:1".into(),
        port: 1,
        host_bin: "unused".into(),
        token_path: directory.path().join("absent"),
    };
    let state = Arc::new(Mutex::new(snapshot()));
    let request = request(Operation::Toggle("👍".into()));
    enqueue(&state, request.clone(), |_| true).unwrap();
    state.lock().unwrap().messages.clear();
    execute(&config, &state, request);
    assert_eq!(
        state.lock().unwrap().reaction_actions.results[&9]
            .completion
            .as_ref()
            .unwrap()
            .outcome,
        ApiActionOutcome::NotSent
    );
}

#[test]
fn joint_capacity_preserves_inflight_revision_observation() {
    let state = Arc::new(Mutex::new(snapshot()));
    enqueue(&state, request(Operation::Toggle("👍".into())), |_| true).unwrap();
    let mut current = state.lock().unwrap();
    observe_event(&mut current, &entry(10, json!(["❤️"])));
    for index in 0..CAPACITY {
        current.reaction_actions.observe(Observation {
            target: Target {
                bot_id: "z".into(),
                entry_id: format!("other-{index}"),
                seq: index as i64,
            },
            revision: 1,
            reactions: Vec::new(),
            source: Source::CanonicalResponse,
        });
    }
    assert_eq!(current.reaction_actions.observations.len(), CAPACITY);
    current.reaction_actions.observe(
        observation(
            &entry(9, json!(["👍"])),
            &target(),
            Source::CanonicalResponse,
        )
        .unwrap(),
    );
    assert_eq!(
        current.reaction_actions.observations[&target()].revision,
        10
    );
    assert_eq!(
        current.reaction_actions.observations[&target()].reactions,
        ["❤️"]
    );
    assert!(current.reaction_actions.results[&9].completion.is_none());
}

#[test]
fn joint_command_ack_keeps_inflight_slot_but_releases_completed_slot() {
    let directory = tempfile::tempdir().unwrap();
    let config = Config {
        base_url: "http://127.0.0.1:1".into(),
        port: 1,
        host_bin: "unused".into(),
        token_path: directory.path().join("absent"),
    };
    let state = Arc::new(Mutex::new(snapshot()));
    enqueue(&state, request(Operation::Read), |_| true).unwrap();
    let mut completed = request(Operation::Read);
    completed.id = 10;
    enqueue(&state, completed, |_| false).unwrap();
    let (commands, receiver) = mpsc::channel();
    commands.send(Command::AcknowledgeReaction(9)).unwrap();
    commands.send(Command::AcknowledgeReaction(10)).unwrap();
    drop(commands);
    command_loop(
        config,
        state.clone(),
        Arc::new(HostProcess(Mutex::new(None))),
        receiver,
        test_send_receipt_store(),
    );
    let current = state.lock().unwrap();
    assert!(current.reaction_actions.results.contains_key(&9));
    assert!(!current.reaction_actions.results.contains_key(&10));
}

#[test]
fn joint_thread_event_preserves_live_revision_files_and_other_context() {
    let mut initial = snapshot();
    initial.selected_thread = Some(ThreadSelection {
        bot_id: "a".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    let mut thread_entry = entry(8, json!(["👍"]));
    thread_entry["botId"] = json!("thread");
    thread_entry["data"]["files"] = json!([{"id":"shared-file","name":"fixture.txt"}]);
    initial.thread_messages = vec![message_from_entry(&thread_entry).unwrap()];
    let thread_target = Target {
        bot_id: "thread".into(),
        ..target()
    };
    initial
        .reaction_actions
        .observe(observation(&thread_entry, &thread_target, Source::CanonicalResponse).unwrap());
    let main = initial.messages.clone();
    let state = Arc::new(Mutex::new(initial));
    let mut mismatched = thread_entry.clone();
    mismatched["rev"] = json!(11);
    mismatched["data"]["reactions"] = json!(["👀"]);
    apply_event(
        &state,
        &json!({"type":"threadEntry","thread":"other-thread","entry":mismatched}),
    );
    assert_eq!(
        state.lock().unwrap().reaction_actions.observations[&thread_target].revision,
        8
    );
    thread_entry["rev"] = json!(10);
    thread_entry["data"]["reactions"] = json!(["❤️"]);
    apply_event(
        &state,
        &json!({"type":"threadEntry","thread":"thread","entry":thread_entry}),
    );
    let mut current = state.lock().unwrap();
    let mut late = thread_entry.clone();
    late["rev"] = json!(9);
    late["data"]["reactions"] = json!(["👍"]);
    current
        .reaction_actions
        .observe(observation(&late, &thread_target, Source::CanonicalResponse).unwrap());
    assert_eq!(
        current.reaction_actions.observations[&thread_target].revision,
        10
    );
    assert_eq!(
        current.reaction_actions.observations[&thread_target].reactions,
        ["❤️"]
    );
    assert_eq!(
        current.thread_messages[0].data["files"],
        thread_entry["data"]["files"]
    );
    assert_eq!(current.messages, main);
    assert_eq!(current.selected_bot.as_deref(), Some("a"));
    assert_eq!(current.selected_thread.as_ref().unwrap().task_id, "task");
    current.selected_thread = Some(ThreadSelection {
        bot_id: "a".into(),
        task_id: "other-task".into(),
        thread_id: "other-thread".into(),
    });
    current.thread_messages.clear();
    drop(current);
    thread_entry["rev"] = json!(12);
    thread_entry["data"]["reactions"] = json!(["👀"]);
    apply_event(
        &state,
        &json!({"type":"threadEntry","thread":"thread","entry":thread_entry}),
    );
    let current = state.lock().unwrap();
    assert_eq!(
        current.reaction_actions.observations[&thread_target].revision,
        12
    );
    assert!(current.thread_messages.is_empty());
    assert_eq!(current.messages, main);
    assert_eq!(
        current.selected_thread.as_ref().unwrap().task_id,
        "other-task"
    );
}

#[test]
fn joint_observation_rejects_metadata_beyond_official_reaction_limits() {
    for invalid in [json!(vec!["👍"; 9]), json!(["x".repeat(33)])] {
        assert!(observation(&entry(8, invalid), &target(), Source::CanonicalResponse).is_err());
    }
    assert!(
        observation(
            &entry(8, json!(["👨‍👩‍👧‍👦"])),
            &target(),
            Source::CanonicalResponse
        )
        .is_ok()
    );
}
