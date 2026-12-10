use super::*;
use codync_nshm::BotSummary;

fn target(task: &str) -> ThreadSelection {
    ThreadSelection {
        bot_id: "owner".into(),
        task_id: task.into(),
        thread_id: format!("thread-{task}"),
    }
}

fn snapshot() -> Snapshot {
    let target = target("task");
    let mut snapshot = Snapshot {
        online: true,
        selected_bot: Some("different-bot".into()),
        selected_thread: Some(target),
        ..Snapshot::default()
    };
    snapshot.bots.push(BotSummary { id:"owner".into(), name:"Owner".into(), backend:String::new(), status:String::new(), activity:String::new(), unread:0, config:json!({"work":[{"id":"task","thread":"thread-task","title":"Old","status":"done"},{"id":"other","thread":"thread-other","title":"Other","status":"done"}]}) });
    snapshot
        .page_data
        .insert("hello".into(), json!({"renameThreads":true}).to_string());
    snapshot
}

fn receipt(id: u64, outcome: ApiActionOutcome, label: &str) -> ApiActionReceipt {
    ApiActionReceipt {
        id,
        outcome,
        label: label.into(),
        target_bot_id: Some("owner".into()),
        message: "result".into(),
    }
}

#[test]
fn rename_callback_dispatches_owner_task_and_normalized_title_without_selecting_bot() {
    let snapshot = snapshot();
    let before = snapshot.clone();
    let target = target("task");
    let mut actions = Actions::default();
    actions.begin(&snapshot, &target).unwrap();
    actions.edit(&target, "  New\n Name  ".into());
    actions
        .submit(
            &snapshot,
            &target,
            Operation::Rename(actions.editor(&target).title),
            |method, body, label| {
                assert_eq!(method, "renameWork");
                assert_eq!(label, "重命名线程");
                assert_eq!(
                    body,
                    json!({"botId":"owner","taskId":"task","title":"New Name"})
                );
                Ok(11)
            },
        )
        .unwrap();
    assert_eq!(snapshot, before);
    assert!(actions.editor(&target).blocked());
}

#[test]
fn rename_rejected_or_not_sent_keeps_input_and_permits_retry() {
    for outcome in [ApiActionOutcome::NotSent, ApiActionOutcome::Rejected] {
        let snapshot = snapshot();
        let target = target("task");
        let mut actions = Actions::default();
        actions.begin(&snapshot, &target).unwrap();
        actions.edit(&target, "Draft".into());
        actions
            .submit(
                &snapshot,
                &target,
                Operation::Rename("Draft".into()),
                |_, _, _| Ok(12),
            )
            .unwrap();
        assert!(actions.resolve(&receipt(12, outcome, "重命名线程")));
        assert_eq!(actions.editor(&target).title, "Draft");
        assert!(actions.editor(&target).open);
        actions
            .submit(
                &snapshot,
                &target,
                Operation::Rename("Draft".into()),
                |_, _, _| Ok(13),
            )
            .unwrap();
    }
}

#[test]
fn late_receipt_preserves_new_revision_and_ignores_wrong_id_owner_or_label() {
    let snapshot = snapshot();
    let target = target("task");
    let mut actions = Actions::default();
    actions.begin(&snapshot, &target).unwrap();
    actions
        .submit(
            &snapshot,
            &target,
            Operation::Rename("Submitted".into()),
            |_, _, _| Ok(14),
        )
        .unwrap();
    actions.cancel(&target);
    actions.edit(&target, "New draft".into());
    let original = actions.clone();
    assert!(!actions.resolve(&receipt(15, ApiActionOutcome::Succeeded, "重命名线程")));
    assert!(!actions.resolve(&receipt(14, ApiActionOutcome::Succeeded, "移出工作列表")));
    let mut wrong = receipt(14, ApiActionOutcome::Succeeded, "重命名线程");
    wrong.target_bot_id = Some("different-bot".into());
    assert!(!actions.resolve(&wrong));
    assert!(actions == original);
    assert!(actions.resolve(&receipt(14, ApiActionOutcome::Succeeded, "重命名线程")));
    assert_eq!(actions.editor(&target).title, "New draft");
    assert!(actions.editor(&target).notice.contains("新草稿"));
}

#[test]
fn unknown_blocks_both_operations_after_edit_until_matching_state_is_observed() {
    let mut snapshot = snapshot();
    let target = target("task");
    let mut actions = Actions::default();
    actions
        .submit(
            &snapshot,
            &target,
            Operation::Rename("Saved".into()),
            |_, _, _| Ok(16),
        )
        .unwrap();
    actions.resolve(&receipt(16, ApiActionOutcome::Unknown, "重命名线程"));
    actions.edit(&target, "Changed".into());
    assert!(
        actions
            .submit(&snapshot, &target, Operation::Drop, |_, _, _| panic!(
                "unknown must not resend"
            ))
            .is_err()
    );
    actions.review(&snapshot, &target);
    assert!(actions.editor(&target).blocked());
    snapshot.bots[0].config["work"][0]["title"] = json!("Saved");
    actions.review(&snapshot, &target);
    assert!(!actions.editor(&target).blocked());
    assert_eq!(actions.editor(&target).title, "Changed");
}

#[test]
fn confirmation_cancel_and_stale_target_never_dispatch_drop() {
    let mut snapshot = snapshot();
    let target = target("task");
    let mut actions = Actions::default();
    actions
        .confirm_drop(&snapshot, &target, false, |_, _, _| {
            panic!("cancel is read only")
        })
        .unwrap();
    snapshot.selected_thread = Some(super::tests::target("other"));
    assert!(
        actions
            .confirm_drop(&snapshot, &target, true, |_, _, _| panic!(
                "stale confirmation"
            ))
            .is_err()
    );
    assert!(!actions.editor(&target).blocked());
}

#[test]
fn drop_callback_has_exact_task_payload_and_failure_retains_target() {
    let snapshot = snapshot();
    let original = snapshot.clone();
    let target = target("task");
    let mut actions = Actions::default();
    actions
        .confirm_drop(&snapshot, &target, true, |method, body, label| {
            assert_eq!(method, "dropWork");
            assert_eq!(label, "移出工作列表");
            assert_eq!(body, json!({"botId":"owner","taskId":"task"}));
            Ok(17)
        })
        .unwrap();
    actions.resolve(&receipt(17, ApiActionOutcome::Rejected, "移出工作列表"));
    assert_eq!(snapshot, original);
    assert!(!actions.editor(&target).blocked());
    actions
        .confirm_drop(&snapshot, &target, true, |_, _, _| Ok(18))
        .unwrap();
    actions.resolve(&receipt(18, ApiActionOutcome::Unknown, "移出工作列表"));
    assert!(actions.editor(&target).blocked());
}

#[test]
fn invalid_capability_source_title_and_offline_never_dispatch() {
    let target = target("task");
    let mut state = snapshot();
    let mut actions = Actions::default();
    for title in [String::new(), "字".repeat(81)] {
        assert!(
            actions
                .submit(&state, &target, Operation::Rename(title), |_, _, _| panic!(
                    "invalid title"
                ))
                .is_err()
        );
    }
    state.page_data.clear();
    assert!(
        actions
            .submit(
                &state,
                &target,
                Operation::Rename("Name".into()),
                |_, _, _| panic!("unknown capability")
            )
            .is_err()
    );
    state
        .page_data
        .insert("hello".into(), json!({"renameThreads":true}).to_string());
    state.bots[0].config["work"][0]["source"] = json!({"kind":"routine"});
    assert!(actions.begin(&state, &target).is_err());
    state.online = false;
    assert!(
        actions
            .confirm_drop(&state, &target, true, |_, _, _| panic!("offline"))
            .is_err()
    );
    state.online = true;
    state.bots[0].config["work"][0]["status"] = json!("needsYou");
    assert!(
        actions
            .confirm_drop(&state, &target, true, |_, _, _| panic!("live"))
            .is_err()
    );
}

#[test]
fn cancel_rename_is_local_and_other_target_draft_is_untouched() {
    let state = snapshot();
    let first = target("task");
    let second = target("other");
    let mut actions = Actions::default();
    actions.begin(&state, &first).unwrap();
    actions.edit(&first, "Unsaved".into());
    actions.begin(&state, &second).unwrap();
    actions.edit(&second, "Keep".into());
    actions.cancel(&first);
    assert!(!actions.editor(&first).open);
    assert_eq!(actions.editor(&second).title, "Keep");
    actions.begin(&state, &first).unwrap();
    assert_eq!(actions.editor(&first).title, "Old");
}

#[test]
fn lifecycle_unknown_is_bound_to_work_task_even_when_thread_lane_changes() {
    let mut snapshot = snapshot();
    let original = target("task");
    let mut actions = Actions::default();
    actions
        .confirm_drop(&snapshot, &original, true, |_, _, _| Ok(20))
        .unwrap();
    actions.resolve(&receipt(20, ApiActionOutcome::Unknown, "移出工作列表"));
    let mut newer = original.clone();
    newer.thread_id = "replacement-thread".into();
    snapshot.bots[0].config["work"][0]["thread"] = json!(newer.thread_id);
    snapshot.selected_thread = Some(newer.clone());
    actions.review(&snapshot, &original);
    assert!(
        actions.editor(&original).blocked(),
        "a different lane is not evidence of Drop"
    );
    assert!(
        actions
            .confirm_drop(&snapshot, &newer, true, |_, _, _| panic!(
                "same task must not resend unknown Drop"
            ))
            .is_err()
    );
}
