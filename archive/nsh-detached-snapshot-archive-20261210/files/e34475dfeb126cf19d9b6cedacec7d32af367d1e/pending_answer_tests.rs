use super::*;

fn card(owner: &str, id: &str) -> Message {
    Message {
        id: id.into(),
        bot_id: owner.into(),
        seq: 1,
        kind: "notice".into(),
        text: "Question".into(),
        status: "pending".into(),
        data: json!({"decision":true,"status":"pending","question":"What should happen?","choices":[]}),
    }
}

fn state(card: Message) -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some(card.bot_id.clone()),
        bots: vec![BotSummary {
            id: card.bot_id.clone(),
            name: "Display".into(),
            backend: String::new(),
            status: String::new(),
            activity: String::new(),
            unread: 0,
            config: json!({}),
        }],
        messages: vec![card],
        ..Snapshot::default()
    }
}

fn ready() -> (Forms, Snapshot, Target) {
    let message = card("owner", "question");
    let target = Target::from_card(&message).unwrap();
    let mut forms = Forms::default();
    forms.edit(&target, "my answer".into());
    (forms, state(message), target)
}

#[test]
fn callback_dispatches_the_exact_card_owner_and_content_without_changing_selection() {
    let (mut forms, snapshot, target) = ready();
    forms
        .submit(&snapshot, &target, |submitted, text| {
            assert_eq!(submitted, target);
            assert_eq!(text, "my answer");
            Ok(31)
        })
        .unwrap();
    assert_eq!(snapshot.selected_bot.as_deref(), Some("owner"));
    assert_eq!(forms.text(&target), "my answer");
    assert!(
        forms.editors[&target.key]
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == 31)
    );
}

#[test]
fn callback_rechecks_offline_changed_bot_card_version_and_empty_text_before_dispatch() {
    for case in [
        "offline",
        "selection",
        "version",
        "deleted",
        "terminal",
        "type",
        "empty",
        "command",
    ] {
        let (mut forms, mut snapshot, target) = ready();
        match case {
            "offline" => snapshot.online = false,
            "selection" => snapshot.selected_bot = Some("other".into()),
            "version" => snapshot.messages[0].data["question"] = json!("New version"),
            "deleted" => snapshot.messages.clear(),
            "terminal" => snapshot.messages[0].data["status"] = json!("answered"),
            "type" => snapshot.messages[0].kind = "permission".into(),
            "empty" => forms.edit(&target, " \n ".into()),
            _ => forms.edit(&target, "/do-something".into()),
        }
        assert!(
            forms
                .submit(&snapshot, &target, |_, _| panic!("{case} dispatched"))
                .is_err()
        );
    }
}

#[test]
fn drafts_are_isolated_by_owner_task_lane_card_identity_and_not_display_name() {
    let (mut forms, _, first) = ready();
    let other_owner = Target::from_card(&card("other", "question")).unwrap();
    let other_card = Target::from_card(&card("owner", "second")).unwrap();
    let mut task_card = card("owner", "question");
    task_card.data["task"] = json!("task");
    let task = Target::from_card(&task_card).unwrap();
    for target in [&other_owner, &other_card, &task] {
        assert!(forms.text(target).is_empty());
        forms.edit(target, "other words".into());
    }
    assert_eq!(forms.text(&first), "my answer");
    let mut lane_card = task_card;
    lane_card.data["thread"] = json!({"id":"thread"});
    assert!(
        Target::from_card(&lane_card).is_none(),
        "Thread-lane own words are not supported by official protocol"
    );
}

#[test]
fn clear_only_changes_this_draft_and_never_sends_or_releases_a_pending_submission() {
    let (mut forms, snapshot, target) = ready();
    let other = Target::from_card(&card("other", "question")).unwrap();
    forms.edit(&other, "keep".into());
    forms.clear(&target);
    assert!(forms.text(&target).is_empty());
    assert_eq!(forms.text(&other), "keep");
    assert!(
        forms
            .submit(&snapshot, &target, |_, _| panic!(
                "cancel must not dispatch"
            ))
            .is_err()
    );
    forms.edit(&target, "answer".into());
    forms.submit(&snapshot, &target, |_, _| Ok(1)).unwrap();
    forms.clear(&target);
    forms.edit(&target, "changed after clear".into());
    assert!(
        forms
            .submit(&snapshot, &target, |_, _| panic!(
                "clear must not unlock pending"
            ))
            .is_err()
    );
}

#[test]
fn late_confirmed_result_clears_only_unchanged_submitted_text() {
    for edit in [false, true] {
        let (mut forms, snapshot, target) = ready();
        forms.submit(&snapshot, &target, |_, _| Ok(1)).unwrap();
        if edit {
            forms.edit(&target, "my answer".into());
        }
        assert!(forms.resolve(1, &target, ApiActionOutcome::Succeeded, false, "confirmed"));
        assert_eq!(forms.text(&target), if edit { "my answer" } else { "" });
    }
}

#[test]
fn late_result_never_clears_new_question_version_or_another_card_draft() {
    let (mut forms, snapshot, target) = ready();
    forms.submit(&snapshot, &target, |_, _| Ok(5)).unwrap();
    let mut changed = card("owner", "question");
    changed.data["question"] = json!("Changed question");
    let new_target = Target::from_card(&changed).unwrap();
    forms.edit(&new_target, "new draft".into());
    let other = Target::from_card(&card("owner", "second")).unwrap();
    forms.edit(&other, "second draft".into());
    assert!(forms.resolve(
        5,
        &target,
        ApiActionOutcome::Succeeded,
        false,
        "old confirmed"
    ));
    assert_eq!(forms.text(&new_target), "new draft");
    assert_eq!(forms.text(&other), "second draft");
}

#[test]
fn request_owner_and_question_version_are_all_required_to_resolve() {
    let (mut forms, snapshot, target) = ready();
    forms.submit(&snapshot, &target, |_, _| Ok(5)).unwrap();
    assert!(!forms.resolve(6, &target, ApiActionOutcome::Succeeded, false, "wrong id"));
    let mut wrong = target.clone();
    wrong.question_version = json!({"question":"other"});
    assert!(!forms.resolve(
        5,
        &wrong,
        ApiActionOutcome::Succeeded,
        false,
        "wrong version"
    ));
    let wrong = Target::from_card(&card("other", "question")).unwrap();
    assert!(!forms.resolve(5, &wrong, ApiActionOutcome::Succeeded, false, "wrong owner"));
    assert_eq!(forms.text(&target), "my answer");
    assert!(forms.reason(&snapshot, &target).is_some());
}

#[test]
fn unknown_keeps_draft_and_local_pending_even_after_edit_or_unrelated_receipts() {
    let (mut forms, snapshot, target) = ready();
    forms.submit(&snapshot, &target, |_, _| Ok(5)).unwrap();
    assert!(!forms.resolve(
        5,
        &target,
        ApiActionOutcome::Unknown,
        false,
        "not confirmed"
    ));
    forms.edit(&target, "edited".into());
    forms.resolve_not_sent(&ApiActionReceipt {
        id: 5,
        label: "other action".into(),
        target_bot_id: Some("owner".into()),
        outcome: ApiActionOutcome::Rejected,
        message: "other".into(),
    });
    assert!(
        forms
            .submit(&snapshot, &target, |_, _| panic!("Unknown replay"))
            .is_err()
    );
    assert_eq!(forms.text(&target), "edited");
}

#[test]
fn definite_not_sent_and_rejected_keep_draft_and_allow_explicit_retry() {
    for outcome in [ApiActionOutcome::NotSent, ApiActionOutcome::Rejected] {
        let (mut forms, snapshot, target) = ready();
        forms.submit(&snapshot, &target, |_, _| Ok(9)).unwrap();
        forms.resolve_not_sent(&ApiActionReceipt {
            id: 9,
            label: codync_nshm::pending_answer::LABEL.into(),
            target_bot_id: Some("owner".into()),
            outcome,
            message: "definite".into(),
        });
        assert_eq!(forms.text(&target), "my answer");
        forms.submit(&snapshot, &target, |_, _| Ok(10)).unwrap();
    }
}

#[test]
fn admission_refusal_retains_input_and_creates_no_pending_request() {
    let (mut forms, snapshot, target) = ready();
    assert!(
        forms
            .submit(&snapshot, &target, |_, _| Err("capacity".into()))
            .is_err()
    );
    assert_eq!(forms.text(&target), "my answer");
    assert!(forms.editors[&target.key].pending.is_none());
}

#[test]
fn local_submission_immediately_blocks_only_its_own_choice_buttons_until_definite_completion() {
    let (mut forms, snapshot, target) = ready();
    forms.submit(&snapshot, &target, |_, _| Ok(12)).unwrap();
    assert!(forms.blocks_choice("owner", "question"));
    assert!(!forms.blocks_choice("other", "question"));
    assert!(!forms.blocks_choice("owner", "other-question"));
    forms.resolve(12, &target, ApiActionOutcome::Unknown, false, "unknown");
    assert!(forms.blocks_choice("owner", "question"));
    forms.resolve(12, &target, ApiActionOutcome::NotSent, false, "not sent");
    assert!(!forms.blocks_choice("owner", "question"));
}
