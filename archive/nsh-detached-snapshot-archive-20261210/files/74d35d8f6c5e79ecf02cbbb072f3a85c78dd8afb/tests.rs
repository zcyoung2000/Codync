use super::super::tests::{attach, fixture, fixture_sequence, wait_for};
use super::*;

fn action(session: &Session, method: &str, body: Value) -> String {
    let admitted = session.command(
        "api".into(),
        json!({"generation":"0","method":method,"body":body,"label":"fixture"}),
    );
    assert_eq!(admitted["ok"], true, "{admitted}");
    admitted["requestId"].as_str().unwrap().into()
}

fn completion(session: &Session, id: &str) -> Value {
    wait_for(|| session.poll()["commands"][id]["pending"] == false);
    session.poll()["commands"][id].clone()
}

#[test]
fn global_read_does_not_require_or_inject_selected_bot_and_redacts_credentials() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    state.lock().unwrap().selected_bot = None;
    wait_for(|| session.poll()["snapshot"]["selectedBot"].is_null());
    let pending = session
        .read("credentialLogins".into(), json!({"generation":"0"}))
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/credentialLogins".into(), json!({}))
    );
    reply.send(json!({"items":[{"id":"fixture","site":"example.invalid","username":"user","password":"must-not-cross","token":"must-not-cross"}]})).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(
        result["value"],
        json!({"items":[{"id":"fixture","site":"example.invalid","username":"user"}]})
    );
    assert!(result["botId"].is_null());
    assert_eq!(result["request"], json!({"generation":"0"}));
    server.join().unwrap();
    session.close();
}

#[test]
fn global_create_waits_for_actual_host_receipt_while_chat_commands_remain_responsive() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, commands, state) = attach(&session, address);
    state.lock().unwrap().selected_bot = None;
    wait_for(|| session.poll()["snapshot"]["selectedBot"].is_null());
    let id = action(
        &session,
        "createBot",
        json!({"name":"Fixture","backend":"custom","command":"fixture-only"}),
    );
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap().0,
        "/api/createBot"
    );
    assert_eq!(session.poll()["commands"][&id]["pending"], true);
    assert_eq!(session.command("refresh".into(), json!({}))["ok"], true);
    assert!(matches!(
        commands.recv_timeout(Duration::from_secs(3)).unwrap(),
        crate::Command::Refresh
    ));
    reply.send(json!({"bot":{"id":"created","name":"Fixture","backend":"custom","env":{"secret":"never-project"}}})).unwrap();
    let receipt = completion(&session, &id);
    assert_eq!(receipt["outcome"], "succeeded");
    assert_eq!(receipt["evidence"]["kind"], "canonical");
    assert_eq!(receipt["value"]["bot"]["id"], "created");
    assert!(receipt["value"]["bot"].get("env").is_none());
    server.join().unwrap();
    session.close();
}

#[test]
fn workflow_conflict_is_a_failed_final_receipt_and_keeps_the_conflict() {
    let (address, seen, reply, server) = fixture_sequence(2);
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let id = action(
        &session,
        "saveWorkflowGraph",
        json!({"id":"workflow","baseRevision":1,"graph":{"nodes":[],"edges":[]}}),
    );
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/hello".into(), json!({}))
    );
    reply.send(json!({"workflows":true})).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap().0,
        "/api/saveWorkflowGraph"
    );
    reply
        .send(json!({"ok":false,"conflict":true,"workflow":{"id":"workflow","revision":2}}))
        .unwrap();
    let receipt = completion(&session, &id);
    assert_eq!(receipt["outcome"], "failed");
    assert_eq!(receipt["value"]["conflict"], true);
    assert_eq!(
        session.command("ackCommand".into(), json!({"id":id}))["ok"],
        true
    );
    server.join().unwrap();
    session.close();
}

#[test]
fn mismatched_canonical_result_remains_unknown_and_cannot_be_retried_or_acked() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let id = action(
        &session,
        "updateBot",
        json!({"id":"owner","name":"Changed"}),
    );
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    reply
        .send(json!({"bot":{"id":"other","name":"Changed"}}))
        .unwrap();
    let receipt = completion(&session, &id);
    assert_eq!(receipt["outcome"], "unknown");
    assert_eq!(receipt["target"]["id"], "owner");
    assert_eq!(
        session.command("ackCommand".into(), json!({"id":id}))["ok"],
        false
    );
    assert_eq!(session.command("api".into(),json!({"generation":"0","method":"deleteBot","body":{"botId":"owner"},"label":"blocked"}))["ok"],false);
    server.join().unwrap();
    session.close();
}

#[test]
fn late_action_result_stays_with_original_identity_and_close_never_turns_it_into_not_sent() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    let id = action(
        &session,
        "updateBot",
        json!({"id":"owner","name":"Changed"}),
    );
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    state.lock().unwrap().selected_bot = Some("other".into());
    session.close();
    reply
        .send(json!({"bot":{"id":"owner","name":"Changed"}}))
        .unwrap();
    let receipt = completion(&session, &id);
    assert_eq!(receipt["outcome"], "succeeded");
    assert_eq!(receipt["botId"], "owner");
    assert_eq!(receipt["context"]["selectedBot"], "owner");
    server.join().unwrap();
}

#[test]
fn validators_reject_raw_routes_extra_fields_side_effect_reads_and_malformed_nested_config() {
    for (method, body) in [
        ("agentAuth", json!({"generation":"0","backend":"fixture"})),
        ("workflow", json!({"generation":"0","id":"w","reveal":true})),
        ("hello", json!({"generation":"0","botId":"owner"})),
        (
            "agentModels",
            json!({"generation":"0","backend":"fixture","refresh":true}),
        ),
    ] {
        assert!(validate_read(method, &body).is_err(), "{method}");
    }
    for (method, body) in [
        ("startWork", json!({"botId":"owner","taskId":"t"})),
        ("updateBot", json!({"id":"owner","env":{"KEY":"secret"}})),
        (
            "updateBot",
            json!({"id":"owner","modelOptions":{"effort":true}}),
        ),
        (
            "installConnector",
            json!({"registryName":"r","option":"o","inputs":{},"route":"anything"}),
        ),
        (
            "saveRoutine",
            json!({"botId":"owner","name":"n","instruction":"i","triggers":[{"type":"webhook","token":"secret"}]}),
        ),
    ] {
        assert!(validate_action(method, &body).is_err(), "{method}");
    }
    assert!(validate_action("updateBot",&json!({"id":"owner","sharedMemory":null,"harnessMemory":null,"notify":null,"sharedFolders":{"/project":["node_modules"]},"fallbacks":[{"backend":"codex","model":null,"loginProfile":null,"modelOptions":{}}]})).is_ok());
}

#[test]
fn public_config_preserves_memory_nulls_and_exact_public_fields_without_raw_secrets() {
    let config = public_config(
        &json!({"backend":"custom","cwd":"/fixture","kind":"agent","harnessMemory":null,"harnessMemoryShared":true,"sharedMemory":null,"memoryRev":3,"env":{"KEY":"secret"},"token":"secret","unknown":true}),
    );
    assert_eq!(config["harnessMemory"], Value::Null);
    assert_eq!(config["harnessMemoryShared"], true);
    assert_eq!(config["backend"], "custom");
    assert_eq!(config["cwd"], "/fixture");
    assert_eq!(config["kind"], "agent");
    assert!(
        config.get("env").is_none()
            && config.get("token").is_none()
            && config.get("unknown").is_none()
    );
}

#[test]
fn queued_action_is_not_sent_after_epoch_change_and_does_not_retarget() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let first = action(&session, "updateBot", json!({"id":"owner","name":"Changed"}));
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    let queued = action(&session, "setUsageOrder", json!({"ids":["fixture"]}));
    session.0.shared.generation.fetch_add(1, Ordering::AcqRel);
    reply.send(json!({"bot":{"id":"owner","name":"Changed"}})).unwrap();
    assert_eq!(completion(&session, &first)["outcome"], "succeeded");
    let receipt = completion(&session, &queued);
    assert_eq!(receipt["outcome"], "notSent");
    assert_eq!(receipt["generation"], "0");
    assert_eq!(receipt["method"], "setUsageOrder");
    server.join().unwrap();
    session.close();
}

#[test]
fn workflow_capability_refusal_never_dispatches_the_mutation() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let id = action(&session, "deleteWorkflow", json!({"id":"workflow"}));
    assert_eq!(seen.recv_timeout(Duration::from_secs(3)).unwrap().0, "/api/hello");
    reply.send(json!({"workflows":false})).unwrap();
    assert_eq!(completion(&session, &id)["outcome"], "notSent");
    server.join().unwrap();
    session.close();
}

#[test]
fn global_read_is_invalidated_by_epoch_change_even_without_a_bot() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    state.lock().unwrap().selected_bot = None;
    let pending = session.read("skills".into(), json!({"generation":"0"})).unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    session.0.shared.generation.fetch_add(1, Ordering::AcqRel);
    reply.send(json!({"items":[]})).unwrap();
    assert!(pending.wait().is_err());
    server.join().unwrap();
    session.close();
}

#[test]
fn queued_actions_close_as_not_sent_and_release_worker_ownership() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let first = action(&session, "updateBot", json!({"id":"owner","name":"Changed"}));
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    let queued = action(&session, "setUsageOrder", json!({"ids":["fixture"]}));
    let shared = Arc::downgrade(&session.0.shared);
    session.close();
    reply.send(json!({"bot":{"id":"owner","name":"Changed"}})).unwrap();
    assert_eq!(completion(&session, &first)["outcome"], "succeeded");
    assert_eq!(completion(&session, &queued)["outcome"], "notSent");
    server.join().unwrap();
    drop(session);
    wait_for(||shared.upgrade().is_none());
}

#[test]
fn malformed_public_reply_is_an_error_and_never_an_empty_success() {
    for (method, body) in [
        ("workflows",json!({})),("usage",json!({})),("routines",json!({"botId":"owner"})),
        ("workflow",json!({"id":"workflow"})),("workflowVersion",json!({"id":"workflow","versionId":"v"})),
        ("agentModels",json!({"backend":"fixture"})),
    ] {
        assert!(read_value(method,&body,&json!({})).is_err(),"{method}");
    }
    assert_eq!(read_value("olderThreads",&json!({}),&json!({"threads":[],"more":true})).unwrap()["more"],true);
    assert!(read_value("workflowRuns",&json!({"id":"workflow"}),&json!({"runs":[{"id":"run","startedAt":1}],"hasMore":false})).is_ok());
}

#[test]
fn queued_deadline_expires_before_any_credentials_or_network_are_used() {
    let session = Session::new().unwrap();
    let job = Job {
        id: 1, name: "api".into(), payload: json!({"method":"setUsageOrder","body":{"ids":[]}}),
        generation: 0, context: None, deadline: Instant::now() - Duration::from_secs(1),
    };
    assert_eq!(execute(&session.0.shared,&job)["outcome"],"notSent");
    session.close();
}
