use super::*;
use codync_nshm::BotSummary;
use serde_json::json;
use std::cell::Cell;

thread_local! {
    static UPLOAD_DIRECTORY: tempfile::TempDir =
        tempfile::tempdir().expect("create thread composer upload fixture directory");
}

fn receipt(id: u64, target: &ThreadSelection, outcome: SendOutcome) -> codync_nshm::SendReceipt {
    codync_nshm::SendReceipt {
        id,
        bot_id: target.thread_id.clone(),
        nonce: format!("nonce-{id}"),
        entry_id: None,
        outcome,
    }
}

#[test]
fn consumer_classified_failures_unlock_without_clearing_draft() {
    let target = target("bot", "task", "thread");
    for outcome in [SendOutcome::NotSent, SendOutcome::Rejected] {
        let mut snapshot = snapshot(&target, Some(true), Some(true));
        let mut state = ThreadComposer::default();
        state.edit_text(&target, "keep".into());
        state.send(&snapshot, &target, |_, _, _| 41).unwrap();
        snapshot
            .send_receipts
            .insert(41, receipt(41, &target, outcome));
        assert_eq!(state.consume(&snapshot), vec![41]);
        assert_eq!(state.draft(&target).text, "keep");
        assert_eq!(state.check_send(&snapshot, &target), Ok(()));
        assert!(!state.needs_review(&target));
        assert!(
            state
                .delivery_notice(&target)
                .unwrap()
                .contains("草稿已保留")
        );
    }
}

#[test]
fn consumer_unknown_waits_for_confirmation_and_preserves_new_edit() {
    let first = target("bot", "task", "thread-1");
    let second = target("bot", "task", "thread-2");
    let mut snapshot = snapshot(&first, Some(true), Some(true));
    let mut state = ThreadComposer::default();
    state.edit_text(&first, "sent version".into());
    state.send(&snapshot, &first, |_, _, _| 42).unwrap();
    snapshot
        .send_receipts
        .insert(42, receipt(42, &first, SendOutcome::Unknown));
    assert!(state.consume(&snapshot).is_empty());
    assert!(state.needs_review(&first));
    state.edit_text(&first, "new edit".into());
    assert_eq!(
        state.check_send(&snapshot, &first),
        Err(Blocked::Unconfirmed)
    );
    state.edit_text(&second, "another target".into());
    snapshot.selected_thread = Some(second.clone());
    snapshot.send_receipts.get_mut(&42).unwrap().outcome = SendOutcome::Sent;
    assert_eq!(state.consume(&snapshot), vec![42]);
    assert_eq!(state.draft(&first).text, "new edit");
    assert_eq!(state.draft(&second).text, "another target");
    assert!(!state.needs_review(&first));
    assert!(state.consume(&snapshot).is_empty());
}

#[test]
fn consumer_rejects_mismatched_request_and_lane_identity() {
    let target = target("bot", "task", "thread");
    let mut snapshot = snapshot(&target, Some(true), Some(true));
    let mut state = ThreadComposer::default();
    state.edit_text(&target, "keep".into());
    state.send(&snapshot, &target, |_, _, _| 43).unwrap();
    snapshot
        .send_receipts
        .insert(43, receipt(44, &target, SendOutcome::Sent));
    assert!(state.consume(&snapshot).is_empty());
    let mut wrong_lane = receipt(43, &target, SendOutcome::Sent);
    wrong_lane.bot_id = target.bot_id.clone();
    snapshot.send_receipts.insert(43, wrong_lane);
    assert!(state.consume(&snapshot).is_empty());
    assert_eq!(state.draft(&target).text, "keep");
    assert_eq!(state.check_send(&snapshot, &target), Err(Blocked::Sending));
}

#[test]
fn persisted_thread_text_restores_only_into_an_empty_exact_target() {
    let first = target("bot-a", "task-a", "thread-a");
    let other_task = target("bot-a", "task-b", "thread-a");
    let other_bot = target("bot-b", "task-a", "thread-a");
    let mut state = ThreadComposer::default();
    assert!(state.restore_text_if_missing(&first, "restored".into()));
    assert!(!state.restore_text_if_missing(&first, "stale copy".into()));
    assert!(!state.restore_text_if_missing(&other_task, String::new()));
    state.edit_text(&other_task, "new unsaved edit".into());
    assert!(!state.restore_text_if_missing(&other_task, "old saved text".into()));

    assert_eq!(state.draft(&first).text, "restored");
    assert_eq!(state.draft(&other_task).text, "new unsaved edit");
    assert_eq!(state.draft(&other_bot).text, "");
    let persisted = state.persisted_texts();
    assert!(persisted.contains(&(first, "restored".into())));
    assert!(persisted.contains(&(other_task, "new unsaved edit".into())));
}

#[test]
fn submitted_or_unconfirmed_text_is_not_written_back_as_an_unsent_draft() {
    let target = target("bot", "task", "thread");
    let mut snapshot = snapshot(&target, Some(true), Some(true));
    let mut state = ThreadComposer::default();
    state.edit_text(&target, "submitted text".into());
    state.send(&snapshot, &target, |_, _, _| 77).unwrap();
    assert!(state.persisted_texts().is_empty());

    snapshot
        .send_receipts
        .insert(77, receipt(77, &target, SendOutcome::Unknown));
    assert!(state.consume(&snapshot).is_empty());
    assert!(state.persisted_texts().is_empty());

    state.edit_text(&target, "new unsent text".into());
    assert_eq!(
        state.persisted_texts(),
        vec![(target.clone(), "new unsent text".into())]
    );

    snapshot.send_receipts.get_mut(&77).unwrap().outcome = SendOutcome::NotSent;
    assert_eq!(state.consume(&snapshot), vec![77]);
    assert_eq!(
        state.persisted_texts(),
        vec![(target, "new unsent text".into())]
    );
}

fn target(bot: &str, task: &str, thread: &str) -> ThreadSelection {
    ThreadSelection {
        bot_id: bot.into(),
        task_id: task.into(),
        thread_id: thread.into(),
    }
}

fn upload(name: &str) -> UploadFile {
    let path = UPLOAD_DIRECTORY.with(|directory| {
        let path = directory.path().join(name);
        std::fs::write(&path, b"data").expect("create thread composer upload fixture");
        path
    });
    UploadFile {
        name: name.into(),
        path,
        size: 4,
    }
}

fn snapshot(target: &ThreadSelection, talk: Option<bool>, files: Option<bool>) -> Snapshot {
    Snapshot {
        online: true,
        selected_thread: Some(target.clone()),
        bots: vec![BotSummary {
            id: target.bot_id.clone(),
            name: "fixture".into(),
            backend: String::new(),
            status: String::new(),
            activity: String::new(),
            unread: 0,
            config: json!({"work": [{"id": target.task_id, "thread": target.thread_id, "talk": talk, "talkFiles": files}]}),
        }],
        ..Snapshot::default()
    }
}

#[test]
fn targets_preserve_separate_text_and_attachments() {
    let first = target("bot", "task-1", "thread-1");
    let second = target("bot", "task-2", "thread-2");
    let mut state = ThreadComposer::default();
    state.edit_text(&first, "第一份草稿".into());
    state
        .add_files(
            &snapshot(&first, Some(true), Some(true)),
            &first,
            vec![upload("one.txt")],
        )
        .unwrap();
    assert_eq!(state.draft(&second), Draft::default());
    state.edit_text(&second, "第二份草稿".into());
    state
        .add_files(
            &snapshot(&second, Some(true), Some(true)),
            &second,
            vec![upload("two.txt")],
        )
        .unwrap();
    assert_eq!(state.draft(&first).text, "第一份草稿");
    assert_eq!(state.draft(&first).files, vec![upload("one.txt")]);
    assert_eq!(state.draft(&second).text, "第二份草稿");
    assert_eq!(state.draft(&second).files, vec![upload("two.txt")]);
}

#[test]
fn same_task_ids_on_different_bots_or_thread_sessions_stay_separate() {
    let first = target("bot-1", "task", "thread-1");
    let second = target("bot-2", "task", "thread-1");
    let restarted = target("bot-1", "task", "thread-2");
    let mut state = ThreadComposer::default();
    state.edit_text(&first, "original".into());
    assert!(state.draft(&second).text.is_empty());
    assert!(state.draft(&restarted).text.is_empty());
}

#[test]
fn late_success_clears_only_its_original_target() {
    let first = target("bot", "task-1", "thread-1");
    let second = target("bot", "task-2", "thread-2");
    let mut state = ThreadComposer::default();
    state.edit_text(&first, "相同文字".into());
    state
        .send(
            &snapshot(&first, Some(true), Some(true)),
            &first,
            |_, _, destination| {
                assert_eq!(destination, first);
                1
            },
        )
        .unwrap();
    state.edit_text(&second, "相同文字".into());
    state.complete(1, true);
    assert_eq!(state.draft(&second).text, "相同文字");
    assert!(state.draft(&first).text.is_empty());
}

#[test]
fn same_text_rewritten_after_submission_is_a_new_generation() {
    let target = target("bot", "task", "thread");
    let mut state = ThreadComposer::default();
    state.edit_text(&target, "原文".into());
    state
        .send(
            &snapshot(&target, Some(true), Some(true)),
            &target,
            |_, _, _| 1,
        )
        .unwrap();
    state.edit_text(&target, String::new());
    state.edit_text(&target, "原文".into());
    state.complete(1, true);
    assert_eq!(state.draft(&target).text, "原文");
}

#[test]
fn removed_and_readded_attachment_is_a_new_generation() {
    let target = target("bot", "task", "thread");
    let snapshot = snapshot(&target, Some(true), Some(true));
    let mut state = ThreadComposer::default();
    let first_file = upload("one.txt");
    state
        .add_files(&snapshot, &target, vec![first_file.clone()])
        .unwrap();
    state.send(&snapshot, &target, |_, _, _| 1).unwrap();
    state.remove_file(&target, &first_file.path);
    state
        .add_files(&snapshot, &target, vec![upload("one.txt")])
        .unwrap();
    state.complete(1, true);
    assert_eq!(state.draft(&target).files, vec![upload("one.txt")]);
}

#[test]
fn pending_blocks_only_its_target_and_never_dispatches_twice() {
    let first = target("bot", "task-1", "thread-1");
    let second = target("bot", "task-2", "thread-2");
    let mut state = ThreadComposer::default();
    state.edit_text(&first, "one".into());
    state
        .send(
            &snapshot(&first, Some(true), Some(true)),
            &first,
            |_, _, _| 1,
        )
        .unwrap();
    assert_eq!(
        state.send(
            &snapshot(&first, Some(true), Some(true)),
            &first,
            |_, _, _| panic!("duplicate dispatch")
        ),
        Err(Blocked::Sending)
    );
    state.edit_text(&second, "two".into());
    state
        .send(
            &snapshot(&second, Some(true), Some(true)),
            &second,
            |_, _, _| 2,
        )
        .unwrap();
    assert_eq!(state.pending_ids(), vec![1, 2]);
}

#[test]
fn failed_or_unknown_result_preserves_submission_and_does_not_resend() {
    let target = target("bot", "task", "thread");
    let snapshot = snapshot(&target, Some(true), Some(true));
    let mut state = ThreadComposer::default();
    state.edit_text(&target, "uncertain".into());
    state
        .add_files(&snapshot, &target, vec![upload("keep.txt")])
        .unwrap();
    state.send(&snapshot, &target, |_, _, _| 1).unwrap();
    state.complete(1, false);
    assert_eq!(state.draft(&target).text, "uncertain");
    assert_eq!(state.draft(&target).files, vec![upload("keep.txt")]);
    assert_eq!(state.submissions[&1].draft.text, "uncertain");
    assert_eq!(state.pending_ids(), vec![1]);
    assert_eq!(
        state.send(&snapshot, &target, |_, _, _| panic!("uncertain resend")),
        Err(Blocked::Unconfirmed)
    );
}

#[test]
fn editing_does_not_bypass_unknown_delivery_protection() {
    let target = target("bot", "task", "thread");
    let snapshot = snapshot(&target, Some(true), Some(true));
    let mut state = ThreadComposer::default();
    state.edit_text(&target, "old".into());
    state.send(&snapshot, &target, |_, _, _| 1).unwrap();
    state.complete(1, false);
    state.edit_text(&target, "new".into());
    assert_eq!(
        state.check_send(&snapshot, &target),
        Err(Blocked::Unconfirmed)
    );
    state.edit_text(&target, "old".into());
    assert_eq!(
        state.check_send(&snapshot, &target),
        Err(Blocked::Unconfirmed)
    );
}

#[test]
fn late_failure_on_first_target_preserves_second_target() {
    let first = target("bot", "task-1", "thread-1");
    let second = target("bot", "task-2", "thread-2");
    let mut state = ThreadComposer::default();
    state.edit_text(&first, "first".into());
    state
        .send(
            &snapshot(&first, Some(true), Some(true)),
            &first,
            |_, _, _| 1,
        )
        .unwrap();
    state.edit_text(&second, "second".into());
    state.complete(1, false);
    assert_eq!(state.draft(&first).text, "first");
    assert_eq!(state.draft(&second).text, "second");
    assert!(state.delivery_notice(&second).is_none());
}

#[test]
fn readonly_and_missing_talk_block_actual_send_and_attachment_callbacks() {
    let target = target("bot", "task", "thread");
    for (talk, expected) in [
        (Some(false), Blocked::ReadOnly),
        (None, Blocked::UnknownTalk),
    ] {
        let snapshot = snapshot(&target, talk, Some(true));
        let mut state = ThreadComposer::default();
        state.edit_text(&target, "keep".into());
        assert_eq!(
            state.send(&snapshot, &target, |_, _, _| panic!("readonly dispatch")),
            Err(expected)
        );
        assert_eq!(
            state.add_files(&snapshot, &target, vec![upload("new.txt")]),
            Err(expected)
        );
        assert_eq!(state.draft(&target).text, "keep");
        assert!(state.draft(&target).files.is_empty());
    }
}

#[test]
fn no_file_capability_preserves_attachments_and_blocks_entire_send() {
    let target = target("bot", "task", "thread");
    for (files, expected) in [
        (Some(false), Blocked::FilesDisabled),
        (None, Blocked::UnknownFiles),
    ] {
        let mut state = ThreadComposer::default();
        state.edit_text(&target, "keep text".into());
        let keep_file = upload("keep.txt");
        state
            .add_files(
                &snapshot(&target, Some(true), Some(true)),
                &target,
                vec![keep_file.clone()],
            )
            .unwrap();
        let restricted = snapshot(&target, Some(true), files);
        assert_eq!(
            state.send(&restricted, &target, |_, _, _| panic!("file dispatch")),
            Err(expected)
        );
        assert_eq!(
            state.add_files(&restricted, &target, vec![upload("new.txt")]),
            Err(expected)
        );
        assert_eq!(state.draft(&target).files, vec![upload("keep.txt")]);
        state.remove_file(&target, &keep_file.path);
        state
            .send(&restricted, &target, |text, files, _| {
                assert_eq!(text, "keep text");
                assert!(files.is_empty());
                1
            })
            .unwrap();
    }
}

#[test]
fn stale_target_and_offline_callbacks_do_not_dispatch_or_attach() {
    let first = target("bot", "task-1", "thread-1");
    let second = target("bot", "task-2", "thread-2");
    let mut state = ThreadComposer::default();
    state.edit_text(&first, "keep".into());
    let mut offline = snapshot(&first, Some(true), Some(true));
    offline.online = false;
    for (snapshot, expected) in [
        (
            snapshot(&second, Some(true), Some(true)),
            Blocked::TargetChanged,
        ),
        (offline, Blocked::Offline),
    ] {
        let calls = Cell::new(0);
        assert_eq!(
            state.send(&snapshot, &first, |_, _, _| {
                calls.set(calls.get() + 1);
                1
            }),
            Err(expected)
        );
        assert_eq!(calls.get(), 0);
        assert_eq!(
            state.add_files(&snapshot, &first, vec![upload("late-picker.txt")]),
            Err(expected)
        );
    }
}

#[test]
fn archived_capabilities_require_bot_task_and_thread_match() {
    let target = target("bot", "task", "thread");
    let mut snapshot = snapshot(&target, None, None);
    snapshot.bots.clear();
    snapshot.page_data.insert(
        "threads".into(),
        json!({"threads": [
            {"botId": "other", "id": "task", "thread": "thread", "talk": false},
            {"botId": "bot", "id": "task", "thread": "old-thread", "talk": false},
            {"botId": "bot", "id": "task", "thread": "thread", "talk": true, "talkFiles": false}
        ]})
        .to_string(),
    );
    assert_eq!(capabilities(&snapshot, &target).talk, Some(true));
    assert_eq!(capabilities(&snapshot, &target).files, Some(false));
    let missing = ThreadSelection {
        task_id: "missing".into(),
        ..target.clone()
    };
    assert_eq!(capabilities(&snapshot, &missing), Capabilities::default());
}

#[test]
fn routine_and_request_have_specific_readonly_reasons() {
    let target = target("bot", "task", "thread");
    for (source, expected) in [("routine", "例行任务"), ("request", "其他 Bot 的请求")] {
        let mut snapshot = snapshot(&target, Some(false), Some(false));
        snapshot.thread_status = "needsYou".into();
        snapshot.bots[0].config["work"][0]["source"] = json!({"kind": source});
        assert!(
            capabilities(&snapshot, &target)
                .read_only_reason()
                .unwrap()
                .contains(expected)
        );
    }
}

#[test]
fn even_same_value_edit_keeps_its_generation_after_late_success() {
    let target = target("bot", "task", "thread");
    let mut state = ThreadComposer::default();
    state.edit_text(&target, "same".into());
    state
        .send(
            &snapshot(&target, Some(true), Some(true)),
            &target,
            |_, _, _| 1,
        )
        .unwrap();
    state.edit_text(&target, "same".into());
    state.complete(1, true);
    assert_eq!(state.draft(&target).text, "same");
}

#[test]
fn edited_pending_version_survives_both_success_and_failure() {
    let target = target("bot", "task", "thread");
    let snapshot = snapshot(&target, Some(true), Some(true));
    for succeeded in [true, false] {
        let mut state = ThreadComposer::default();
        state.edit_text(&target, "submitted".into());
        state
            .add_files(&snapshot, &target, vec![upload("sent.txt")])
            .unwrap();
        state
            .send(&snapshot, &target, |text, files, destination| {
                assert_eq!(text, "submitted");
                assert_eq!(files, vec![upload("sent.txt")]);
                assert_eq!(destination, target);
                1
            })
            .unwrap();
        state.edit_text(&target, "new version".into());
        state
            .add_files(&snapshot, &target, vec![upload("new.txt")])
            .unwrap();
        state.complete(1, succeeded);
        assert_eq!(state.draft(&target).text, "new version");
        assert_eq!(
            state.draft(&target).files,
            vec![upload("sent.txt"), upload("new.txt")]
        );
        if !succeeded {
            assert_eq!(state.submissions[&1].draft.text, "submitted");
            assert_eq!(state.submissions[&1].draft.files, vec![upload("sent.txt")]);
        }
    }
}

#[test]
fn out_of_order_and_duplicate_results_do_not_clear_newer_drafts() {
    let first = target("bot", "task-1", "thread-1");
    let second = target("bot", "task-2", "thread-2");
    let mut state = ThreadComposer::default();
    for (target, id) in [(&first, 1), (&second, 2)] {
        state.edit_text(target, format!("draft {id}"));
        state
            .send(
                &snapshot(target, Some(true), Some(true)),
                target,
                |_, _, _| id,
            )
            .unwrap();
    }
    state.complete(2, true);
    assert!(state.draft(&second).text.is_empty());
    assert_eq!(state.draft(&first).text, "draft 1");
    state.edit_text(&second, "new".into());
    state.complete(1, false);
    state.complete(2, true);
    state.complete(999, true);
    assert_eq!(state.draft(&second).text, "new");
    assert_eq!(state.draft(&first).text, "draft 1");
}

#[test]
fn capability_changes_are_checked_at_send_and_picker_completion() {
    let target = target("bot", "task", "thread");
    let allowed = snapshot(&target, Some(true), Some(true));
    let mut state = ThreadComposer::default();
    state.edit_text(&target, "keep".into());
    assert_eq!(state.check_send(&allowed, &target), Ok(()));
    assert_eq!(can_attach(&allowed, &target), Ok(()));
    let readonly = snapshot(&target, Some(false), Some(false));
    assert_eq!(
        state.send(&readonly, &target, |_, _, _| panic!("stale enabled button")),
        Err(Blocked::ReadOnly)
    );
    assert_eq!(
        state.add_files(&readonly, &target, vec![upload("late.txt")]),
        Err(Blocked::ReadOnly)
    );
    let no_files = snapshot(&target, Some(true), Some(false));
    assert_eq!(
        state.add_files(&no_files, &target, vec![upload("late.txt")]),
        Err(Blocked::FilesDisabled)
    );
    assert_eq!(state.draft(&target).text, "keep");
    assert!(state.draft(&target).files.is_empty());
}

#[test]
fn current_unknown_capabilities_do_not_inherit_archived_permissions() {
    let target = target("bot", "task", "thread");
    let mut snapshot = snapshot(&target, None, None);
    snapshot.page_data.insert(
        "threads".into(),
        json!({"threads": [
            {"botId": "bot", "id": "task", "thread": "thread", "talk": true, "talkFiles": true}
        ]})
        .to_string(),
    );
    let capabilities = capabilities(&snapshot, &target);
    assert_eq!(capabilities.talk, None);
    assert_eq!(capabilities.files, None);
    assert!(capabilities.read_only_reason().unwrap().contains("未提供"));
}

#[test]
fn success_clears_original_files_but_not_identical_files_on_other_target() {
    let first = target("bot", "task-1", "thread-1");
    let second = target("bot", "task-2", "thread-2");
    let mut state = ThreadComposer::default();
    for target in [&first, &second] {
        state
            .add_files(
                &snapshot(target, Some(true), Some(true)),
                target,
                vec![upload("same.txt")],
            )
            .unwrap();
    }
    state
        .send(
            &snapshot(&first, Some(true), Some(true)),
            &first,
            |_, _, _| 1,
        )
        .unwrap();
    state.complete(1, true);
    assert!(state.draft(&first).files.is_empty());
    assert_eq!(state.draft(&second).files, vec![upload("same.txt")]);
}
