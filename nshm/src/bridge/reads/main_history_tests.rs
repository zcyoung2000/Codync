use super::*;
use super::super::tests::{attach, fixture, wait_for};

fn body() -> Value {
    json!({"generation":"0","botId":"owner",
        "cursor":{"botId":"owner","historyGeneration":"7","beforeSeq":"41"},"limit":100})
}

fn entry(id: &str, seq: i64) -> Value {
    json!({"id":id,"botId":"owner","seq":seq,"rev":1,"kind":"user","data":{"text":id}})
}

fn ready(snapshot: &mut Snapshot) {
    snapshot.selected_bot = Some("owner".into());
    snapshot.selected_thread = None;
    snapshot.history_request_generation = 7;
    snapshot.main_history = crate::main_history::MainHistory::initial("owner".into(), 7);
    snapshot.main_history.finish_initial(&json!({"entries":[entry("loaded",1)]}));
}

#[test]
fn main_history_schema_rejects_foreign_cursor_raw_fields_and_out_of_budget_values() {
    assert!(validate("mainHistory", &body()).is_ok());
    for (field, value) in [
        ("botId", json!("other")),
        ("historyGeneration", json!("-1")),
        ("historyGeneration", json!("18446744073709551616")),
        ("beforeSeq", json!("0")),
        ("beforeSeq", json!("9223372036854775808")),
        ("beforeSeq", json!(41)),
        ("threadId", json!("thread")),
    ] {
        let mut invalid = body();
        invalid["cursor"][field] = value;
        assert!(validate("mainHistory", &invalid).is_err(), "{field}");
    }
    for limit in [json!(0), json!(101), json!(1.5), json!("100")] {
        let mut invalid = body();
        invalid["limit"] = limit;
        assert!(validate("mainHistory", &invalid).is_err());
    }
    let mut invalid = body();
    invalid["route"] = "/api/history".into();
    assert!(validate("mainHistory", &invalid).is_err());
    assert!(!super::super::features::bot_scoped("hello", &json!({})));
    assert!(super::super::features::bot_scoped("mainHistory", &body()));
}

#[test]
fn main_history_context_requires_the_current_ready_main_bot_and_generation() {
    let mut snapshot = Snapshot::default();
    ready(&mut snapshot);
    assert!(main_history_context(&snapshot, &body()).is_ok());
    snapshot.main_history.initial_loading = true;
    assert!(main_history_context(&snapshot, &body()).is_err());
    snapshot.main_history.initial_loading = false;
    snapshot.history_request_generation += 1;
    assert!(main_history_context(&snapshot, &body()).is_err());
    ready(&mut snapshot);
    snapshot.selected_thread = Some(crate::ThreadSelection {
        bot_id: "owner".into(), task_id: "task".into(), thread_id: "thread".into(),
    });
    assert!(main_history_context(&snapshot, &body()).is_err());
}

#[test]
fn main_history_page_preserves_all_100_rows_and_advances_from_the_raw_first_sequence() {
    let snapshot = Snapshot::default();
    let mut request = body();
    request["cursor"]["beforeSeq"] = "101".into();
    let entries: Vec<_> = (1..=100).map(|seq| entry(&format!("older-{seq}"), seq)).collect();
    let result = main_history_page(&snapshot, &request, 101, 100, &json!({"entries":entries})).unwrap();
    assert_eq!(result["entries"].as_array().unwrap().len(), 100);
    assert_eq!(result["entries"][0]["seq"], 1);
    assert_eq!(result["entries"][99]["seq"], 100);
    assert_eq!(result["nextCursor"], json!({"botId":"owner","historyGeneration":"7","beforeSeq":"1"}));
    assert_eq!(result["exhausted"], false);
    let result = main_history_page(&snapshot, &body(), 41, 1, &json!({"entries":[
        {"id":"tool-only","seq":40,"botId":"owner","kind":"tool","data":{}}
    ]})).unwrap();
    assert!(result["entries"].as_array().unwrap().is_empty());
    assert_eq!(result["nextCursor"]["beforeSeq"], "40");
}

#[test]
fn main_history_page_rejects_malformed_identity_order_and_size_without_false_empty_success() {
    let snapshot = Snapshot::default();
    let mut foreign = entry("foreign", 39);
    foreign["botId"] = "thread".into();
    for entries in [
        json!([foreign]),
        json!([entry("duplicate",39),entry("duplicate",40)]),
        json!([entry("newer",40),entry("older",39)]),
        json!([entry("at-boundary",41)]),
        json!([entry("one",38),entry("two",39),entry("three",40)]),
    ] {
        assert!(main_history_page(&snapshot, &body(), 41, 2, &json!({"entries":entries})).is_err());
    }
    assert!(main_history_page(&snapshot, &body(), 41, 2, &json!({"error":"unavailable"})).is_err());
    let empty = main_history_page(&snapshot, &body(), 41, 2, &json!({"entries":[]})).unwrap();
    assert_eq!(empty["exhausted"], true);
    assert_eq!(empty["nextCursor"], Value::Null);
}

#[test]
fn main_history_read_exposes_rows_before_the_200_row_projection_without_mutating_runtime() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    {
        let mut snapshot = state.lock().unwrap();
        ready(&mut snapshot);
        snapshot.messages = (1..=240)
            .map(|seq| crate::message_from_entry(&entry(&format!("entry-{seq}"), seq)).unwrap())
            .collect();
    }
    wait_for(|| session.poll()["snapshot"]["messages"][0]["seq"] == 41);
    let before = state.lock().unwrap().clone();
    let pending = session.read("mainHistory".into(), body()).unwrap();
    assert_eq!(seen.recv_timeout(Duration::from_secs(3)).unwrap(), (
        "/api/history".into(), json!({"botId":"owner","beforeSeq":41,"limit":100})
    ));
    reply.send(json!({"entries":[entry("entry-39",39),entry("entry-40",40)]})).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["sessionId"], session.poll()["sessionId"]);
    assert_eq!(result["generation"], "0");
    assert_eq!(result["request"], body());
    assert_eq!(result["scope"]["kind"], "mainHistory");
    assert_eq!(result["context"]["historyGeneration"], "7");
    assert_eq!(result["value"]["target"], json!({"botId":"owner","historyGeneration":"7","windowId":"7"}));
    assert_eq!(result["value"]["updatesThrough"], "0");
    assert_eq!(result["value"]["entries"][0]["id"], "entry-39");
    assert_eq!(result["value"]["entries"][1]["id"], "entry-40");
    assert_eq!(result["value"]["exhausted"], true);
    assert_eq!(state.lock().unwrap().messages, before.messages);
    assert_eq!(state.lock().unwrap().main_history, before.main_history);
    server.join().unwrap();
    session.close();
}

#[test]
fn main_history_failed_page_keeps_current_messages_and_raw_history_cursor() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    {
        let mut snapshot = state.lock().unwrap();
        ready(&mut snapshot);
        snapshot.messages.push(crate::message_from_entry(&entry("current", 42)).unwrap());
    }
    let before = state.lock().unwrap().clone();
    let pending = session.read("mainHistory".into(), body()).unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    reply.send(json!({"error":"controlled invalid page"})).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], false);
    assert!(result.get("value").is_none());
    assert_eq!(result["request"], body());
    assert_eq!(state.lock().unwrap().messages, before.messages);
    assert_eq!(state.lock().unwrap().main_history, before.main_history);
    server.join().unwrap();
    session.close();
}

#[test]
fn main_history_page_preserves_live_sse_versions_and_tombstones_during_the_read() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    ready(&mut state.lock().unwrap());
    let pending = session.read("mainHistory".into(), body()).unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    let mut earlier_live = entry("page-newer", 38);
    earlier_live["rev"] = 2.into();
    crate::apply_event(&state, &json!({"type":"entry","entry":earlier_live}));
    let mut updated = entry("updated", 39);
    updated["rev"] = 2.into();
    updated["data"]["text"] = "new live version".into();
    crate::apply_event(&state, &json!({"type":"entry","entry":updated}));
    let mut removed = entry("removed", 40);
    removed["rev"] = 2.into();
    removed["data"]["removed"] = true.into();
    crate::apply_event(&state, &json!({"type":"entry","entry":removed}));
    let journal = session.poll()["snapshot"]["history"]["updates"].clone();
    assert_eq!(journal["through"], "3");
    assert_eq!(journal["records"][0]["kind"], "upsert");
    assert_eq!(journal["records"][1]["entry"]["text"], "new live version");
    assert_eq!(journal["records"][2]["kind"], "remove");
    let mut newer_page = entry("page-newer", 38);
    newer_page["rev"] = 3.into();
    newer_page["data"]["text"] = "newer page version".into();
    reply.send(json!({"entries":[newer_page,entry("updated",39),entry("removed",40)]})).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["value"]["entries"].as_array().unwrap().len(), 2);
    assert_eq!(result["value"]["entries"][0]["text"], "newer page version");
    assert_eq!(result["value"]["entries"][0]["rev"], 3);
    assert_eq!(result["value"]["entries"][1]["text"], "new live version");
    assert_eq!(result["value"]["entries"][1]["rev"], 2);
    assert_eq!(result["value"]["removedIds"], json!(["removed"]));
    assert!(state.lock().unwrap().main_history.removed("removed"));
    server.join().unwrap();
    session.close();
}

#[test]
fn main_history_window_cursor_matches_the_delivered_latest_200_rows() {
    let session = Session::new().unwrap();
    let mut snapshot = Snapshot::default();
    ready(&mut snapshot);
    snapshot.messages = (1..=240)
        .map(|seq| crate::message_from_entry(&entry(&format!("entry-{seq}"), seq)).unwrap())
        .collect();
    let projected = super::super::projection::project(&session.0.shared, Some(&snapshot));
    assert_eq!(projected["snapshot"]["truncated"]["messages"], true);
    assert_eq!(projected["snapshot"]["history"]["beforeSeq"], "1");
    assert_eq!(projected["snapshot"]["history"]["window"], json!({
        "botId":"owner","historyGeneration":"7","windowId":"7","beforeSeq":"41"
    }));

    let mut oversized = entry("entry-41", 41);
    oversized["data"]["text"] = "x".repeat(17 * 1024).into();
    snapshot.messages[40] = crate::message_from_entry(&oversized).unwrap();
    let projected = super::super::projection::project(&session.0.shared, Some(&snapshot));
    assert_eq!(projected["snapshot"]["history"]["window"]["beforeSeq"], Value::Null);

    snapshot.messages[40] = crate::message_from_entry(&entry("entry-41", 41)).unwrap();
    let mut newer_oversized = entry("entry-240", 240);
    newer_oversized["data"]["text"] = "x".repeat(17 * 1024).into();
    snapshot.messages[239] = crate::message_from_entry(&newer_oversized).unwrap();
    let projected = super::super::projection::project(&session.0.shared, Some(&snapshot));
    assert_eq!(projected["snapshot"]["history"]["window"]["beforeSeq"], "41");

    snapshot.selected_thread = Some(crate::ThreadSelection {
        bot_id: "owner".into(), task_id: "task".into(), thread_id: "thread".into(),
    });
    let projected = super::super::projection::project(&session.0.shared, Some(&snapshot));
    assert_eq!(projected["snapshot"]["history"]["window"], Value::Null);
    session.close();
}

#[test]
fn main_history_late_pages_are_discarded_after_bot_thread_runtime_or_session_epoch_changes() {
    for change in ["bot", "thread", "history", "session", "closed"] {
        let (address, seen, reply, server) = fixture();
        let session = Session::new().unwrap();
        let (_directory, _commands, state) = attach(&session, address);
        ready(&mut state.lock().unwrap());
        let pending = session.read("mainHistory".into(), body()).unwrap();
        seen.recv_timeout(Duration::from_secs(3)).unwrap();
        match change {
            "bot" => state.lock().unwrap().selected_bot = Some("other".into()),
            "thread" => state.lock().unwrap().selected_thread = Some(crate::ThreadSelection {
                bot_id: "owner".into(), task_id: "task".into(), thread_id: "thread".into(),
            }),
            "history" => state.lock().unwrap().history_request_generation += 1,
            "session" => { session.0.shared.generation.fetch_add(1, Ordering::AcqRel); }
            "closed" => session.close(),
            _ => unreachable!(),
        }
        reply.send(json!({"entries":[entry("late",40)]})).unwrap();
        match pending.wait() {
            Ok(result) => assert_eq!(result["ok"], false, "{change}"),
            Err(_) => {}
        }
        assert!(state.lock().unwrap().messages.iter().all(|row| row.id != "late"));
        server.join().unwrap();
        session.close();
    }
}
