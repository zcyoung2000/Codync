use super::*;
use crate::thread_actions::Operation;
use codync_nshm::{ApiActionOutcome, ApiActionReceipt, BotSummary};
use serde_json::json;

fn snapshot() -> Snapshot {
    let mut snapshot = Snapshot {
        online: true,
        selected_bot: Some("owner".into()),
        history_request_generation: 17,
        ..Snapshot::default()
    };
    for bot_id in ["owner", "other-owner"] {
        snapshot.bots.push(BotSummary {
            id: bot_id.into(),
            name: "同名 Bot".into(),
            backend: String::new(),
            status: String::new(),
            activity: String::new(),
            unread: 0,
            config: json!({"work":[
                {"id":"task","thread":"lane","title":"同名任务","status":"done"},
                {"id":"second","thread":"second-lane","title":"保留任务","status":"waiting"}
            ]}),
        });
    }
    snapshot
        .page_data
        .insert("hello".into(), json!({"renameThreads":true}).to_string());
    snapshot
}

fn target(snapshot: &Snapshot, task_id: &str) -> ThreadSelection {
    target_for(snapshot, "owner", task_id).unwrap()
}

fn receipt(id: u64, outcome: ApiActionOutcome) -> ApiActionReceipt {
    ApiActionReceipt {
        id,
        outcome,
        target_bot_id: Some("owner".into()),
        label: "移出工作列表".into(),
        message: "result".into(),
    }
}

#[test]
fn cancel_has_no_dispatch_or_snapshot_change() {
    let snapshot = snapshot();
    let original = snapshot.clone();
    let target = target(&snapshot, "task");
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
    assert!(
        !confirmations
            .finish(
                &snapshot,
                &mut actions,
                &confirmation,
                false,
                true,
                |_, _, _| panic!("cancel must not dispatch")
            )
            .unwrap()
    );
    assert!(!confirmations.is_open());
    assert!(!actions.editor(&target).blocked());
    assert_eq!(snapshot, original);
}

#[test]
fn details_dispatch_uses_captured_owner_and_task_without_selected_thread() {
    let snapshot = snapshot();
    let original = snapshot.clone();
    assert!(snapshot.selected_thread.is_none());
    let target = target(&snapshot, "task");
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
    assert!(
        confirmations
            .finish(
                &snapshot,
                &mut actions,
                &confirmation,
                true,
                true,
                |method, body, label| {
                    assert_eq!(method, "dropWork");
                    assert_eq!(body, json!({"botId":"owner","taskId":"task"}));
                    assert_eq!(label, "移出工作列表");
                    Ok(10)
                }
            )
            .unwrap()
    );
    assert!(actions.editor(&target).blocked());
    assert_eq!(snapshot, original);
}

#[test]
fn same_name_other_bot_and_selection_generation_cannot_retarget_confirmation() {
    for change_generation in [false, true] {
        let mut snapshot = snapshot();
        let target = target(&snapshot, "task");
        let mut actions = Actions::default();
        let mut confirmations = Confirmations::default();
        let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
        if change_generation {
            snapshot.history_request_generation += 2;
        } else {
            snapshot.selected_bot = Some("other-owner".into());
        }
        assert!(
            confirmations
                .finish(
                    &snapshot,
                    &mut actions,
                    &confirmation,
                    true,
                    true,
                    |_, _, _| panic!("stale selection")
                )
                .is_err()
        );
        assert!(!actions.editor(&target).blocked());
    }
}

#[test]
fn current_row_status_is_rechecked_after_confirmation_opens() {
    for status in ["working", "needsYou", "unknown", ""] {
        let mut snapshot = snapshot();
        let target = target(&snapshot, "task");
        let mut actions = Actions::default();
        let mut confirmations = Confirmations::default();
        let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
        snapshot.bots[0].config["work"][0]["status"] = json!(status);
        assert!(
            confirmations
                .finish(
                    &snapshot,
                    &mut actions,
                    &confirmation,
                    true,
                    true,
                    |_, _, _| panic!("task is no longer removable")
                )
                .is_err()
        );
        assert!(!actions.editor(&target).blocked());
    }
}

#[test]
fn removed_row_or_bot_and_replaced_lane_cannot_use_old_confirmation() {
    for mutation in 0..3 {
        let mut snapshot = snapshot();
        let target = target(&snapshot, "task");
        let mut actions = Actions::default();
        let mut confirmations = Confirmations::default();
        let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
        match mutation {
            0 => {
                snapshot.bots.remove(0);
            }
            1 => {
                snapshot.bots[0].config["work"]
                    .as_array_mut()
                    .unwrap()
                    .remove(0);
            }
            _ => snapshot.bots[0].config["work"][0]["thread"] = json!("replacement"),
        }
        assert!(
            confirmations
                .finish(
                    &snapshot,
                    &mut actions,
                    &confirmation,
                    true,
                    true,
                    |_, _, _| panic!("stale task")
                )
                .is_err()
        );
        assert!(!actions.editor(&target).blocked());
    }
}

#[test]
fn hidden_details_and_offline_changes_never_dispatch() {
    for disconnected in [false, true] {
        let mut snapshot = snapshot();
        let target = target(&snapshot, "task");
        let mut actions = Actions::default();
        let mut confirmations = Confirmations::default();
        let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
        if disconnected {
            snapshot.online = false;
        }
        assert!(
            confirmations
                .finish(
                    &snapshot,
                    &mut actions,
                    &confirmation,
                    true,
                    disconnected,
                    |_, _, _| panic!("closed or offline")
                )
                .is_err()
        );
    }
}

#[test]
fn opening_confirmation_requires_current_valid_live_row() {
    let mut snapshot = snapshot();
    let target = target(&snapshot, "task");
    let actions = Actions::default();
    let mut confirmations = Confirmations::default();
    snapshot.online = false;
    assert!(confirmations.begin(&snapshot, &actions, &target).is_err());
    snapshot.online = true;
    snapshot.selected_bot = Some("other-owner".into());
    assert!(confirmations.begin(&snapshot, &actions, &target).is_err());
    assert!(target_for(&snapshot, "", "task").is_err());
    assert!(target_for(&snapshot, "owner", "").is_err());
    assert!(target_for(&snapshot, "owner", "missing").is_err());
}

#[test]
fn waiting_task_without_thread_retains_real_empty_lane() {
    let mut snapshot = snapshot();
    snapshot.bots[0].config["work"][1]
        .as_object_mut()
        .unwrap()
        .remove("thread");
    let target = target(&snapshot, "second");
    assert!(target.thread_id.is_empty());
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
    confirmations
        .finish(
            &snapshot,
            &mut actions,
            &confirmation,
            true,
            true,
            |_, body, _| {
                assert_eq!(body, json!({"botId":"owner","taskId":"second"}));
                Ok(11)
            },
        )
        .unwrap();
}

#[test]
fn details_pending_and_unknown_block_threads_and_reopened_details() {
    let mut snapshot = snapshot();
    let target = target(&snapshot, "task");
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
    confirmations
        .finish(
            &snapshot,
            &mut actions,
            &confirmation,
            true,
            true,
            |_, _, _| Ok(12),
        )
        .unwrap();
    snapshot.selected_thread = Some(target.clone());
    for unknown in [false, true] {
        if unknown {
            assert!(actions.resolve(&receipt(12, ApiActionOutcome::Unknown)));
        }
        assert!(
            actions
                .confirm_drop(&snapshot, &target, true, |_, _, _| panic!(
                    "same shared task lock"
                ))
                .is_err()
        );
        assert!(
            Confirmations::default()
                .begin(&snapshot, &actions, &target)
                .is_err()
        );
        assert!(
            actions
                .submit(
                    &snapshot,
                    &target,
                    Operation::Rename("New".into()),
                    |_, _, _| panic!("rename must also share lock")
                )
                .is_err()
        );
    }
}

#[test]
fn threads_pending_or_unknown_blocks_details_even_if_confirmation_already_open() {
    for unknown in [false, true] {
        let mut snapshot = snapshot();
        let target = target(&snapshot, "task");
        let mut actions = Actions::default();
        let mut confirmations = Confirmations::default();
        let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
        snapshot.selected_thread = Some(target.clone());
        actions
            .confirm_drop(&snapshot, &target, true, |_, _, _| Ok(13))
            .unwrap();
        if unknown {
            actions.resolve(&receipt(13, ApiActionOutcome::Unknown));
        }
        assert!(
            confirmations
                .finish(
                    &snapshot,
                    &mut actions,
                    &confirmation,
                    true,
                    true,
                    |_, _, _| panic!("threads already owns task lock")
                )
                .is_err()
        );
        assert!(
            Confirmations::default()
                .begin(&snapshot, &actions, &target)
                .is_err()
        );
    }
}

#[test]
fn rejected_and_not_sent_keep_rows_and_allow_explicit_reconfirmation() {
    for outcome in [ApiActionOutcome::NotSent, ApiActionOutcome::Rejected] {
        let snapshot = snapshot();
        let original = snapshot.clone();
        let target = target(&snapshot, "task");
        let mut actions = Actions::default();
        let mut confirmations = Confirmations::default();
        let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
        confirmations
            .finish(
                &snapshot,
                &mut actions,
                &confirmation,
                true,
                true,
                |_, _, _| Ok(14),
            )
            .unwrap();
        assert!(actions.resolve(&receipt(14, outcome)));
        assert!(!actions.editor(&target).blocked());
        assert!(!actions.editor(&target).notice.is_empty());
        assert_eq!(snapshot, original);
        let retry = confirmations.begin(&snapshot, &actions, &target).unwrap();
        assert_ne!(retry.generation, confirmation.generation);
        confirmations
            .finish(&snapshot, &mut actions, &retry, true, true, |_, _, _| {
                Ok(15)
            })
            .unwrap();
    }
}

#[test]
fn success_only_releases_exact_task_and_uses_existing_runtime_projection() {
    let snapshot = snapshot();
    let original = snapshot.clone();
    let first = target(&snapshot, "task");
    let second = target(&snapshot, "second");
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    for (target, id) in [(&first, 16), (&second, 17)] {
        let confirmation = confirmations.begin(&snapshot, &actions, target).unwrap();
        confirmations
            .finish(
                &snapshot,
                &mut actions,
                &confirmation,
                true,
                true,
                |_, _, _| Ok(id),
            )
            .unwrap();
    }
    assert!(actions.resolve(&receipt(16, ApiActionOutcome::Succeeded)));
    assert!(!actions.editor(&first).blocked());
    assert!(actions.editor(&second).blocked());
    assert_eq!(snapshot, original);
}

#[test]
fn late_dialog_result_cannot_close_or_dispatch_new_confirmation() {
    let snapshot = snapshot();
    let first = target(&snapshot, "task");
    let second = target(&snapshot, "second");
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    let old = confirmations.begin(&snapshot, &actions, &first).unwrap();
    assert!(confirmations.begin(&snapshot, &actions, &second).is_err());
    confirmations
        .finish(&snapshot, &mut actions, &old, false, true, |_, _, _| {
            panic!("cancel")
        })
        .unwrap();
    let current = confirmations.begin(&snapshot, &actions, &second).unwrap();
    assert!(
        !confirmations
            .finish(&snapshot, &mut actions, &old, true, true, |_, _, _| panic!(
                "late dialog"
            ))
            .unwrap()
    );
    assert_eq!(confirmations.current.as_ref(), Some(&current));
    confirmations
        .finish(
            &snapshot,
            &mut actions,
            &current,
            true,
            true,
            |_, body, _| {
                assert_eq!(body["taskId"], "second");
                Ok(18)
            },
        )
        .unwrap();
}

#[test]
fn late_receipt_does_not_change_new_confirmation_or_different_bot() {
    let snapshot = snapshot();
    let first = target(&snapshot, "task");
    let second = target(&snapshot, "second");
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    let old = confirmations.begin(&snapshot, &actions, &first).unwrap();
    confirmations
        .finish(&snapshot, &mut actions, &old, true, true, |_, _, _| Ok(19))
        .unwrap();
    let current = confirmations.begin(&snapshot, &actions, &second).unwrap();
    let mut wrong_owner = receipt(19, ApiActionOutcome::Succeeded);
    wrong_owner.target_bot_id = Some("other-owner".into());
    assert!(!actions.resolve(&wrong_owner));
    assert!(!actions.resolve(&receipt(20, ApiActionOutcome::Succeeded)));
    assert!(actions.resolve(&receipt(19, ApiActionOutcome::Succeeded)));
    assert_eq!(confirmations.current.as_ref(), Some(&current));
    assert!(!actions.editor(&second).blocked());
}

#[test]
fn admission_failure_does_not_leave_a_phantom_request_lock() {
    let snapshot = snapshot();
    let original = snapshot.clone();
    let target = target(&snapshot, "task");
    let mut actions = Actions::default();
    let mut confirmations = Confirmations::default();
    let confirmation = confirmations.begin(&snapshot, &actions, &target).unwrap();
    assert!(
        confirmations
            .finish(
                &snapshot,
                &mut actions,
                &confirmation,
                true,
                true,
                |_, _, _| Err(ApiActionAdmissionError::CapacityReached)
            )
            .is_err()
    );
    assert!(!actions.editor(&target).blocked());
    assert!(confirmations.begin(&snapshot, &actions, &target).is_ok());
    assert_eq!(snapshot, original);
}
