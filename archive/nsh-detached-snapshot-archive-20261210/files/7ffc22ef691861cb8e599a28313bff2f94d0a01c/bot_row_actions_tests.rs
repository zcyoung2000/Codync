use super::*;
use codync_nshm::{ApiActionOutcome, ApiActionReceipt, BotSummary, Snapshot};
use serde_json::json;

fn snapshot() -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some("selected".into()),
        bots: ["selected", "row", "same-name"]
            .into_iter()
            .map(|id| BotSummary {
                id: id.into(),
                name: "同名 Bot".into(),
                backend: "codex".into(),
                status: "idle".into(),
                activity: String::new(),
                unread: 0,
                config: json!({"id":id,"name":"同名 Bot","backend":"codex",
                    "pinned":false,"hidden":false,"future":{"newOption":42}}),
            })
            .collect(),
        ..Snapshot::default()
    }
}

fn receipt(id: u64, bot_id: &str, action: Action, outcome: ApiActionOutcome) -> ApiActionReceipt {
    ApiActionReceipt {
        id,
        target_bot_id: Some(bot_id.into()),
        label: action.label().into(),
        outcome,
        message: "raw Host result".into(),
    }
}

#[test]
fn row_menu_offers_real_toggles_and_existing_routes() {
    let mut snapshot = snapshot();
    let actions = Actions::default();
    let menu = actions.menu(&snapshot, "row");
    assert_eq!(
        menu.iter().map(|entry| entry.action).collect::<Vec<_>>(),
        [
            Action::Pin(true),
            Action::Hide(true),
            Action::Edit,
            Action::Template
        ]
    );
    assert!(menu.iter().all(|entry| entry.enabled));
    snapshot.bots[1].config["pinned"] = json!(true);
    snapshot.bots[1].config["hidden"] = json!(true);
    let menu = actions.menu(&snapshot, "row");
    assert_eq!(menu[0].action, Action::Pin(false));
    assert_eq!(menu[1].action, Action::Hide(false));
}

#[test]
fn unselected_same_name_row_dispatches_only_its_id_and_one_field() {
    let snapshot = snapshot();
    let before = snapshot.clone();
    let mut actions = Actions::default();
    let effect = actions
        .activate(
            &snapshot,
            "row",
            Some(Action::Pin(true)),
            |method, body, label| {
                assert_eq!(method, "updateBot");
                assert_eq!(body, json!({"id":"row","pinned":true}));
                assert_eq!(label, Action::Pin(true).label());
                Ok(11)
            },
        )
        .unwrap();
    assert!(matches!(effect, Effect::Submitted));
    assert_eq!(snapshot, before);
    assert!(actions.blocked("row"));
    assert!(!actions.blocked("same-name"));
}

#[test]
fn hide_and_unhide_are_partial_updates_not_delete_or_drop() {
    for desired in [true, false] {
        let mut snapshot = snapshot();
        snapshot.bots[1].config["hidden"] = json!(!desired);
        let mut actions = Actions::default();
        actions
            .activate(
                &snapshot,
                "row",
                Some(Action::Hide(desired)),
                |method, body, _| {
                    assert_eq!(method, "updateBot");
                    assert_eq!(body, json!({"id":"row","hidden":desired}));
                    Ok(12)
                },
            )
            .unwrap();
        assert_eq!(snapshot.bots[1].config["future"], json!({"newOption":42}));
        assert_eq!(snapshot.bots[1].config["hidden"], json!(!desired));
    }
}

#[test]
fn offline_removed_and_bot_offline_callbacks_never_dispatch() {
    for variant in 0..4 {
        let mut snapshot = snapshot();
        match variant {
            0 => snapshot.online = false,
            1 => {
                snapshot.bots.remove(1);
            }
            2 => snapshot.bots[1].config["offline"] = json!(true),
            _ => snapshot.bots[1].config["deleted"] = json!(true),
        }
        let mut actions = Actions::default();
        let result = actions.activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| {
            panic!("invalid target dispatched")
        });
        assert!(result.is_err());
        assert!(
            actions
                .menu(&snapshot, "row")
                .iter()
                .all(|entry| !entry.enabled)
        );
    }
}

#[test]
fn lead_cannot_be_hidden_even_if_menu_was_opened_before_role_change() {
    let mut snapshot = snapshot();
    snapshot.bots[1].config["lead"] = json!(true);
    let mut actions = Actions::default();
    assert!(
        !actions
            .menu(&snapshot, "row")
            .iter()
            .any(|entry| matches!(entry.action, Action::Hide(_)))
    );
    assert!(
        actions
            .activate(
                &snapshot,
                "row",
                Some(Action::Hide(true)),
                |_, _, _| panic!("lead hidden")
            )
            .is_err()
    );
}

#[test]
fn already_hidden_lead_can_be_restored_like_official_hidden_bots_list() {
    let mut snapshot = snapshot();
    snapshot.bots[1].config["lead"] = json!(true);
    snapshot.bots[1].config["hidden"] = json!(true);
    let mut actions = Actions::default();
    assert!(
        actions
            .menu(&snapshot, "row")
            .iter()
            .any(|entry| entry.action == Action::Hide(false) && entry.enabled)
    );
    actions
        .activate(
            &snapshot,
            "row",
            Some(Action::Hide(false)),
            |method, body, _| {
                assert_eq!(method, "updateBot");
                assert_eq!(body, json!({"id":"row","hidden":false}));
                Ok(1)
            },
        )
        .unwrap();
}

#[test]
fn stale_toggle_and_unknown_boolean_are_not_guessed() {
    let mut snapshot = snapshot();
    let mut actions = Actions::default();
    snapshot.bots[1].config["pinned"] = json!(true);
    assert!(
        actions
            .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| panic!(
                "stale menu dispatched"
            ))
            .is_err()
    );
    snapshot.bots[1].config["hidden"] = json!("future representation");
    assert!(
        !actions
            .menu(&snapshot, "row")
            .iter()
            .any(|entry| matches!(entry.action, Action::Hide(_)))
    );
    assert!(
        actions
            .activate(
                &snapshot,
                "row",
                Some(Action::Hide(true)),
                |_, _, _| panic!("unknown flag dispatched")
            )
            .is_err()
    );
}

#[test]
fn absent_flags_use_official_false_defaults() {
    let mut snapshot = snapshot();
    snapshot.bots[1]
        .config
        .as_object_mut()
        .unwrap()
        .remove("pinned");
    snapshot.bots[1]
        .config
        .as_object_mut()
        .unwrap()
        .remove("hidden");
    let menu = Actions::default().menu(&snapshot, "row");
    assert_eq!(menu[0].action, Action::Pin(true));
    assert_eq!(menu[1].action, Action::Hide(true));
}

#[test]
fn pending_prevents_duplicate_or_conflicting_toggles_but_not_other_bots() {
    let snapshot = snapshot();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(1))
        .unwrap();
    for action in [Action::Pin(true), Action::Hide(true)] {
        assert!(
            actions
                .activate(&snapshot, "row", Some(action), |_, _, _| panic!(
                    "duplicate dispatched"
                ))
                .is_err()
        );
    }
    assert!(
        actions
            .menu(&snapshot, "row")
            .iter()
            .filter(|entry| entry.action.is_update())
            .all(|entry| !entry.enabled)
    );
    actions
        .activate(
            &snapshot,
            "same-name",
            Some(Action::Hide(true)),
            |_, _, _| Ok(2),
        )
        .unwrap();
    assert!(actions.blocked("same-name"));
}

#[test]
fn cancelled_context_menu_has_no_dispatch_or_state_change() {
    let snapshot = snapshot();
    let mut actions = Actions::default();
    let before = actions.clone();
    assert!(matches!(
        actions
            .activate(&snapshot, "row", None, |_, _, _| panic!(
                "cancel dispatched"
            ))
            .unwrap(),
        Effect::None
    ));
    assert_eq!(actions, before);
}

#[test]
fn rejected_and_not_sent_keep_config_and_allow_a_new_request() {
    for outcome in [ApiActionOutcome::Rejected, ApiActionOutcome::NotSent] {
        let snapshot = snapshot();
        let before = snapshot.clone();
        let mut actions = Actions::default();
        actions
            .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(1))
            .unwrap();
        let notice = actions
            .resolve(&receipt(1, "row", Action::Pin(true), outcome))
            .unwrap();
        assert!(notice.contains("raw Host result"));
        assert!(!actions.blocked("row"));
        actions
            .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(2))
            .unwrap();
        assert_eq!(snapshot, before);
    }
}

#[test]
fn unknown_stays_blocked_and_never_projects_success() {
    let snapshot = snapshot();
    let before = snapshot.clone();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Hide(true)), |_, _, _| Ok(1))
        .unwrap();
    let notice = actions
        .resolve(&receipt(
            1,
            "row",
            Action::Hide(true),
            ApiActionOutcome::Unknown,
        ))
        .unwrap();
    assert!(notice.contains("未知"));
    assert!(notice.contains("raw Host result"));
    assert!(actions.blocked("row"));
    assert!(
        actions
            .activate(
                &snapshot,
                "row",
                Some(Action::Hide(true)),
                |_, _, _| panic!("unknown resent")
            )
            .is_err()
    );
    assert_eq!(snapshot, before);
}

#[test]
fn receipt_requires_exact_bot_request_and_action_label() {
    let snapshot = snapshot();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(1))
        .unwrap();
    for wrong in [
        receipt(2, "row", Action::Pin(true), ApiActionOutcome::Succeeded),
        receipt(
            1,
            "same-name",
            Action::Pin(true),
            ApiActionOutcome::Succeeded,
        ),
        receipt(1, "row", Action::Hide(true), ApiActionOutcome::Succeeded),
    ] {
        assert!(actions.resolve(&wrong).is_none());
        assert!(actions.blocked("row"));
    }
    let mut unknown_target = receipt(1, "row", Action::Pin(true), ApiActionOutcome::Succeeded);
    unknown_target.target_bot_id = None;
    assert!(actions.resolve(&unknown_target).is_none());
}

#[test]
fn late_old_receipt_does_not_release_new_generation_or_other_bot() {
    let snapshot = snapshot();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(1))
        .unwrap();
    actions
        .resolve(&receipt(
            1,
            "row",
            Action::Pin(true),
            ApiActionOutcome::Rejected,
        ))
        .unwrap();
    actions
        .activate(&snapshot, "row", Some(Action::Hide(true)), |_, _, _| Ok(2))
        .unwrap();
    actions
        .activate(
            &snapshot,
            "same-name",
            Some(Action::Pin(true)),
            |_, _, _| Ok(3),
        )
        .unwrap();
    assert!(
        actions
            .resolve(&receipt(
                1,
                "row",
                Action::Pin(true),
                ApiActionOutcome::Succeeded
            ))
            .is_none()
    );
    assert!(actions.blocked("row"));
    assert!(actions.blocked("same-name"));
    actions
        .resolve(&receipt(
            2,
            "row",
            Action::Hide(true),
            ApiActionOutcome::Succeeded,
        ))
        .unwrap();
    assert!(!actions.blocked("row"));
    assert!(actions.blocked("same-name"));
}

#[test]
fn success_and_filter_projection_do_not_change_selection_messages_or_drafts() {
    let mut snapshot = snapshot();
    let selected = snapshot.selected_bot.clone();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Hide(true)), |_, _, _| Ok(1))
        .unwrap();
    actions
        .resolve(&receipt(
            1,
            "row",
            Action::Hide(true),
            ApiActionOutcome::Succeeded,
        ))
        .unwrap();
    assert_eq!(snapshot.bots[1].config["hidden"], json!(false));
    snapshot.bots[1].config["hidden"] = json!(true);
    assert!(
        !crate::chat_ui::filtered_bots(&snapshot.bots, "", "all")
            .iter()
            .any(|bot| bot.id == "row")
    );
    assert_eq!(
        crate::chat_ui::filtered_bots(&snapshot.bots, "", "hidden")[0].id,
        "row"
    );
    assert_eq!(snapshot.selected_bot, selected);
    assert!(snapshot.messages.is_empty());
}

#[test]
fn admission_failure_does_not_leave_a_pending_operation() {
    let snapshot = snapshot();
    let mut actions = Actions::default();
    let error = actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| {
            Err(ApiActionAdmissionError::CapacityReached)
        })
        .unwrap_err();
    assert!(error.contains(ApiActionAdmissionError::CapacityReached.message()));
    assert!(!actions.blocked("row"));
    actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(9))
        .unwrap();
    assert!(actions.blocked("row"));
}

#[test]
fn selection_changes_and_removed_rows_do_not_retarget_receipts() {
    let mut snapshot = snapshot();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(1))
        .unwrap();
    snapshot.selected_bot = Some("same-name".into());
    snapshot.bots.remove(1);
    let before = snapshot.clone();
    assert!(
        actions
            .resolve(&receipt(
                1,
                "row",
                Action::Pin(true),
                ApiActionOutcome::Succeeded
            ))
            .is_some()
    );
    assert_eq!(snapshot, before);
    assert!(!actions.blocked("same-name"));
    assert!(
        actions
            .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| panic!(
                "removed row dispatched"
            ))
            .is_err()
    );
}

#[test]
fn settings_route_uses_row_identity_and_group_route_preserves_members() {
    let mut snapshot = snapshot();
    let mut actions = Actions::default();
    snapshot.bots[1].config["kind"] = json!("group");
    snapshot.bots[1].config["members"] = json!(["one", "two"]);
    let Effect::Edit(bot) = actions
        .activate(&snapshot, "row", Some(Action::Edit), |_, _, _| {
            panic!("route dispatched")
        })
        .unwrap()
    else {
        panic!("wrong route")
    };
    assert_eq!(bot.id, "row");
    assert_eq!(bot.config["members"], json!(["one", "two"]));
    assert!(
        !actions
            .menu(&snapshot, "row")
            .iter()
            .any(|entry| entry.action == Action::Template)
    );
    assert!(
        actions
            .activate(&snapshot, "row", Some(Action::Template), |_, _, _| panic!(
                "template dispatched"
            ))
            .is_err()
    );
    assert_eq!(snapshot.selected_bot.as_deref(), Some("selected"));
}

#[test]
fn template_reuses_portable_filter_without_identity_or_transcript() {
    let mut snapshot = snapshot();
    snapshot.bots[1].config["managedWorkspace"] = json!(true);
    snapshot.bots[1].config["cwd"] = json!("/private/managed/workspace");
    snapshot.bots[1].config["loginProfile"] = json!("private-profile");
    let mut actions = Actions::default();
    let Effect::Template(draft) = actions
        .activate(&snapshot, "row", Some(Action::Template), |_, _, _| {
            panic!("template dispatched")
        })
        .unwrap()
    else {
        panic!("wrong route")
    };
    assert!(draft.get("id").is_none());
    assert!(draft.get("loginProfile").is_none());
    assert!(draft.get("future").is_none());
    assert_eq!(draft["cwd"], json!(""));
    assert_eq!(draft["name"], json!("同名 Bot 副本"));
    assert_eq!(snapshot.selected_bot.as_deref(), Some("selected"));
}

#[test]
fn unknown_matching_roster_does_not_unlock_another_field_or_claim_success() {
    let mut snapshot = snapshot();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(1))
        .unwrap();
    actions
        .resolve(&receipt(
            1,
            "row",
            Action::Pin(true),
            ApiActionOutcome::Unknown,
        ))
        .unwrap();
    snapshot.bots[1].config["pinned"] = json!(true);
    assert!(
        actions
            .menu(&snapshot, "row")
            .iter()
            .filter(|entry| entry.action.is_update())
            .all(|entry| !entry.enabled)
    );
    assert!(
        actions
            .activate(
                &snapshot,
                "row",
                Some(Action::Hide(true)),
                |_, _, _| panic!("unknown bypassed with another field")
            )
            .is_err()
    );
    let notice = actions.notice("row");
    assert!(notice.contains("结果未知"));
    assert!(notice.contains("暂无核对后解锁入口"));
}

#[test]
fn row_routes_preserve_an_inflight_settings_session_and_unknown_form() {
    let snapshot = snapshot();
    let bot = snapshot.bots[1].clone();
    assert!(guard_route(&Effect::Edit(bot.clone()), true, false).is_err());
    assert!(guard_route(&Effect::Edit(bot.clone()), false, true).is_ok());
    let mut group = bot;
    group.config["kind"] = json!("group");
    assert!(guard_route(&Effect::Edit(group.clone()), false, true).is_err());
    assert!(guard_route(&Effect::Edit(group), true, false).is_ok());
    assert!(guard_route(&Effect::Template(json!({"name":"draft"})), false, true).is_err());
    assert!(guard_route(&Effect::Submitted, true, true).is_ok());
}

#[test]
fn pending_or_unknown_row_config_cannot_be_bypassed_by_editing_same_bot() {
    let snapshot = snapshot();
    let mut actions = Actions::default();
    actions
        .activate(&snapshot, "row", Some(Action::Pin(true)), |_, _, _| Ok(1))
        .unwrap();
    for unknown in [false, true] {
        if unknown {
            actions
                .resolve(&receipt(
                    1,
                    "row",
                    Action::Pin(true),
                    ApiActionOutcome::Unknown,
                ))
                .unwrap();
        }
        assert!(
            actions
                .activate(&snapshot, "row", Some(Action::Edit), |_, _, _| panic!(
                    "edit unexpectedly dispatched"
                ))
                .is_err()
        );
        assert!(
            !actions
                .menu(&snapshot, "row")
                .iter()
                .find(|entry| entry.action == Action::Edit)
                .unwrap()
                .enabled
        );
        assert!(matches!(
            actions
                .activate(
                    &snapshot,
                    "same-name",
                    Some(Action::Edit),
                    |_, _, _| panic!("edit dispatched")
                )
                .unwrap(),
            Effect::Edit(_)
        ));
    }
}

#[test]
fn row_update_guard_preserves_an_already_open_same_bot_configuration() {
    for action in [Action::Pin(true), Action::Hide(false)] {
        assert!(guard_editor(action, true).is_err());
        assert!(guard_editor(action, false).is_ok());
    }
    assert!(guard_editor(Action::Template, true).is_ok());
    assert!(guard_editor(Action::Edit, true).is_ok());
}
