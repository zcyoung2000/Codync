use super::tests::{attach, fixture, wait_for};
use super::*;

fn result(session: &Session, name: &str, body: Value) -> Value {
    let admission = session.command(name.into(), body);
    assert_eq!(admission["ok"], true, "{admission}");
    let id = admission["requestId"].as_str().unwrap();
    wait_for(|| session.poll()["commands"][id]["pending"] == false);
    session.poll()["commands"][id].clone()
}

fn stage(session: &Session, size: u64) -> String {
    let answer = result(
        session,
        "beginUpload",
        json!({"generation":"0","botId":"owner",
        "name":"notes.txt","size":size,"type":"text/plain"}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    answer["uploadId"].as_str().unwrap().into()
}

fn thread_state(state: &Arc<Mutex<Snapshot>>, talk: Value, files: Value) {
    let mut snapshot = state.lock().unwrap();
    snapshot.selected_thread = Some(crate::ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    snapshot.bots[0].config["work"] =
        json!([{"id":"task","thread":"thread","talk":talk,"talkFiles":files}]);
}

#[test]
fn projection_preserves_official_entry_revision_and_explicit_thread_permissions() {
    let session = Session::new().unwrap();
    let (_dir, _commands, state) = attach(&session, "http://127.0.0.1:1".into());
    thread_state(&state, json!(false), json!(true));
    let mut snapshot = state.lock().unwrap().clone();
    snapshot.messages = vec![
        crate::message_from_entry(&json!({"id":"entry","botId":"owner","seq":4,"rev":19,
        "kind":"user","data":{"text":"hello","rev":999}}))
        .unwrap(),
    ];
    let value = projection::project(&session.0.shared, Some(&snapshot));
    assert_eq!(value["snapshot"]["messages"][0]["rev"], 19);
    assert_eq!(value["snapshot"]["messages"][0]["data"]["rev"], 999);
    assert_eq!(
        value["snapshot"]["bots"][0]["config"]["work"][0]["talk"],
        false
    );
    assert_eq!(
        value["snapshot"]["bots"][0]["config"]["work"][0]["talkFiles"],
        true
    );
    snapshot.bots[0].config["work"][0]["talk"] = json!("true");
    snapshot.bots[0].config["work"][0]
        .as_object_mut()
        .unwrap()
        .remove("talkFiles");
    let value = projection::project(&session.0.shared, Some(&snapshot));
    assert!(
        value["snapshot"]["bots"][0]["config"]["work"][0]
            .get("talk")
            .is_none()
    );
    assert!(
        value["snapshot"]["bots"][0]["config"]["work"][0]
            .get("talkFiles")
            .is_none()
    );
    assert_eq!(crate::message_from_entry(&json!({"id":"old","botId":"owner","seq":2,"kind":"user","data":{"text":"no rev","rev":999}})).unwrap().rev,None);
    session.close();
}

#[test]
fn roster_projection_exposes_only_a_typed_read_only_host_lead_flag() {
    let session = Session::new().unwrap();
    let (_dir, _commands, state) = attach(&session, "http://127.0.0.1:1".into());
    for (lead, expected) in [
        (Some(json!(true)), json!(true)),
        (Some(json!(false)), json!(false)),
        (Some(json!("true")), Value::Null),
        (None, Value::Null),
    ] {
        let mut snapshot = state.lock().unwrap().clone();
        if let Some(lead) = lead {
            snapshot.bots[0].config["lead"] = lead;
        } else {
            snapshot.bots[0].config.as_object_mut().unwrap().remove("lead");
        }
        let value = projection::project(&session.0.shared, Some(&snapshot));
        assert_eq!(value["snapshot"]["bots"][0]["lead"], expected);
        assert!(value["snapshot"]["bots"][0]["config"].get("lead").is_none());
    }
    session.close();
}

#[test]
fn native_thread_send_requires_true_talk_and_never_assumes_missing_permission() {
    let session = Session::new().unwrap();
    let (_dir, commands, state) = attach(&session, "http://127.0.0.1:1".into());
    for talk in [Value::Null, json!(false), json!("true")] {
        thread_state(&state, talk, json!(true));
        wait_for(|| session.poll()["snapshot"]["selectedThread"]["taskId"] == "task");
        assert_eq!(
            result(
                &session,
                "send",
                json!({"generation":"0","botId":"owner","text":"no"})
            )["ok"],
            false
        );
        assert!(commands.try_recv().is_err());
    }
    thread_state(&state, json!(true), json!(false));
    assert_eq!(
        result(
            &session,
            "beginUpload",
            json!({"generation":"0","botId":"owner","name":"a.txt","size":1,"type":""})
        )["ok"],
        false
    );
    assert_eq!(
        result(
            &session,
            "send",
            json!({"generation":"0","botId":"owner","text":"yes"})
        )["ok"],
        true
    );
    match commands.recv_timeout(Duration::from_secs(3)).unwrap() {
        crate::Command::SendPrepared {
            thread: Some(target),
            options,
            ..
        } => {
            assert_eq!(target.thread_id, "thread");
            assert_eq!(options["botId"], "owner");
        }
        _ => panic!("expected bound prepared send"),
    }
    session.close();
}

#[test]
fn quote_send_binds_loaded_entry_and_rejects_cross_chat_or_thread_quotes() {
    let session = Session::new().unwrap();
    let (_dir, commands, state) = attach(&session, "http://127.0.0.1:1".into());
    state.lock().unwrap().messages.push(crate::message_from_entry(&json!({"id":"entry","botId":"owner","kind":"agent","seq":1,"data":{"text":"alpha beta","final":true}})).unwrap());
    let quote = json!({"id":"entry","author":"owner","text":"beta","part":true});
    assert_eq!(
        result(
            &session,
            "send",
            json!({"generation":"0","botId":"owner","text":"answer","reply":quote})
        )["ok"],
        true
    );
    match commands.recv_timeout(Duration::from_secs(3)).unwrap() {
        crate::Command::SendPrepared { options, .. } => assert_eq!(
            options["replyTo"],
            json!({"id":"entry","text":"beta","part":true})
        ),
        _ => panic!("expected quoted prepared send"),
    }
    for quote in [
        json!({"id":"other"}),
        json!({"id":"entry","part":true,"text":"fabricated"}),
    ] {
        assert_eq!(
            result(
                &session,
                "send",
                json!({"generation":"0","botId":"owner","text":"no","reply":quote})
            )["ok"],
            false
        );
    }
    thread_state(&state, json!(true), json!(true));
    wait_for(|| session.poll()["snapshot"]["selectedThread"]["taskId"] == "task");
    assert_eq!(
        result(
            &session,
            "send",
            json!({"generation":"0","botId":"owner","text":"no","reply":{"id":"entry"}})
        )["ok"],
        false
    );
    assert!(commands.try_recv().is_err());
    session.close();
}

#[test]
fn uploaded_bytes_use_official_chunk_protocol_and_exact_proof_without_blocking_stop() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_dir, commands, _state) = attach(&session, address);
    let id = stage(&session, 3);
    let pending = session
        .upload_chunk(
            json!({"generation":"0","botId":"owner","uploadId":id,"offset":0}),
            b"abc".to_vec(),
        )
        .unwrap();
    let (path, body) = seen.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(path, "/api/upload");
    assert_eq!(
        body,
        json!({"botId":"owner","uploadId":id,"name":"notes.txt","offset":0,"data":"YWJj","done":true})
    );
    assert_eq!(
        result(&session, "stop", json!({"generation":"0","botId":"owner"}))["kind"],
        "enqueued"
    );
    assert!(
        matches!(commands.recv_timeout(Duration::from_secs(3)).unwrap(),crate::Command::TrackedApi { method, .. } if method == "stop")
    );
    reply
        .send(json!({"attachment":{"id":id,"name":"notes.txt","size":3}}))
        .unwrap();
    let answer = pending.wait().unwrap();
    assert_eq!(answer["ok"], true);
    assert_eq!(answer["done"], true);
    assert_eq!(
        answer["attachment"],
        json!({"id":id,"name":"notes.txt","size":3,"type":"text/plain"})
    );
    assert_eq!(
        result(
            &session,
            "send",
            json!({"generation":"0","botId":"owner","text":"","files":[id]})
        )["ok"],
        true
    );
    match commands.recv_timeout(Duration::from_secs(3)).unwrap() {
        crate::Command::SendPrepared { options, .. } => {
            assert_eq!(options["stagedUploads"], json!([id]))
        }
        _ => panic!("expected attachment-only send"),
    }
    assert_eq!(
        result(
            &session,
            "send",
            json!({"generation":"0","botId":"owner","text":"duplicate","files":[id]})
        )["ok"],
        false
    );
    server.join().unwrap();
    session.close();
}

#[test]
fn upload_budgets_offset_and_local_capacity_refuse_before_network() {
    let session = Session::new().unwrap();
    let (_dir, _commands, _state) = attach(&session, "http://127.0.0.1:1".into());
    for name in ["../token", "/tmp/key", ".hidden", "a\\b"] {
        assert_eq!(
            session.command(
                "beginUpload".into(),
                json!({"generation":"0","botId":"owner","name":name,"size":1,"type":""})
            )["ok"],
            false
        );
    }
    assert_eq!(
        session.command(
            "beginUpload".into(),
            json!({"generation":"0","botId":"owner","name":"a.txt","size":20*1024*1024+1,"type":""})
        )["ok"],
        false
    );
    let id = stage(&session, 1);
    for (offset, bytes) in [
        (1, vec![1]),
        (0, vec![1, 2]),
        (0, vec![0; uploads::CHUNK_LIMIT + 1]),
    ] {
        assert!(
            session
                .upload_chunk(
                    json!({"generation":"0","botId":"owner","uploadId":id,"offset":offset}),
                    bytes
                )
                .is_err()
        );
    }
    for _ in 1..8 {
        stage(&session, 1);
    }
    assert_eq!(
        result(
            &session,
            "beginUpload",
            json!({"generation":"0","botId":"owner","name":"a.txt","size":1,"type":""})
        )["ok"],
        false
    );
    assert_eq!(
        result(
            &session,
            "dropUpload",
            json!({"generation":"0","botId":"owner","uploadId":id})
        )["ok"],
        true
    );
    stage(&session, 1);
    assert_eq!(session.0.shared.read_count.load(Ordering::Acquire), 0);
    session.close();
    wait_for(|| session.0.shared.uploads.lock().unwrap().is_empty());
}

#[test]
fn upload_late_target_and_bad_attachment_proof_cannot_become_sendable() {
    for stale in [false, true] {
        let (address, seen, reply, server) = fixture();
        let session = Session::new().unwrap();
        let (_dir, _commands, state) = attach(&session, address);
        let id = stage(&session, 3);
        let pending = session
            .upload_chunk(
                json!({"generation":"0","botId":"owner","uploadId":id,"offset":0}),
                b"abc".to_vec(),
            )
            .unwrap();
        seen.recv_timeout(Duration::from_secs(3)).unwrap();
        if stale {
            state.lock().unwrap().history_request_generation += 1;
        }
        reply.send(json!({"attachment":{"id":if stale {id.as_str()} else {"wrong-id"},"name":"notes.txt","size":3}})).unwrap();
        if stale {
            assert!(pending.wait().is_err());
        } else {
            assert_eq!(pending.wait().unwrap()["ok"], false);
        }
        server.join().unwrap();
        wait_for(|| session.0.shared.read_count.load(Ordering::Acquire) == 0);
        assert!(!session.0.shared.uploads.lock().unwrap().contains_key(&id));
        session.close();
    }
}

#[test]
fn upload_empty_file_thread_routing_and_consumer_cancellation_release_worker() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_dir, _commands, state) = attach(&session, address);
    thread_state(&state, json!(true), json!(true));
    wait_for(|| session.poll()["snapshot"]["selectedThread"]["taskId"] == "task");
    let id = stage(&session, 0);
    let pending = session
        .upload_chunk(
            json!({"generation":"0","botId":"owner","uploadId":id,"offset":0}),
            Vec::new(),
        )
        .unwrap();
    let (_, body) = seen.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(body["taskId"], "task");
    assert_eq!(body["done"], true);
    assert_eq!(body["data"], "");
    let weak = Arc::downgrade(&session.0.shared);
    drop(pending);
    session.close();
    reply
        .send(json!({"attachment":{"id":id,"name":"notes.txt","size":0}}))
        .unwrap();
    server.join().unwrap();
    wait_for(|| session.0.shared.read_count.load(Ordering::Acquire) == 0);
    drop(session);
    wait_for(|| weak.upgrade().is_none());
}

#[test]
fn upload_queue_saturation_is_explicit_and_close_drains_without_sending_queued_chunks() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_dir, _commands, _state) = attach(&session, address);
    let active_id = stage(&session, 1);
    let active = session
        .upload_chunk(
            json!({"generation":"0","botId":"owner","uploadId":active_id,"offset":0}),
            vec![1],
        )
        .unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    let mut queued = Vec::new();
    for _ in 0..4 {
        let id = stage(&session, 1);
        queued.push(
            session
                .upload_chunk(
                    json!({"generation":"0","botId":"owner","uploadId":id,"offset":0}),
                    vec![1],
                )
                .unwrap(),
        );
    }
    let full_id = stage(&session, 1);
    let refusal = session.upload_chunk(
        json!({"generation":"0","botId":"owner","uploadId":full_id,"offset":0}),
        vec![1],
    );
    assert_eq!(
        refusal.err().as_deref(),
        Some("upload worker queue full or closed")
    );
    assert_eq!(session.0.shared.read_count.load(Ordering::Acquire), 5);
    session.close();
    drop(queued);
    reply
        .send(json!({"attachment":{"id":active_id,"name":"notes.txt","size":1}}))
        .unwrap();
    assert!(active.wait().is_err());
    server.join().unwrap();
    wait_for(|| session.0.shared.read_count.load(Ordering::Acquire) == 0);
    wait_for(|| session.0.shared.uploads.lock().unwrap().is_empty());
}

fn action(session: &Session, method: &str, body: Value) -> Value {
    result(
        session,
        "api",
        json!({"generation":"0","method":method,"body":body,"label":"controlled action"}),
    )
}

#[test]
fn permission_action_uses_real_option_id_and_keeps_accepted_distinct_from_completion() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_dir, _commands, state) = attach(&session, address);
    state.lock().unwrap().messages.push(crate::message_from_entry(&json!({"id":"card","botId":"owner","seq":5,"rev":13,
        "kind":"permission","data":{"status":"pending","options":[{"optionId":"allow","name":"Allow"}]}})).unwrap());
    let admission = session.command("api".into(),json!({"generation":"0","method":"respondPermission","body":
        {"botId":"owner","entryId":"card","seq":5,"expectedRev":13,"optionId":"allow"},"label":"controlled permission"}));
    let id = admission["requestId"].as_str().unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/respondPermission".into(),
            json!({"entryId":"card","optionId":"allow"})
        )
    );
    assert_eq!(session.poll()["commands"][id]["pending"], true);
    reply.send(json!({})).unwrap();
    wait_for(|| session.poll()["commands"][id]["pending"] == false);
    let receipt = session.poll()["commands"][id].clone();
    assert_eq!(receipt["outcome"], "succeeded");
    assert_eq!(receipt["evidence"]["kind"], "accepted");
    assert_eq!(receipt["target"]["expectedRev"], 13);
    assert_eq!(state.lock().unwrap().messages[0].data["status"], "pending");
    server.join().unwrap();
    session.close();
}

#[test]
fn stale_card_revision_or_foreign_options_are_not_sent() {
    let session = Session::new().unwrap();
    let (_dir, _commands, state) = attach(&session, "http://127.0.0.1:1".into());
    state.lock().unwrap().messages.push(
        crate::message_from_entry(&json!({"id":"card","botId":"owner","seq":5,"rev":13,
        "kind":"permission","data":{"status":"pending","options":[{"optionId":"allow"}]}}))
        .unwrap(),
    );
    for (rev, option) in [(12, "allow"), (13, "foreign")] {
        let receipt = action(
            &session,
            "respondPermission",
            json!({"botId":"owner","entryId":"card","seq":5,"expectedRev":rev,"optionId":option}),
        );
        assert_eq!(receipt["outcome"], "notSent");
    }
    state.lock().unwrap().messages[0].data["status"] = "answered".into();
    assert_eq!(
        action(
            &session,
            "respondPermission",
            json!({"botId":"owner","entryId":"card","seq":5,"expectedRev":13,"optionId":"allow"})
        )["outcome"],
        "notSent"
    );
    session.close();
}

#[test]
fn thread_unqueue_uses_owner_and_task_not_thread_id_and_decision_is_allowlisted() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_dir, _commands, state) = attach(&session, address);
    thread_state(&state, json!(true), json!(true));
    state.lock().unwrap().thread_messages.push(
        crate::message_from_entry(&json!({"id":"queued","botId":"thread","seq":4,"rev":18,
        "kind":"user","data":{"text":"pending","status":"queued"}}))
        .unwrap(),
    );
    wait_for(|| session.poll()["snapshot"]["selectedThread"]["taskId"] == "task");
    let session_for_action = session.clone();
    let worker = thread::spawn(move || {
        action(
            &session_for_action,
            "unqueue",
            json!({"botId":"owner","taskId":"task","entryId":"queued","seq":4,"expectedRev":18}),
        )
    });
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/unqueue".into(),
            json!({"botId":"owner","taskId":"task","entryId":"queued"})
        )
    );
    reply.send(json!({})).unwrap();
    assert_eq!(worker.join().unwrap()["evidence"]["kind"], "accepted");
    assert!(
        features::validate_action(
            "respondDecision",
            &json!({"botId":"owner","entryId":"card","seq":5,"option":"Choice"})
        )
        .is_ok()
    );
    assert!(features::validate_action("action", &json!({"entryId":"card"})).is_err());
    server.join().unwrap();
    session.close();
}

#[test]
fn library_rename_requires_exact_owner_and_returns_canonical_public_artifact() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_dir, _commands, _state) = attach(&session, address);
    let artifact = "e5074541-d118-47d2-86aa-6dd588507d9e";
    let session_for_action = session.clone();
    let worker = thread::spawn(move || {
        action(
            &session_for_action,
            "renameArtifact",
            json!({"botId":"owner","artifactId":artifact,"title":"Renamed"}),
        )
    });
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/renameArtifact".into(),
            json!({"botId":"owner","artifactId":artifact,"title":"Renamed"})
        )
    );
    reply.send(json!({"artifact":{"id":artifact,"botId":"owner","title":"Renamed","rev":19,"path":"never project"}})).unwrap();
    let receipt = worker.join().unwrap();
    assert_eq!(receipt["outcome"], "succeeded");
    assert_eq!(receipt["evidence"]["kind"], "canonical");
    assert!(receipt["value"]["artifact"].get("path").is_none());
    server.join().unwrap();
    session.close();
}

#[test]
fn chunked_upload_and_quoted_send_run_through_real_runtime_dispatch_with_nonce_receipt() {
    let (address, seen, reply, server) = super::tests::fixture_sequence(3);
    let session = Session::new().unwrap();
    let (_dir, commands, state) = attach(&session, address);
    state.lock().unwrap().messages.push(crate::message_from_entry(&json!({"id":"quoted","botId":"owner","kind":"agent","seq":1,"data":{"text":"alpha beta","final":true}})).unwrap());
    let (runtime, config) = session
        .0
        .shared
        .runtime
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .clone();
    let processing = runtime.clone();
    let worker = thread::spawn(move || {
        crate::command_loop_guarded(
            config,
            processing.0.state.clone(),
            processing.0.host_process.clone(),
            commands,
            processing.0.send_receipt_store.clone(),
            Some(processing.0.shutdown.clone()),
        )
    });
    let upload = stage(&session, 6);
    for (offset, bytes, done) in [(0, b"abc".to_vec(), false), (3, b"def".to_vec(), true)] {
        let pending = session
            .upload_chunk(
                json!({"generation":"0","botId":"owner","uploadId":upload,"offset":offset}),
                bytes,
            )
            .unwrap();
        let (path, body) = seen.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(path, "/api/upload");
        assert_eq!(body["offset"], offset);
        assert_eq!(body["done"], done);
        reply.send(json!({"attachment":done.then(|| json!({"id":upload,"name":"notes.txt","size":6}))})).unwrap();
        assert_eq!(pending.wait().unwrap()["done"], done);
    }
    let receipt = result(
        &session,
        "send",
        json!({"generation":"0","botId":"owner","text":"answer","files":[upload],
        "reply":{"id":"quoted","author":"owner","text":"beta","part":true}}),
    );
    let id = receipt["runtimeId"]
        .as_str()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let (path, body) = seen.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(path, "/api/send");
    assert_eq!(body["botId"], "owner");
    assert_eq!(body["replyTo"], "quoted");
    assert_eq!(body["replyPart"], "beta");
    assert_eq!(body["attachments"], json!([upload]));
    assert!(body.get("taskId").is_none());
    assert_eq!(
        runtime.snapshot().send_receipts[&id].outcome,
        crate::SendOutcome::Sending
    );
    reply.send(json!({"entry":{"id":"sent","botId":"owner","seq":2,"rev":20,"kind":"user",
        "data":{"text":"answer","clientNonce":body["clientNonce"],"attachments":[{"id":upload,"name":"notes.txt","size":6}]}}})).unwrap();
    wait_for(|| runtime.snapshot().send_receipts[&id].outcome == crate::SendOutcome::Sent);
    assert_eq!(
        runtime.snapshot().send_receipts[&id].entry_id.as_deref(),
        Some("sent")
    );
    assert_eq!(runtime.snapshot().messages.last().unwrap().rev, Some(20));
    runtime.0.commands.send(crate::Command::Shutdown).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    session.close();
}

#[test]
fn prepared_send_malformed_receipt_stays_unknown_and_blocks_further_send() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_dir, commands, _state) = attach(&session, address);
    let (runtime, config) = session
        .0
        .shared
        .runtime
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .clone();
    let processing = runtime.clone();
    let worker = thread::spawn(move || {
        crate::command_loop_guarded(
            config,
            processing.0.state.clone(),
            processing.0.host_process.clone(),
            commands,
            processing.0.send_receipt_store.clone(),
            Some(processing.0.shutdown.clone()),
        )
    });
    let receipt = result(
        &session,
        "send",
        json!({"generation":"0","botId":"owner","text":"one attempt"}),
    );
    let id = receipt["runtimeId"]
        .as_str()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    reply.send(json!({"entry":{"id":"foreign","botId":"other","seq":1,"kind":"user","data":{"text":"wrong","clientNonce":"wrong"}}})).unwrap();
    wait_for(|| runtime.snapshot().send_receipts[&id].outcome == crate::SendOutcome::Unknown);
    assert_eq!(
        result(
            &session,
            "send",
            json!({"generation":"0","botId":"owner","text":"do not resend"})
        )["ok"],
        false
    );
    assert!(runtime.snapshot().messages.is_empty());
    assert_eq!(
        result(&session, "ackSend", json!({"id":id.to_string()}))["ok"],
        false
    );
    runtime.0.commands.send(crate::Command::Shutdown).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    session.close();
}

#[test]
fn decision_and_steer_only_admit_current_card_or_queued_user_entry() {
    let (address, seen, reply, server) = super::tests::fixture_sequence(2);
    let session = Session::new().unwrap();
    let (_dir, _commands, state) = attach(&session, address);
    state.lock().unwrap().messages = vec![
        crate::message_from_entry(
            &json!({"id":"decision","botId":"owner","kind":"notice","seq":2,"rev":10,
            "data":{"decision":true,"status":"pending","question":"Choose","choices":["A","B"]}}),
        )
        .unwrap(),
        crate::message_from_entry(
            &json!({"id":"queued","botId":"owner","kind":"user","seq":3,"rev":11,
            "data":{"text":"waiting","status":"queued"}}),
        )
        .unwrap(),
    ];
    for (method, body, wire) in [
        (
            "respondDecision",
            json!({"botId":"owner","entryId":"decision","seq":2,"expectedRev":10,"option":"A"}),
            json!({"entryId":"decision","option":"A"}),
        ),
        (
            "steer",
            json!({"botId":"owner","entryId":"queued","seq":3,"expectedRev":11}),
            json!({"botId":"owner","entryId":"queued"}),
        ),
    ] {
        let active = session.clone();
        let worker = thread::spawn(move || action(&active, method, body));
        assert_eq!(
            seen.recv_timeout(Duration::from_secs(3)).unwrap(),
            (format!("/api/{method}"), wire)
        );
        reply.send(json!({})).unwrap();
        assert_eq!(worker.join().unwrap()["outcome"], "succeeded");
    }
    state.lock().unwrap().messages[1].data["status"] = "removed".into();
    assert_eq!(
        action(
            &session,
            "unqueue",
            json!({"botId":"owner","entryId":"queued","seq":3,"expectedRev":11})
        )["outcome"],
        "notSent"
    );
    server.join().unwrap();
    session.close();
}
