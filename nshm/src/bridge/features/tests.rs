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
fn thread_history_uses_the_selected_thread_key_and_returns_a_bound_cursor() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    let target = crate::ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    };
    {
        let mut snapshot = state.lock().unwrap();
        snapshot.selected_thread = Some(target.clone());
        snapshot.bots[0].config["work"] = json!([{"id":"task","thread":"thread","title":"Fixture"}]);
    }
    let pending = session
        .read(
            "threadHistory".into(),
            json!({
                "generation":"0",
                "botId":"owner",
                "taskId":"task",
                "threadId":"thread",
                "cursor":{"botId":"owner","taskId":"task","threadId":"thread","historyGeneration":"7","beforeSeq":"100"},
                "limit":2
            }),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/history".into(),
            json!({"botId":"thread","beforeSeq":100,"limit":2})
        )
    );
    reply
        .send(json!({"entries":[
            {"id":"entry-1","botId":"thread","seq":10,"kind":"user","data":{"text":"older one"}},
            {"id":"entry-2","botId":"thread","seq":20,"kind":"user","data":{"text":"older two"}}
        ]}))
        .unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["scope"]["kind"], "thread");
    assert_eq!(result["scope"]["threadId"], "thread");
    assert_eq!(result["value"]["entries"][0]["id"], "entry-1");
    assert_eq!(result["value"]["nextCursor"]["botId"], "owner");
    assert_eq!(result["value"]["nextCursor"]["threadId"], "thread");
    assert_eq!(result["value"]["nextCursor"]["historyGeneration"], "7");
    assert_eq!(result["value"]["nextCursor"]["beforeSeq"], "10");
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
    assert!(validate_action(
        "updateBot",
        &json!({"id":"owner","compaction":"nearLimit"})
    )
    .is_ok());
    assert!(validate_action(
        "updateBot",
        &json!({"id":"owner","compaction":"near-limit"})
    )
    .is_err());
    assert!(validate_action("updateBot",&json!({"id":"owner","sharedMemory":null,"harnessMemory":null,"notify":null,"sharedFolders":{"/project":["node_modules"]},"fallbacks":[{"backend":"codex","model":null,"loginProfile":null,"modelOptions":{}}]})).is_ok());
}

#[test]
fn hello_read_preserves_the_host_computer_id_and_name() {
    let result = super::schema::read_value(
        "hello",
        &json!({}),
        &json!({
            "computerId":"computer-fixture",
            "version":"2.56.0",
            "name":"Fixture computer",
            "backends":[]
        }),
    )
    .unwrap();
    assert_eq!(result["computerId"], "computer-fixture");
    assert_eq!(result["name"], "Fixture computer");
}

#[test]
fn update_bot_sends_the_exact_near_limit_literal_and_checks_canonical_owner() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let id = action(
        &session,
        "updateBot",
        json!({"id":"owner","compaction":"nearLimit"}),
    );
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/updateBot".into(),
            json!({"id":"owner","compaction":"nearLimit"})
        )
    );
    reply
        .send(json!({"bot":{"id":"owner","name":"Fixture","backend":"fixture","compaction":"nearLimit"}}))
        .unwrap();
    let receipt = completion(&session, &id);
    assert_eq!(receipt["outcome"], "succeeded");
    assert_eq!(receipt["evidence"]["kind"], "canonical");
    assert_eq!(receipt["target"]["id"], "owner");
    assert_eq!(receipt["value"]["bot"]["compaction"], "nearLimit");
    server.join().unwrap();
    session.close();
}

#[test]
fn thread_history_requires_the_exact_thread_bound_decimal_cursor_and_page_budget() {
    let body = json!({
        "generation":"3",
        "botId":"owner",
        "taskId":"task",
        "threadId":"thread",
        "cursor":{"botId":"owner","taskId":"task","threadId":"thread","historyGeneration":"7","beforeSeq":"100"},
        "limit":100
    });
    assert!(validate_read("threadHistory", &body).is_ok());

    for invalid in [
        json!({"generation":"3","botId":"owner","taskId":"task","threadId":"thread","cursor":{"botId":"other","taskId":"task","threadId":"thread","historyGeneration":"7","beforeSeq":"100"},"limit":100}),
        json!({"generation":"3","botId":"owner","taskId":"task","threadId":"thread","cursor":{"botId":"owner","taskId":"task","threadId":"thread","historyGeneration":"7","beforeSeq":"0"},"limit":100}),
        json!({"generation":"3","botId":"owner","taskId":"task","threadId":"thread","cursor":{"botId":"owner","taskId":"task","threadId":"thread","historyGeneration":"7","beforeSeq":"100"},"limit":101}),
        json!({"generation":"3","botId":"owner","taskId":"task","threadId":"thread","cursor":{"botId":"owner","taskId":"task","threadId":"thread","historyGeneration":"7","beforeSeq":"100","other":"x"},"limit":100}),
    ] {
        assert!(validate_read("threadHistory", &invalid).is_err());
    }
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
    let group = public_config(&json!({"kind":"group","backend":"","cwd":"","plain":false}));
    assert_eq!(group["backend"], "");
    assert_eq!(group["cwd"], "");
    assert_eq!(group["plain"], false);
    assert!(validate_action("updateBot", &json!({"id":"owner","cwd":null})).is_err());
}

#[test]
fn queued_action_is_not_sent_after_epoch_change_and_does_not_retarget() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let first = action(
        &session,
        "updateBot",
        json!({"id":"owner","name":"Changed"}),
    );
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    let queued = action(&session, "setUsageOrder", json!({"ids":["fixture"]}));
    session.0.shared.generation.fetch_add(1, Ordering::AcqRel);
    reply
        .send(json!({"bot":{"id":"owner","name":"Changed"}}))
        .unwrap();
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
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap().0,
        "/api/hello"
    );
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
    let pending = session
        .read("skills".into(), json!({"generation":"0"}))
        .unwrap();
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
    let first = action(
        &session,
        "updateBot",
        json!({"id":"owner","name":"Changed"}),
    );
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    let queued = action(&session, "setUsageOrder", json!({"ids":["fixture"]}));
    let shared = Arc::downgrade(&session.0.shared);
    session.close();
    reply
        .send(json!({"bot":{"id":"owner","name":"Changed"}}))
        .unwrap();
    assert_eq!(completion(&session, &first)["outcome"], "succeeded");
    assert_eq!(completion(&session, &queued)["outcome"], "notSent");
    server.join().unwrap();
    drop(session);
    wait_for(|| shared.upgrade().is_none());
}

#[test]
fn malformed_public_reply_is_an_error_and_never_an_empty_success() {
    for (method, body) in [
        ("workflows", json!({})),
        ("usage", json!({})),
        ("routines", json!({"botId":"owner"})),
        ("workflow", json!({"id":"workflow"})),
        ("workflowVersion", json!({"id":"workflow","versionId":"v"})),
        ("agentModels", json!({"backend":"fixture"})),
    ] {
        assert!(read_value(method, &body, &json!({})).is_err(), "{method}");
    }
    assert_eq!(
        read_value(
            "olderThreads",
            &json!({}),
            &json!({"threads":[],"more":true})
        )
        .unwrap()["more"],
        true
    );
    assert!(
        read_value(
            "workflowRuns",
            &json!({"id":"workflow"}),
            &json!({"runs":[{"id":"run","startedAt":1}],"hasMore":false})
        )
        .is_ok()
    );
    for method in ["setUsageShown", "setUsageOrder", "importConnectors"] {
        assert!(schema::action_value(method, &json!({}), &json!({})).is_err());
    }
    let (value, evidence) = schema::action_value(
        "importConnectors",
        &json!({}),
        &json!({"items":[{"id":"fixture","name":"Fixture","env":{"KEY":"private"},"headers":{"Authorization":"private"}}]}),
    ).unwrap();
    assert_eq!(evidence, "canonical");
    assert!(value["items"][0].get("env").is_none());
    assert!(value["items"][0].get("headers").is_none());
}

#[test]
fn queued_deadline_expires_before_any_credentials_or_network_are_used() {
    let session = Session::new().unwrap();
    let job = Job {
        id: 1,
        name: "api".into(),
        payload: json!({"method":"setUsageOrder","body":{"ids":[]}}),
        generation: 0,
        context: None,
        deadline: Instant::now() - Duration::from_secs(1),
        one_shot_reply: None,
    };
    assert_eq!(execute(&session.0.shared, &job)["outcome"], "notSent");
    session.close();
}

#[test]
fn exact_network_and_connector_targets_reject_ambiguous_or_malformed_fields() {
    for method in ["networkInvite", "networkLeave"] {
        assert!(validate_action(method, &json!({"network":null})).is_err());
        assert!(validate_action(method, &json!({"network":""})).is_err());
        assert!(validate_action(method, &json!({"network":"network-a"})).is_ok());
    }
    assert!(validate_action("networkJoin", &json!({"invite":"ticket","network":null})).is_ok());
    assert!(
        validate_action(
            "installConnector",
            &json!({"name":"fixture","command":"fixture-only","url":false})
        )
        .is_err()
    );
    assert!(
        validate_action(
            "installConnector",
            &json!({"name":"fixture","command":null,"url":"https://example.invalid/mcp"})
        )
        .is_ok()
    );
}

#[test]
fn connector_edit_and_oauth_admission_match_official_variants() {
    assert!(validate_action(
        "updateConnector",
        &json!({"id":"local","command":"node","args":["server.js"],"env":{"TOKEN":null}})
    )
    .is_ok());
    assert!(validate_action(
        "updateConnector",
        &json!({"id":"remote","url":"https://example.invalid/mcp","headers":{"Authorization":null}})
    )
    .is_ok());
    assert!(validate_action(
        "updateConnector",
        &json!({"id":"remote","url":"https://example.invalid/mcp","command":"node"})
    )
    .is_err());
    assert!(validate_action(
        "updateConnector",
        &json!({"id":"remote","url":"https://user:pass@example.invalid/mcp"})
    )
    .is_err());
    assert!(validate_action(
        "updateConnector",
        &json!({"id":"remote","headers":{"Bad Header":"value"}})
    )
    .is_err());
    assert!(validate_action(
        "updateConnector",
        &json!({"id":"remote","headers":{"Accept":"a","ACCEPT":"b"}})
    )
    .is_err());
    assert!(validate_action(
        "connectorSignIn",
        &json!({"id":"remote","showsCode":true})
    )
    .is_err());
    assert!(schema::validate_ephemeral_action(
        "connectorSignIn",
        &json!({"id":"remote","showsCode":true})
    )
    .is_ok());
    assert!(schema::validate_ephemeral_action(
        "connectorSignInFinish",
        &json!({"state":"one-time","code":"callback-code"})
    )
    .is_err());
    assert!(schema::validate_ephemeral_action(
        "connectorSignInFinish",
        &json!({"state":"one-time"})
    )
    .is_err());
}

#[test]
fn connector_receipts_keep_only_public_configuration() {
    let (value, evidence) = schema::action_value(
        "updateConnector",
        &json!({"id":"remote"}),
        &json!({
            "connector":{"id":"remote","name":"Remote","description":"","registryName":null,
                "kind":"remote","command":null,"url":"https://example.invalid/mcp","keys":["Authorization"],
                "auth":"signedOut","canSignIn":true,"headers":{"Authorization":"private"}},
            "verify":null
        }),
    )
    .unwrap();
    assert_eq!(evidence, "canonical");
    assert_eq!(value["connector"]["id"], "remote");
    assert!(value["connector"].get("headers").is_none());
    let (_, evidence) = schema::action_value(
        "connectorSignIn",
        &json!({"id":"remote","showsCode":true}),
        &json!({"url":"https://login.example/authorize?state=one-time","callback":"host"}),
    )
    .unwrap();
    assert_eq!(evidence, "accepted");
    assert!(schema::action_value(
        "updateConnector", &json!({"id":"different"}), &json!({"connector":value["connector"],"verify":null})
    ).is_err());
}

#[test]
fn one_shot_connector_result_never_enters_the_retained_poll_receipt() {
    let result = json!({
        "outcome":"succeeded",
        "value":{"url":"https://login.example/authorize?state=one-time","code":"device-code"}
    });
    let retained = retained_one_shot_result(&result, true);
    assert_eq!(retained["outcome"], "succeeded");
    assert!(retained.get("value").is_none());
    let lost = retained_one_shot_result(&result, false);
    assert_eq!(lost["outcome"], "unknown");
    assert!(lost.get("value").is_none());
    assert_eq!(retained_one_shot_result(&json!({"outcome":"notSent"}), false)["outcome"], "notSent");
    assert_eq!(retained_one_shot_result(&json!({"outcome":"failed"}), false)["outcome"], "failed");
}

#[test]
fn oauth_response_is_delivered_once_and_poll_retains_only_redacted_receipt() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let pending = session
        .connector_oauth(
            "connectorSignIn".into(),
            json!({"generation":"0","id":"fixture-connector","showsCode":true}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/connectorSignIn".into(),
            json!({"id":"fixture-connector","showsCode":true})
        )
    );
    reply
        .send(json!({
            "url":"https://login.example/authorize?state=one-time-state",
            "callback":"host",
            "code":"device-code"
        }))
        .unwrap();
    wait_for(|| session.poll()["commands"]["1"]["awaitingConsumer"] == true);
    assert_eq!(session.command("ackCommand".into(), json!({"id":"1"}))["ok"], false);
    let result = pending.wait().unwrap();
    assert_eq!(result["outcome"], "succeeded");
    assert_eq!(result["evidence"]["kind"], "accepted");
    assert_eq!(result["value"]["callback"], "host");
    assert_eq!(result["value"]["code"], "device-code");
    let receipt = session.poll()["commands"][result["requestId"].as_str().unwrap()].clone();
    assert_eq!(receipt["outcome"], "succeeded");
    assert!(receipt.get("value").is_none());
    let retained = serde_json::to_string(&receipt).unwrap();
    assert!(!retained.contains("one-time-state") && !retained.contains("device-code"));
    assert_eq!(
        session.command(
            "ackCommand".into(),
            json!({"id":result["requestId"]})
        )["ok"],
        true
    );
    server.join().unwrap();
    session.close();
}

#[test]
fn routine_webhook_result_is_bound_to_selection_and_dropped_when_stale() {
    use crate::{Command, routine_webhooks};

    let (address, seen, reply, server) = fixture_sequence(2);
    let session = Session::new().unwrap();
    let (_directory, commands, state) = attach(&session, address);
    let routines = session.read("routines".into(), json!({"generation":"0","botId":"owner"})).unwrap();
    assert_eq!(seen.recv_timeout(Duration::from_secs(3)).unwrap(), ("/api/routines".into(),json!({"botId":"owner"})));
    reply.send(json!({"routines":[{"botId":"owner","id":"hook","triggers":[{"type":"webhook"}]}],"runs":[],"followUps":[]})).unwrap();
    assert_eq!(routines.wait().unwrap()["ok"], true);
    assert!(state.lock().unwrap().page_data.contains_key("routines"));
    let (config, runtime) = {
        let runtime = session.0.shared.runtime.lock().unwrap().as_ref().unwrap().clone();
        (runtime.1, runtime.0)
    };
    let worker = thread::spawn(move || {
        if let Command::RoutineWebhook {
            request,
            reply,
            slot,
        } = commands.recv().unwrap()
        {
            let _slot = slot;
            let result = routine_webhooks::execute(&config, request);
            let _ = reply.send(result);
        }
    });
    let pending = session
        .routine_webhook(json!({
            "generation":"0",
            "botId":"owner",
            "id":"hook",
            "rotate":false
        }))
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/routineWebhook".into(),
            json!({"botId":"owner","id":"hook","rotate":false})
        )
    );
    state.lock().unwrap().selected_bot = Some("other".into());
    reply
        .send(json!({
            "url":"https://hooks.example/hook",
            "localUrl":"http://127.0.0.1/hook",
            "key":"one-time-key",
            "needsAccount":false,
            "connected":true
        }))
        .unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["outcome"], "unknown");
    assert!(result.get("value").is_none());
    assert_eq!(result["selectionGeneration"], "7");
    drop(runtime);
    worker.join().unwrap();
    server.join().unwrap();
    session.close();
}

#[test]
fn abandoned_oauth_consumer_keeps_unknown_locked_and_unacknowledgeable() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let pending = session.connector_oauth("connectorSignIn".into(), json!({"generation":"0","id":"connector","showsCode":true})).unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    reply.send(json!({"url":"https://login.example/authorize","callback":"host"})).unwrap();
    wait_for(|| session.poll()["commands"]["1"]["awaitingConsumer"] == true);
    drop(pending);
    assert_eq!(completion(&session, "1")["outcome"], "unknown");
    assert_eq!(session.command("ackCommand".into(), json!({"id":"1"}))["ok"], false);
    assert_eq!(session.command("api".into(), json!({"generation":"0","method":"removeConnector","body":{"id":"connector"},"label":"fixture"}))["ok"], false);
    server.join().unwrap();
    session.close();
}

#[test]
fn oauth_epoch_change_discards_sensitive_result_without_retargeting_receipt() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let pending = session.connector_oauth(
        "connectorSignIn".into(),
        json!({"generation":"0","id":"connector","showsCode":true}),
    ).unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    session.0.shared.generation.fetch_add(1, Ordering::AcqRel);
    reply.send(json!({"url":"https://login.example/authorize","callback":"host"})).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["outcome"], "unknown");
    assert_eq!(result["generation"], "0");
    assert_eq!(result["target"]["id"], "connector");
    assert!(result.get("value").is_none());
    assert_eq!(session.command("ackCommand".into(), json!({"id":result["requestId"]}))["ok"], false);
    server.join().unwrap();
    session.close();
}

#[test]
fn stale_routine_read_cannot_populate_webhook_eligibility() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    let pending = session.read("routines".into(), json!({"generation":"0","botId":"owner"})).unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    state.lock().unwrap().history_request_generation += 1;
    reply.send(json!({"routines":[{"botId":"owner","id":"hook","triggers":[{"type":"webhook"}]}],"runs":[],"followUps":[]})).unwrap();
    assert!(pending.wait().is_err());
    assert!(!state.lock().unwrap().page_data.contains_key("routines"));
    server.join().unwrap();
    session.close();
}

#[test]
fn action_receipt_capacity_is_bounded_and_ack_releases_only_a_terminal_slot() {
    let session = Session::new().unwrap();
    let mut identities = Vec::new();
    for _ in 0..COMMAND_CAPACITY {
        identities.push(action(&session, "setUsageOrder", json!({"ids":[]})));
        let receipt = completion(&session, identities.last().unwrap());
        assert_eq!(receipt["outcome"], "notSent");
    }
    assert_eq!(
        session.poll()["commands"].as_object().unwrap().len(),
        COMMAND_CAPACITY
    );
    assert_eq!(
        session.command(
            "api".into(),
            json!({"generation":"0","method":"setUsageOrder","body":{"ids":[]},"label":"full"})
        )["ok"],
        false
    );
    assert_eq!(
        session.command("ackCommand".into(), json!({"id":identities[0]}))["ok"],
        true
    );
    let released = action(&session, "setUsageOrder", json!({"ids":[]}));
    assert_eq!(completion(&session, &released)["outcome"], "notSent");
    session.close();
}

#[test]
fn http_refusal_is_failed_even_when_its_body_is_not_json() {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = Vec::new();
        let mut byte = [0_u8; 1];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.extend_from_slice(&byte);
            assert!(request.len() < 16 * 1024);
        }
        let header = String::from_utf8(request).unwrap();
        assert!(header.starts_with("POST /api/setUsageOrder "));
        let length: usize = header
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .map(str::trim)
                    .map(str::to_owned)
            })
            .unwrap()
            .parse()
            .unwrap();
        let mut body = vec![0; length];
        stream.read_exact(&mut body).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"ids":[]})
        );
        stream
            .write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 7\r\nConnection: close\r\n\r\nrefused",
            )
            .unwrap();
    });
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let id = action(&session, "setUsageOrder", json!({"ids":[]}));
    let receipt = completion(&session, &id);
    assert_eq!(receipt["outcome"], "failed");
    assert!(receipt["message"].as_str().unwrap().contains("403"));
    server.join().unwrap();
    session.close();
}
