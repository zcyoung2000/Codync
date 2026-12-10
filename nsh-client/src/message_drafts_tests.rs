use super::*;

fn quote(id: &str) -> Option<Value> {
    Some(json!({"id":id,"text":"quoted"}))
}

fn submitted() -> PendingSend {
    (1, "same".into(), vec![], false, "a".into())
}

#[test]
fn late_success_keeps_new_reply_with_unchanged_text() {
    let mut bindings = SendDrafts::default();
    let mut visible = ("same".into(), vec![], quote("first"));
    bindings.submitted(1, "a", visible.clone());
    bindings.choose_reply("a", &mut visible.2, quote("second"));
    let expected = visible.clone();
    bindings.settle(
        &submitted(),
        true,
        Some("a"),
        &mut visible,
        &mut SavedDrafts::new(),
    );
    assert_eq!(visible, expected);
}

#[test]
fn cancel_and_reselect_same_quote_is_a_new_edit() {
    let mut bindings = SendDrafts::default();
    let mut visible = ("same".into(), vec![], quote("first"));
    bindings.submitted(1, "a", visible.clone());
    bindings.choose_reply("a", &mut visible.2, None);
    bindings.choose_reply("a", &mut visible.2, quote("first"));
    let expected = visible.clone();
    bindings.settle(
        &submitted(),
        true,
        Some("a"),
        &mut visible,
        &mut SavedDrafts::new(),
    );
    assert_eq!(visible, expected);
}

#[test]
fn switched_bot_completion_keeps_saved_new_quote() {
    let mut bindings = SendDrafts::default();
    let mut draft = ("same".into(), vec![], quote("first"));
    bindings.submitted(1, "a", draft.clone());
    bindings.choose_reply("a", &mut draft.2, quote("second"));
    let mut saved = SavedDrafts::from([("a".into(), draft.clone())]);
    let mut visible = ("other bot".into(), vec![], quote("b"));
    let other = visible.clone();
    bindings.settle(&submitted(), true, Some("b"), &mut visible, &mut saved);
    assert_eq!(saved["a"], draft);
    assert_eq!(visible, other);
}

#[test]
fn failure_keeps_reply_and_contents() {
    let mut bindings = SendDrafts::default();
    let mut visible = ("same".into(), vec![], quote("first"));
    bindings.submitted(1, "a", visible.clone());
    bindings.choose_reply("a", &mut visible.2, quote("second"));
    let expected = visible.clone();
    bindings.settle(
        &submitted(),
        false,
        Some("a"),
        &mut visible,
        &mut SavedDrafts::new(),
    );
    assert_eq!(visible, expected);
}

#[test]
fn identical_text_retyping_and_attachment_edit_protect_whole_submission() {
    for saved_target in [false, true] {
        for change_files in [false, true] {
            let mut bindings = SendDrafts::default();
            let mut visible = ("same".into(), vec![], quote("first"));
            bindings.submitted(1, "a", visible.clone());
            bindings.edited("a");
            if change_files {
                visible.1.push(UploadFile {
                    name: "new.txt".into(),
                    path: "new.txt".into(),
                    size: 3,
                });
            }
            let expected = visible.clone();
            let mut saved = SavedDrafts::new();
            if saved_target {
                saved.insert("a".into(), visible.clone());
                visible = ("b".into(), vec![], None);
            }
            bindings.settle(
                &submitted(),
                true,
                Some(if saved_target { "b" } else { "a" }),
                &mut visible,
                &mut saved,
            );
            assert_eq!(if saved_target { &saved["a"] } else { &visible }, &expected);
        }
    }
}

#[test]
fn aba_switch_restores_new_quote_and_old_failure_does_not_touch_it() {
    for succeeded in [false, true] {
        let mut bindings = SendDrafts::default();
        let mut saved = SavedDrafts::new();
        let visible = ("same".into(), vec![], quote("first"));
        bindings.submitted(1, "a", visible.clone());
        saved.insert("a".into(), visible);
        bindings.choose_reply("a", &mut saved.get_mut("a").unwrap().2, quote("second"));
        let mut visible = saved.remove("a").unwrap();
        let expected = visible.clone();
        bindings.settle(&submitted(), succeeded, Some("a"), &mut visible, &mut saved);
        assert_eq!(visible, expected);
    }
}

#[test]
fn exact_success_clears_only_its_target_and_duplicate_receipt_is_inert() {
    for saved_target in [false, true] {
        let mut bindings = SendDrafts::default();
        let original = ("same".into(), vec![], quote("first"));
        bindings.submitted(1, "a", original.clone());
        let mut visible = if saved_target {
            ("b".into(), vec![], None)
        } else {
            original.clone()
        };
        let mut saved = SavedDrafts::from([
            ("a".into(), original),
            ("other".into(), ("keep".into(), vec![], None)),
        ]);
        bindings.settle(
            &submitted(),
            true,
            Some(if saved_target { "b" } else { "a" }),
            &mut visible,
            &mut saved,
        );
        assert_eq!(
            if saved_target { &saved["a"] } else { &visible },
            &ChatDraft::default()
        );
        assert_eq!(saved["other"].0, "keep");
        visible.0 = "new".into();
        bindings.settle(&submitted(), true, Some("a"), &mut visible, &mut saved);
        assert_eq!(visible.0, "new");
    }
}

#[test]
fn changed_quote_is_preserved_even_if_an_edit_callback_was_not_observed() {
    let mut bindings = SendDrafts::default();
    let mut visible = ("same".into(), vec![], quote("first"));
    bindings.submitted(1, "a", visible.clone());
    visible.2 = quote("second");
    bindings.settle(
        &submitted(),
        true,
        Some("a"),
        &mut visible,
        &mut SavedDrafts::new(),
    );
    assert_eq!(visible.2, quote("second"));
}

fn snapshot() -> Snapshot {
    Snapshot {
        selected_bot: Some("a".into()),
        online: true,
        bots: vec![BotSummary {
            id: "a".into(),
            name: "same name".into(),
            backend: "fixture".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({}),
        }],
        messages: vec![codync_nshm::Message {
            id: "entry".into(),
            bot_id: "a".into(),
            seq: 12,
            kind: "agent".into(),
            text: "quote text".into(),
            status: String::new(),
            data: json!({"final":true,"author":"member"}),
        }],
        ..Snapshot::default()
    }
}

#[test]
fn actual_reply_callback_rechecks_owner_and_entry_before_editing() {
    let mut snapshot = snapshot();
    let target = codync_nshm::reaction_actions::Target {
        bot_id: "a".into(),
        entry_id: "entry".into(),
        seq: 12,
    };
    let mut bindings = SendDrafts::default();
    let mut quote = None;
    assert!(bindings.reply_to(&snapshot, &target, &mut quote));
    assert_eq!(quote.as_ref().unwrap()["author"], "member");
    let original = quote.clone();
    snapshot.selected_bot = Some("b".into());
    assert!(!bindings.reply_to(&snapshot, &target, &mut quote));
    assert!(!bindings.cancel_reply(&snapshot, "a", &mut quote));
    assert_eq!(quote, original);
    snapshot.selected_bot = Some("a".into());
    snapshot.messages.clear();
    assert!(!bindings.reply_to(&snapshot, &target, &mut quote));
    assert_eq!(quote, original);
}

#[test]
fn actual_cancel_is_local_even_offline_and_protects_reselected_identical_quote() {
    let mut snapshot = snapshot();
    let mut bindings = SendDrafts::default();
    let mut visible = ("same".into(), vec![], quote("first"));
    bindings.submitted(1, "a", visible.clone());
    snapshot.online = false;
    assert!(bindings.cancel_reply(&snapshot, "a", &mut visible.2));
    bindings.choose_reply("a", &mut visible.2, quote("first"));
    bindings.settle(
        &submitted(),
        true,
        Some("a"),
        &mut visible,
        &mut SavedDrafts::new(),
    );
    assert_eq!(visible.2, quote("first"));
}
