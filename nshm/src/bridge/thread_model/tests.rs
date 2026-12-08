use super::super::tests::{attach, fixture_sequence, wait_for};
use super::*;

fn body() -> Value {
    json!({"botId":"owner","taskId":"task","model":{"id":"chosen","options":{"effort":"high"}}})
}

fn select(snapshot: &mut Snapshot) {
    snapshot.selected_thread = Some(crate::ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    snapshot.bots[0].config["work"] = json!([{
        "id":"task","thread":"thread","talk":true,"talkFiles":true,
        "model":{"id":"previous","options":{}},"runsOn":"fixture","agent":"fixture",
        "loginProfile":"profile","token":"never-project"
    }]);
}

fn wait_selected(session: &Session) {
    wait_for(|| {
        session.poll()["snapshot"]["selectedThread"]["threadId"] == "thread"
            && session.poll()["snapshot"]["bots"][0]["config"]["work"][0]["model"]["id"]
                == "previous"
    });
}

fn action(session: &Session) -> String {
    let admitted = session.command(
        "api".into(),
        json!({"generation":"0","method":"setThreadModel","body":body(),"label":"thread model"}),
    );
    assert_eq!(admitted["ok"], true, "{admitted}");
    admitted["requestId"].as_str().unwrap().into()
}

fn completion(session: &Session, id: &str) -> Value {
    wait_for(|| session.poll()["commands"][id]["pending"] == false);
    session.poll()["commands"][id].clone()
}

#[test]
fn model_schema_accepts_official_default_and_string_settings_without_raw_fields() {
    let valid = body();
    assert!(validate_action(&valid).is_ok());
    assert!(features::validate_action("setThreadModel", &valid).is_ok());
    let mut default = valid.clone();
    default["model"] = json!({"id":null,"options":{}});
    assert!(validate_action(&default).is_ok());
    let mut boundary = valid.clone();
    boundary["model"]["id"] = json!("é".repeat(100));
    boundary["model"]["options"] = json!({"setting":"x".repeat(200)});
    assert!(validate_action(&boundary).is_ok());
    for (key, value) in [
        ("backend", json!("fixture")),
        ("loginProfile", Value::Null),
        ("route", json!("updateBot")),
    ] {
        let mut invalid = valid.clone();
        invalid[key] = value;
        assert!(validate_action(&invalid).is_err(), "{key}");
    }
    for model in [
        json!({"id":null}),
        json!({"options":{}}),
        json!({"id":false,"options":{}}),
        json!({"id":"x".repeat(201),"options":{}}),
        json!({"id":"line\nbreak","options":{}}),
        json!({"id":null,"options":{"": "x"}}),
        json!({"id":null,"options":{"setting":false}}),
        json!({"id":null,"options":{"setting":{"nested":"no"}}}),
        json!({"id":null,"options":{"setting":"x".repeat(201)}}),
        json!({"id":null,"options":{},"path":"arbitrary"}),
    ] {
        let mut invalid = valid.clone();
        invalid["model"] = model;
        assert!(validate_action(&invalid).is_err(), "{invalid}");
    }
    let mut capacity = valid;
    capacity["model"]["options"] = Value::Object(
        (0..101)
            .map(|index| (format!("option-{index}"), json!("x")))
            .collect(),
    );
    assert!(validate_action(&capacity).is_err());
}

#[test]
fn model_guard_requires_selected_association_permission_and_explicit_switchable_model() {
    let mut valid = Snapshot {
        selected_bot: Some("owner".into()),
        bots: vec![crate::bot_from_value(&json!({"id":"owner","backend":"fixture"})).unwrap()],
        ..Snapshot::default()
    };
    select(&mut valid);
    assert!(check(&valid, &body()).is_ok());
    let mut other = body();
    other["botId"] = json!("other");
    assert_eq!(
        check(&valid, &other).unwrap_err(),
        "model change requires this exact selected thread"
    );
    let mut other = body();
    other["taskId"] = json!("other");
    assert_eq!(
        check(&valid, &other).unwrap_err(),
        "model change requires this exact selected thread"
    );
    let mut main_chat = valid.clone();
    main_chat.selected_thread = None;
    assert_eq!(
        check(&main_chat, &body()).unwrap_err(),
        "model change requires this exact selected thread"
    );
    let mut reassociated = valid.clone();
    reassociated.bots[0].config["work"][0]["thread"] = json!("replacement");
    assert_eq!(
        check(&reassociated, &body()).unwrap_err(),
        "model change task no longer belongs to this thread"
    );
    for talk in [Value::Null, json!(false), json!("true")] {
        let mut refused = valid.clone();
        refused.bots[0].config["work"][0]["talk"] = talk;
        assert_eq!(
            check(&refused, &body()).unwrap_err(),
            "Host has not granted editing this thread"
        );
    }
    for kind in ["routine", "request", "unrecognized"] {
        let mut foreign = valid.clone();
        foreign.bots[0].config["work"][0]["source"] = json!({"kind":kind});
        assert_eq!(
            check(&foreign, &body()).unwrap_err(),
            "Host has not granted editing this thread"
        );
    }
    let mut fallback = valid.clone();
    fallback.bots[0].config["work"][0]
        .as_object_mut()
        .unwrap()
        .remove("model");
    assert_eq!(
        check(&fallback, &body()).unwrap_err(),
        "Host has not exposed a switchable model for this thread"
    );
}

#[test]
fn model_projection_retains_only_valid_official_model_and_public_agent_identity() {
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, "http://127.0.0.1:1".into());
    let mut snapshot = state.lock().unwrap().clone();
    select(&mut snapshot);
    let projected = projection::project(&session.0.shared, Some(&snapshot));
    let row = &projected["snapshot"]["bots"][0]["config"]["work"][0];
    assert_eq!(row["model"], json!({"id":"previous","options":{}}));
    assert_eq!(row["runsOn"], "fixture");
    assert_eq!(row["agent"], "fixture");
    assert_eq!(row["loginProfile"], "profile");
    assert_eq!(row["talk"], true);
    assert!(row.get("token").is_none());
    snapshot.bots[0].config["work"][0]["model"] = json!({"id":null,"options":{},"token":"secret"});
    snapshot.bots[0].config["work"][0]["runsOn"] = json!(false);
    snapshot.bots[0].config["work"][0]
        .as_object_mut()
        .unwrap()
        .remove("loginProfile");
    let projected = projection::project(&session.0.shared, Some(&snapshot));
    let row = &projected["snapshot"]["bots"][0]["config"]["work"][0];
    assert!(row.get("model").is_none());
    assert!(row.get("runsOn").is_none());
    assert!(row.get("loginProfile").is_none());
    session.close();
}

#[test]
fn model_worker_uses_real_dispatch_and_keeps_late_accepted_receipt_on_original_thread() {
    let (address, seen, reply, server) = fixture_sequence(2);
    let session = Session::new().unwrap();
    let (_directory, commands, state) = attach(&session, address);
    select(&mut state.lock().unwrap());
    wait_selected(&session);
    let id = action(&session);
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/hello".into(), json!({}))
    );
    assert_eq!(session.poll()["commands"][&id]["pending"], true);
    reply.send(json!({"threadModel":true})).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/setThreadModel".into(), body())
    );
    assert_eq!(session.command("refresh".into(), json!({}))["ok"], true);
    assert!(matches!(
        commands.recv_timeout(Duration::from_secs(3)).unwrap(),
        crate::Command::Refresh
    ));
    state.lock().unwrap().selected_bot = Some("other".into());
    state.lock().unwrap().selected_thread = None;
    reply
        .send(json!({"agentChanged":false,"loginChanged":false}))
        .unwrap();
    let result = completion(&session, &id);
    assert_eq!(result["outcome"], "succeeded");
    assert_eq!(result["evidence"]["kind"], "accepted");
    assert_eq!(result["scope"], json!(["bot", "owner"]).to_string());
    assert_eq!(result["botId"], "owner");
    assert_eq!(result["generation"], "0");
    assert_eq!(result["target"]["taskId"], "task");
    assert_eq!(result["target"]["model"], body()["model"]);
    assert_eq!(result["context"]["selectedThread"]["threadId"], "thread");
    assert_eq!(
        result["value"],
        json!({"agentChanged":false,"loginChanged":false})
    );
    assert_eq!(
        state.lock().unwrap().bots[0].config["work"][0]["model"]["id"],
        "previous"
    );
    assert_eq!(
        session.command("ackCommand".into(), json!({"id":id}))["ok"],
        true
    );
    server.join().unwrap();
    session.close();
}

#[test]
fn model_worker_rechecks_thread_association_after_capability_barrier_before_mutation() {
    let (address, seen, reply, server) = fixture_sequence(1);
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    select(&mut state.lock().unwrap());
    wait_selected(&session);
    let id = action(&session);
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap().0,
        "/api/hello"
    );
    state.lock().unwrap().bots[0].config["work"][0]["thread"] = json!("replacement");
    reply.send(json!({"threadModel":true})).unwrap();
    let result = completion(&session, &id);
    assert_eq!(result["outcome"], "notSent");
    assert_eq!(
        result["message"],
        "model change task no longer belongs to this thread"
    );
    assert_eq!(result["target"]["taskId"], "task");
    server.join().unwrap();
    assert!(seen.try_recv().is_err());
    session.close();
}

#[test]
fn model_worker_refuses_missing_host_capability_without_sending_mutation() {
    let (address, seen, reply, server) = fixture_sequence(1);
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    select(&mut state.lock().unwrap());
    wait_selected(&session);
    let id = action(&session);
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap().0,
        "/api/hello"
    );
    reply.send(json!({"threadAgent":true})).unwrap();
    let result = completion(&session, &id);
    assert_eq!(result["outcome"], "notSent");
    assert_eq!(
        result["message"],
        "Host thread-model capability unavailable; no mutation sent"
    );
    server.join().unwrap();
    assert!(seen.try_recv().is_err());
    session.close();
}

#[test]
fn model_receipt_requires_both_boolean_flags_and_unknown_keeps_existing_scope_lock() {
    assert!(receipt(&json!({"agentChanged":false,"loginChanged":false})).is_ok());
    for invalid in [
        json!({}),
        json!({"agentChanged":false}),
        json!({"agentChanged":"false","loginChanged":false}),
        json!({"agentChanged":false,"loginChanged":true}),
        json!({"agentChanged":true,"loginChanged":false}),
        json!({"agentChanged":false,"loginChanged":false,"ok":false}),
    ] {
        assert!(receipt(&invalid).is_err(), "{invalid}");
    }
    let (address, seen, reply, server) = fixture_sequence(2);
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    select(&mut state.lock().unwrap());
    wait_selected(&session);
    let id = action(&session);
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    reply.send(json!({"threadModel":true})).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap().0,
        "/api/setThreadModel"
    );
    reply.send(json!({})).unwrap();
    let result = completion(&session, &id);
    assert_eq!(result["outcome"], "unknown");
    assert_eq!(result["target"]["model"], body()["model"]);
    assert_eq!(
        session.command("ackCommand".into(), json!({"id":id}))["ok"],
        false
    );
    let blocked = session.command(
        "api".into(),
        json!({"generation":"0","method":"setThreadModel","body":body(),"label":"blocked"}),
    );
    assert_eq!(blocked["ok"], false);
    assert_eq!(
        blocked["error"]["message"],
        "this scope has a pending or Unknown action; no automatic retry"
    );
    assert!(session.poll()["commands"][&id]["value"].is_null());
    server.join().unwrap();
    session.close();
}
