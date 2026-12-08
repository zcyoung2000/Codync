use super::super::tests::{attach, fixture, fixture_sequence, wait_for};
use super::*;

fn snapshot() -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some("selected-elsewhere".into()),
        selected_thread: Some(crate::ThreadSelection {
            bot_id: "selected-elsewhere".into(),
            task_id: "other-task".into(),
            thread_id: "other-thread".into(),
        }),
        history_request_generation: 7,
        bots: vec![
            crate::bot_from_value(&json!({
                "id":"owner","backend":"fixture","work":[
                    {"id":"queued","status":"waiting","wait":{"kind":"usage","agent":"Fixture"}},
                    {"id":"live","status":"needsYou","seat":true,"origin":"bot"},
                    {"id":"ended","status":"failed"}
                ]
            })).unwrap(),
            crate::bot_from_value(&json!({
                "id":"selected-elsewhere","backend":"fixture","work":[
                    {"id":"other-task","thread":"other-thread","status":"working"}
                ]
            })).unwrap(),
        ],
        ..Snapshot::default()
    }
}

fn action(session: &Session, method: &str, body: Value) -> Value {
    session.command(
        "api".into(),
        json!({"generation":"0","method":method,"body":body,"label":"work fixture"}),
    )
}

fn completion(session: &Session, admission: &Value) -> Value {
    assert_eq!(admission["ok"], true, "{admission}");
    let id = admission["requestId"].as_str().unwrap();
    wait_for(|| session.poll()["commands"][id]["pending"] == false);
    session.poll()["commands"][id].clone()
}

#[test]
fn work_actions_require_explicit_bounded_ids_and_never_admit_bulk_stop_or_raw_fields() {
    let body = json!({"botId":"owner","taskId":"task"});
    for method in ["stopWork", "workFirst", "workStartAnyway", "workCutIn", "retryWork"] {
        assert!(validate_action(method, &body).is_ok(), "{method}");
        assert!(bot_scoped(method, &body));
        assert_eq!(scope(method, &body), json!(["bot", "owner"]).to_string());
        assert!(validate_read(method, &json!({"generation":"0","botId":"owner","taskId":"task"})).is_err());
        for invalid in [
            json!({"botId":"owner"}),
            json!({"botId":"owner","taskId":null}),
            json!({"botId":"owner","taskId":""}),
            json!({"botId":"owner","taskId":"x".repeat(513)}),
            json!({"botId":"owner\n","taskId":"task"}),
            json!({"botId":"owner","taskId":"task","threadId":"arbitrary"}),
            json!({"botId":"owner","taskId":"task","route":"stop"}),
        ] {
            assert!(validate_action(method, &invalid).is_err(), "{method}: {invalid}");
        }
    }
    assert!(validate_action("workCutIn", &json!({"botId":"owner","taskId":"task","insteadOf":"giver"})).is_ok());
    for invalid in [Value::Null, json!(true), json!(""), json!("task")] {
        assert!(validate_action("workCutIn", &json!({"botId":"owner","taskId":"task","insteadOf":invalid})).is_err());
    }
    assert!(validate_action("workFirst", &json!({"botId":"owner","taskId":"task","insteadOf":"giver"})).is_err());
    assert!(validate_action("stop", &body).is_err());
    assert!(validate_action("startWork", &body).is_err());
    assert!(validate_action("updateBot", &json!({"id":"owner","workTruncated":false})).is_err());
}

#[test]
fn work_eligibility_matches_host_statuses_and_refuses_retrying_another_bots_request() {
    for status in ["waiting", "working", "needsYou", "done", "failed", "stopped", "unknown"] {
        let mut current = snapshot();
        current.bots[0].config["work"][0]["status"] = json!(status);
        let body = json!({"botId":"owner","taskId":"queued"});
        for (method, expected) in [
            ("stopWork", matches!(status, "waiting" | "working" | "needsYou")),
            ("workFirst", status == "waiting"),
            ("workStartAnyway", status == "waiting"),
            ("workCutIn", status == "waiting"),
            ("retryWork", matches!(status, "failed" | "stopped")),
        ] {
            assert_eq!(work_queue::check(&current, method, &body).is_ok(), expected, "{method}/{status}");
        }
    }
    for (source, allowed) in [
        (Value::Null, true),
        (json!({"kind":"routine","id":"routine"}), true),
        (json!({"kind":"request"}), false),
        (json!({"kind":"unknown"}), false),
    ] {
        let mut current = snapshot();
        current.bots[0].config["work"][2]["source"] = source;
        assert_eq!(work_queue::check(&current, "retryWork", &json!({"botId":"owner","taskId":"ended"})).is_ok(), allowed);
    }
}

#[test]
fn work_target_requires_unique_current_owner_and_task_not_selected_chat_or_archive_cache() {
    let valid = snapshot();
    let body = json!({"botId":"owner","taskId":"live"});
    assert!(work_queue::check(&valid, "stopWork", &body).is_ok());
    let mut no_selection = valid.clone();
    no_selection.selected_bot = None;
    no_selection.selected_thread = None;
    assert!(work_queue::check(&no_selection, "stopWork", &body).is_ok());
    for flag in ["offline", "deleted"] {
        let mut unavailable = valid.clone();
        unavailable.bots[0].config[flag] = true.into();
        assert!(work_queue::check(&unavailable, "stopWork", &body).is_err());
    }
    let mut offline = valid.clone();
    offline.online = false;
    assert!(work_queue::check(&offline, "stopWork", &body).is_err());
    let mut duplicate_owner = valid.clone();
    duplicate_owner.bots.push(valid.bots[0].clone());
    assert!(work_queue::check(&duplicate_owner, "stopWork", &body).is_err());
    let mut duplicate_task = valid.clone();
    let duplicate = duplicate_task.bots[0].config["work"][1].clone();
    duplicate_task.bots[0].config["work"].as_array_mut().unwrap().push(duplicate);
    assert!(work_queue::check(&duplicate_task, "stopWork", &body).is_err());
    let mut foreign = valid.clone();
    foreign.bots[0].config["work"][1]["botId"] = "other".into();
    assert!(work_queue::check(&foreign, "stopWork", &body).is_err());
    let mut archived = valid;
    archived.page_data.insert("threads".into(), json!({"threads":[{"botId":"owner","id":"archived","status":"failed"}]}).to_string());
    assert!(work_queue::check(&archived, "retryWork", &json!({"botId":"owner","taskId":"archived"})).is_err());
    assert!(work_queue::check(&archived, "stopWork", &json!({"botId":"elsewhere","taskId":"live"})).is_err());
}

#[test]
fn cut_in_giver_must_be_the_same_owners_live_bot_work_and_hold_a_seat() {
    let valid = snapshot();
    let body = json!({"botId":"owner","taskId":"queued","insteadOf":"live"});
    assert!(work_queue::check(&valid, "workCutIn", &body).is_ok());
    for (key, value) in [
        ("status", json!("stopped")),
        ("status", json!("waiting")),
        ("source", json!({"kind":"routine"})),
        ("source", json!({"kind":"request"})),
        ("origin", json!("user")),
        ("origin", Value::Null),
        ("seat", json!(false)),
        ("seat", Value::Null),
    ] {
        let mut changed = valid.clone();
        changed.bots[0].config["work"][1][key] = value;
        assert!(work_queue::check(&changed, "workCutIn", &body).is_err(), "{key}");
    }
    assert!(work_queue::check(&valid, "workCutIn", &json!({"botId":"owner","taskId":"queued","insteadOf":"missing"})).is_err());
}

#[test]
fn work_receipt_requires_official_empty_object_and_never_claims_canonical_task_state() {
    for method in ["stopWork", "workFirst", "workStartAnyway", "workCutIn", "retryWork"] {
        let body = json!({"botId":"owner","taskId":"task"});
        assert_eq!(schema::action_value(method, &body, &json!({})).unwrap(), (json!({}), "accepted"));
        for invalid in [Value::Null, json!([]), json!({"ok":true}), json!({"ok":false}), json!({"taskId":"other"})] {
            assert!(schema::action_value(method, &body, &invalid).is_err());
        }
    }
}

#[test]
fn partial_work_failures_cannot_be_classified_as_verified_refusals() {
    for method in ["stopWork", "workCutIn", "retryWork"] {
        for status in [400, 409] {
            assert!(work_queue::uncertain_http_error(method, status));
        }
        for status in [200, 401, 403, 404] {
            assert!(!work_queue::uncertain_http_error(method, status));
        }
    }
    assert!(!work_queue::uncertain_http_error("workFirst", 400));
    assert!(!work_queue::uncertain_http_error("workStartAnyway", 400));
}

#[test]
fn work_projection_preserves_menu_inputs_without_private_source_or_wait_fields() {
    let session = Session::new().unwrap();
    let mut current = snapshot();
    current.bots[0].config["work"][0]["wait"]["secret"] = "never-project".into();
    current.bots[0].config["work"][1]["startedAt"] = json!(1234);
    current.bots[0].config["work"][2]["source"] = json!({"kind":"routine","id":"routine","run":"private-run"});
    let value = projection::project(&session.0.shared, Some(&current));
    let config = &value["snapshot"]["bots"][0]["config"];
    assert_eq!(config["workTruncated"], false);
    assert_eq!(config["work"][0]["wait"], json!({"kind":"usage","agent":"Fixture"}));
    assert_eq!(config["work"][1]["seat"], true);
    assert_eq!(config["work"][1]["origin"], "bot");
    assert_eq!(config["work"][1]["startedAt"], 1234);
    assert_eq!(config["work"][2]["source"], json!({"kind":"routine","id":"routine"}));
    assert!(config["work"][0].get("seat").is_none());
    current.bots[0].config["work"] = json!(vec![json!({}); 201]);
    let limited = projection::project(&session.0.shared, Some(&current));
    assert_eq!(limited["snapshot"]["bots"][0]["config"]["workTruncated"], true);
    assert_eq!(limited["snapshot"]["bots"][0]["config"]["work"].as_array().unwrap().len(), 200);
    session.close();
}

#[test]
fn work_worker_calls_exact_row_routes_while_another_chat_is_selected() {
    let (address, seen, reply, server) = fixture_sequence(5);
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    *state.lock().unwrap() = snapshot();
    wait_for(|| session.poll()["snapshot"]["selectedBot"] == "selected-elsewhere");
    for (method, body) in [
        ("stopWork", json!({"botId":"owner","taskId":"live"})),
        ("workFirst", json!({"botId":"owner","taskId":"queued"})),
        ("workStartAnyway", json!({"botId":"owner","taskId":"queued"})),
        ("workCutIn", json!({"botId":"owner","taskId":"queued","insteadOf":"live"})),
        ("retryWork", json!({"botId":"owner","taskId":"ended"})),
    ] {
        let admission = action(&session, method, body.clone());
        assert_eq!(admission["ok"], true, "{admission}");
        assert_eq!(seen.recv_timeout(Duration::from_secs(3)).unwrap(), (format!("/api/{method}"), body.clone()));
        assert_eq!(session.poll()["commands"][admission["requestId"].as_str().unwrap()]["pending"], true);
        reply.send(json!({})).unwrap();
        let receipt = completion(&session, &admission);
        assert_eq!(receipt["outcome"], "succeeded");
        assert_eq!(receipt["evidence"]["kind"], "accepted");
        assert_eq!(receipt["value"], json!({}));
        assert_eq!(receipt["context"]["selectedBot"], "selected-elsewhere");
        assert_eq!(receipt["botId"], "owner");
        assert_eq!(receipt["target"], body);
        assert_eq!(session.command("ackCommand".into(), json!({"id":receipt["requestId"]}))["ok"], true);
    }
    assert_eq!(state.lock().unwrap().bots[0].config["work"][1]["status"], "needsYou");
    server.join().unwrap();
    session.close();
}

#[test]
fn work_guard_rechecks_generation_selection_and_target_before_dispatch() {
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, "http://127.0.0.1:1".into());
    let original = snapshot();
    *state.lock().unwrap() = original.clone();
    let job = Job {
        id: 1,
        name: "api".into(),
        payload: json!({"method":"stopWork","body":{"botId":"owner","taskId":"live"}}),
        generation: 0,
        context: Some(runtime_context(&original)),
        deadline: Instant::now() + Duration::from_secs(5),
        one_shot_reply: None,
    };
    let runtime = session.0.shared.runtime.lock().unwrap().as_ref().unwrap().0.clone();
    assert!(check(&session.0.shared, &job, &runtime).is_ok());
    state.lock().unwrap().bots[0].config["work"][1]["status"] = "done".into();
    assert!(check(&session.0.shared, &job, &runtime).is_err());
    assert_eq!(execute(&session.0.shared, &job)["outcome"], "notSent");
    *state.lock().unwrap() = original.clone();
    state.lock().unwrap().history_request_generation += 1;
    assert!(check(&session.0.shared, &job, &runtime).is_err());
    *state.lock().unwrap() = original;
    session.0.shared.generation.store(1, Ordering::Release);
    assert!(check(&session.0.shared, &job, &runtime).is_err());
    session.0.shared.generation.store(0, Ordering::Release);
    session.0.shared.selecting.store(true, Ordering::Release);
    assert!(check(&session.0.shared, &job, &runtime).is_err());
    session.close();
    assert!(check(&session.0.shared, &job, &runtime).is_err());
}

#[test]
fn late_work_acknowledgement_stays_bound_to_original_row_after_selection_and_close() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    *state.lock().unwrap() = snapshot();
    wait_for(|| session.poll()["snapshot"]["selectedBot"] == "selected-elsewhere");
    let admission = action(&session, "stopWork", json!({"botId":"owner","taskId":"live"}));
    assert_eq!(admission["ok"], true);
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    state.lock().unwrap().selected_bot = None;
    session.0.shared.generation.store(1, Ordering::Release);
    session.close();
    reply.send(json!({})).unwrap();
    let receipt = completion(&session, &admission);
    assert_eq!(receipt["outcome"], "succeeded");
    assert_eq!(receipt["generation"], "0");
    assert_eq!(receipt["target"], json!({"botId":"owner","taskId":"live"}));
    assert_eq!(receipt["context"]["selectedBot"], "selected-elsewhere");
    server.join().unwrap();
}

#[test]
fn malformed_work_acknowledgement_retains_unknown_and_blocks_ack_and_replay() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    *state.lock().unwrap() = snapshot();
    wait_for(|| session.poll()["snapshot"]["selectedBot"] == "selected-elsewhere");
    let admission = action(&session, "retryWork", json!({"botId":"owner","taskId":"ended"}));
    assert_eq!(admission["ok"], true);
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    reply.send(json!({"ok":true})).unwrap();
    let receipt = completion(&session, &admission);
    assert_eq!(receipt["outcome"], "unknown");
    assert_eq!(session.command("ackCommand".into(), json!({"id":receipt["requestId"]}))["ok"], false);
    assert_eq!(action(&session, "stopWork", json!({"botId":"owner","taskId":"live"}))["ok"], false);
    server.join().unwrap();
    session.close();
}
