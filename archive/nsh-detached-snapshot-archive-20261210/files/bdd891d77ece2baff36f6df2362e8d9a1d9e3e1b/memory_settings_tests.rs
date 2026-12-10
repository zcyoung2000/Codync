use super::*;
use codync_nshm::BotSummary;

fn host_snapshot(bot: &str, harness: Value, shared_harness: bool) -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some(bot.into()),
        bots: vec![BotSummary {
            id: bot.into(),
            name: "Fixture".into(),
            backend: "claude".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({"id":bot,"backend":"claude","cwd":"/fixture/project",
                "sharedMemory":true,"harnessMemory":harness,"harnessMemoryShared":shared_harness}),
        }],
        ..Snapshot::default()
    }
}

fn ready() -> (State, Snapshot) {
    let snapshot = host_snapshot("alpha", json!(false), false);
    let mut state = State::default();
    state.observe(&snapshot, true);
    (state, snapshot)
}

fn receipt(field: Field, outcome: ApiActionOutcome) -> ApiActionReceipt {
    ApiActionReceipt {
        id: 42,
        label: field.label().into(),
        target_bot_id: Some("alpha".into()),
        outcome,
        message: String::new(),
    }
}

#[test]
fn shared_and_harness_intents_use_only_official_update_bot_fields() {
    let (state, _) = ready();
    assert_eq!(
        state.intent(Field::Shared).unwrap().payload(),
        json!({"id":"alpha","sharedMemory":false})
    );
    assert_eq!(
        state.intent(Field::Harness).unwrap().payload(),
        json!({"id":"alpha","harnessMemory":true})
    );
}

#[test]
fn null_harness_has_no_switch_even_when_the_harness_is_shared() {
    for shared in [true, false] {
        let mut state = State::default();
        state.observe(&host_snapshot("alpha", Value::Null, shared), true);
        assert!(state.intent(Field::Harness).is_none());
        assert!(state.intent(Field::Shared).is_some());
        assert_eq!(state.context.as_ref().unwrap().harness_shared, shared);
    }
}

#[test]
fn fresh_bot_selection_is_checked_before_runtime_submission() {
    let (mut state, _) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    let next = host_snapshot("beta", json!(false), false);
    assert!(
        state
            .submit(intent, &next, true, |_, _| panic!("must not send"))
            .is_err()
    );
    assert!(state.attempts.is_empty());
}

#[test]
fn changed_harness_capability_or_value_refuses_a_stale_button() {
    for harness in [Value::Null, json!(true)] {
        let (mut state, _) = ready();
        let intent = state.intent(Field::Harness).unwrap();
        let next = host_snapshot("alpha", harness, false);
        assert!(
            state
                .submit(intent, &next, true, |_, _| panic!("must not send"))
                .is_err()
        );
    }
}

#[test]
fn offline_deleted_group_and_closed_panel_do_not_submit() {
    for condition in ["offline", "deleted", "group", "closed"] {
        let (mut state, mut snapshot) = ready();
        let intent = state.intent(Field::Shared).unwrap();
        match condition {
            "offline" => snapshot.online = false,
            "deleted" => snapshot.bots[0].config["deleted"] = json!(true),
            "group" => snapshot.bots[0].config["kind"] = json!("group"),
            _ => {}
        }
        assert!(
            state
                .submit(intent, &snapshot, condition != "closed", |_, _| panic!(
                    "must not send"
                ))
                .is_err()
        );
    }
}

#[test]
fn pending_request_prevents_duplicate_without_optimistic_value_changes() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    state
        .submit(intent.clone(), &snapshot, true, |body, label| {
            assert_eq!(body, json!({"id":"alpha","sharedMemory":false}));
            assert_eq!(label, SHARED_LABEL);
            Ok(42)
        })
        .unwrap();
    assert_eq!(state.context.as_ref().unwrap().shared, Some(true));
    assert!(state.intent(Field::Shared).is_none());
    assert!(
        state
            .submit(intent, &snapshot, true, |_, _| panic!(
                "duplicate must not send"
            ))
            .is_err()
    );
}

#[test]
fn admission_failure_leaves_no_pending_attempt_or_fake_success() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    assert!(
        state
            .submit(intent, &snapshot, true, |_, _| Err("busy fixture".into()))
            .is_err()
    );
    assert!(state.status(Field::Shared).is_none());
    assert!(state.intent(Field::Shared).is_some());
}

#[test]
fn unknown_result_remains_locked_across_bot_round_trips_and_panel_reopen() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    state
        .submit(intent, &snapshot, true, |_, _| Ok(42))
        .unwrap();
    assert!(state.receive(&receipt(Field::Shared, ApiActionOutcome::Unknown)));
    state.observe(&snapshot, false);
    state.observe(&host_snapshot("beta", json!(false), false), true);
    state.observe(&snapshot, true);
    assert_eq!(state.status(Field::Shared), Some((42, true)));
    assert!(state.intent(Field::Shared).is_none());
}

#[test]
fn stale_receipt_releases_terminal_attempt_but_does_not_replace_current_notice() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    state
        .submit(intent, &snapshot, true, |_, _| Ok(42))
        .unwrap();
    state.observe(&host_snapshot("beta", json!(false), false), true);
    state.notice = "beta notice".into();
    assert!(state.receive(&receipt(Field::Shared, ApiActionOutcome::Succeeded)));
    assert_eq!(state.notice, "beta notice");
    assert!(state.attempts.is_empty());
}

#[test]
fn wrong_bot_receipt_retains_the_unknown_lock() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    state
        .submit(intent, &snapshot, true, |_, _| Ok(42))
        .unwrap();
    let mut answer = receipt(Field::Shared, ApiActionOutcome::Succeeded);
    answer.target_bot_id = Some("beta".into());
    assert!(state.receive(&answer));
    assert_eq!(state.status(Field::Shared), Some((42, true)));
    assert!(state.notice.contains("身份不匹配"));
}

#[test]
fn wrong_label_receipt_retains_the_unknown_lock_before_global_acknowledgement() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    state.submit(intent, &snapshot, true, |_, _| Ok(42)).unwrap();
    let mut answer = receipt(Field::Shared, ApiActionOutcome::Succeeded);
    answer.label = HARNESS_LABEL.into();
    assert!(state.receive(&answer));
    assert_eq!(state.status(Field::Shared), Some((42, true)));
    assert!(state.intent(Field::Shared).is_none());
}

#[test]
fn known_failures_allow_only_a_new_manual_attempt_and_keep_host_value() {
    for outcome in [ApiActionOutcome::Rejected, ApiActionOutcome::NotSent] {
        let (mut state, snapshot) = ready();
        let intent = state.intent(Field::Shared).unwrap();
        state
            .submit(intent, &snapshot, true, |_, _| Ok(42))
            .unwrap();
        assert!(state.receive(&receipt(Field::Shared, outcome)));
        assert_eq!(state.context.as_ref().unwrap().shared, Some(true));
        assert!(state.intent(Field::Shared).is_some());
        assert!(state.attempts.is_empty());
    }
}

#[test]
fn explicit_unlock_is_bound_to_bot_session_field_and_request() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Shared).unwrap();
    state
        .submit(intent, &snapshot, true, |_, _| Ok(42))
        .unwrap();
    state.receive(&receipt(Field::Shared, ApiActionOutcome::Unknown));
    let confirmation = state.unlock_intent(Field::Shared).unwrap();
    assert!(!state.unlock(&confirmation, 999));
    state.observe(&snapshot, false);
    state.observe(&snapshot, true);
    assert!(!state.unlock(&confirmation, 42));
    let confirmation = state.unlock_intent(Field::Shared).unwrap();
    assert!(state.unlock(&confirmation, 42));
    assert!(state.attempts.is_empty());
    assert!(state.notice.contains("没有重发"));
}

#[test]
fn successful_receipt_does_not_project_the_requested_value_over_host_state() {
    let (mut state, snapshot) = ready();
    let intent = state.intent(Field::Harness).unwrap();
    state
        .submit(intent, &snapshot, true, |_, _| Ok(42))
        .unwrap();
    state.receive(&receipt(Field::Harness, ApiActionOutcome::Succeeded));
    assert_eq!(state.context.as_ref().unwrap().harness, Some(false));
    assert!(state.notice.contains("Host 当前同步值"));
}

#[test]
fn editor_encoding_omits_null_capability_and_changed_harness_context() {
    let extra =
        json!({"backend":"claude","cwd":"/fixture","sharedMemory":true,"harnessMemory":null});
    let mut payload = json!({"backend":"claude","cwd":"/fixture","harnessMemory":false});
    encode_fields(&extra, &mut payload);
    assert!(payload.get("harnessMemory").is_none());
    assert_eq!(payload["sharedMemory"], true);
    let extra = json!({"backend":"claude","cwd":"/fixture","harnessMemory":true});
    payload["backend"] = json!("qwen");
    encode_fields(&extra, &mut payload);
    assert!(payload.get("harnessMemory").is_none());
    payload["backend"] = json!("claude");
    encode_fields(&extra, &mut payload);
    assert_eq!(payload["harnessMemory"], true);
}
