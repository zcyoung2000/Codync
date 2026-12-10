use super::*;
use codync_nshm::{BotSummary, Snapshot};

fn source() -> Value {
    json!({"id":"source-bot","name":"Source","backend":"future-agent","description":"Instructions",
        "cwd":"/managed/source","managedWorkspace":true,"permission":"future-permission","mode":"future-mode",
        "modelOptions":{"futureOption":"futureValue"},"compaction":{"kind":"tokens","tokens":12000},
        "sharedFolders":{"team":["/project"]},"maxThreads":null,"loginProfile":"not-portable",
        "members":["other-bot"],"threadId":"thread","taskId":"task","pinned":true,"status":"working",
        "token":"private","session":{"id":"private-session"}})
}

fn snapshot() -> Snapshot {
    Snapshot {
        bots: ["a", "b"]
            .into_iter()
            .map(|id| BotSummary {
                id: id.into(),
                name: "Same display name".into(),
                backend: "future-agent".into(),
                status: "idle".into(),
                activity: String::new(),
                unread: 0,
                config: {
                    let mut settings = source();
                    settings["description"] = json!(id);
                    settings
                },
            })
            .collect(),
        ..Snapshot::default()
    }
}

#[test]
fn preview_requires_explicit_application_and_keeps_name_and_nested_configuration() {
    let draft = json!({"name":"My draft name","backend":"claude","description":"Original draft"});
    let mut selection = Selection::default();
    selection
        .stage(&draft, false, &source(), "source".into())
        .unwrap();
    assert_eq!(draft["description"], "Original draft");
    let next = selection
        .apply(selection.preview.as_ref().unwrap().ticket, &draft, false)
        .unwrap();
    assert_eq!(next["name"], "My draft name");
    assert_eq!(next["description"], "Instructions");
    assert_eq!(next["cwd"], "");
    assert_eq!(next["backend"], "future-agent");
    assert_eq!(next["permission"], "future-permission");
    assert_eq!(next["mode"], "future-mode");
    assert_eq!(next["modelOptions"], source()["modelOptions"]);
    assert_eq!(next["compaction"], source()["compaction"]);
    assert_eq!(next["sharedFolders"], source()["sharedFolders"]);
    assert!(next.get("maxThreads").is_some_and(Value::is_null));
    for key in [
        "id",
        "members",
        "threadId",
        "taskId",
        "loginProfile",
        "token",
        "session",
        "status",
        "pinned",
    ] {
        assert!(next.get(key).is_none(), "{key}");
    }
    assert!(selection.preview.is_none());
}

#[test]
fn same_named_sources_are_selected_by_bot_id_and_missing_targets_preserve_draft() {
    let draft = crate::chat_ui::fresh_bot();
    let mut selection = Selection::default();
    let snapshot = snapshot();
    selection.choose_bot(&snapshot, "b", &draft, false).unwrap();
    assert_eq!(
        selection.preview.as_ref().unwrap().settings["description"],
        "b"
    );
    let before = selection.clone();
    assert!(
        selection
            .choose_bot(&snapshot, "missing", &draft, false)
            .is_err()
    );
    assert_eq!(selection, before);
    assert_eq!(draft, crate::chat_ui::fresh_bot());
}

#[test]
fn edits_even_when_reverted_invalidate_old_loads_and_apply_callbacks() {
    let draft = crate::chat_ui::fresh_bot();
    let mut selection = Selection::default();
    let ticket = selection.begin_load(&draft, false).unwrap();
    selection.changed();
    assert!(
        selection
            .loaded(ticket, &draft, false, &source(), "late file".into())
            .is_err()
    );
    selection
        .stage(&draft, false, &source(), "preview".into())
        .unwrap();
    let ticket = selection.preview.as_ref().unwrap().ticket;
    selection.changed();
    assert!(selection.apply(ticket, &draft, false).is_err());
}

#[test]
fn newer_preview_cancel_and_new_form_sessions_reject_late_imports() {
    let draft = crate::chat_ui::fresh_bot();
    let mut selection = Selection::default();
    let old = selection.begin_load(&draft, false).unwrap();
    selection
        .stage(&draft, false, &source(), "new source".into())
        .unwrap();
    let current = selection.preview.clone();
    assert!(
        selection
            .loaded(old, &draft, false, &source(), "late".into())
            .is_err()
    );
    assert_eq!(selection.preview, current);
    selection.cancel();
    assert!(!selection.open);
    assert!(
        selection
            .loaded(old, &draft, false, &source(), "late".into())
            .is_err()
    );
}

#[test]
fn saving_pending_and_unknown_cannot_be_bypassed_by_applying_a_template() {
    let draft = crate::chat_ui::fresh_bot();
    let mut selection = Selection::default();
    selection
        .stage(&draft, false, &source(), "preview".into())
        .unwrap();
    let ticket = selection.preview.as_ref().unwrap().ticket;
    assert!(selection.apply(ticket, &draft, true).is_err());
    assert!(selection.begin_load(&draft, true).is_err());
    assert!(selection.preview.is_some());
    for target in [
        json!({"id":"edited-bot","name":"Edit"}),
        json!({"kind":"group","name":"Group"}),
    ] {
        assert!(selection.apply(ticket, &target, false).is_err());
        assert!(
            selection
                .stage(&target, false, &source(), "source".into())
                .is_err()
        );
    }
}

#[test]
fn changed_draft_cannot_be_overwritten_and_empty_name_stays_empty() {
    let draft = crate::chat_ui::fresh_bot();
    let mut selection = Selection::default();
    selection
        .stage(&draft, false, &source(), "preview".into())
        .unwrap();
    let ticket = selection.preview.as_ref().unwrap().ticket;
    let mut changed = draft.clone();
    changed["name"] = json!("New user name");
    assert!(selection.apply(ticket, &changed, false).is_err());
    assert_eq!(selection.apply(ticket, &draft, false).unwrap()["name"], "");
}

#[test]
fn pasted_json_is_previewed_through_the_same_whitelist_and_invalid_json_is_not_applied() {
    let draft = crate::chat_ui::fresh_bot();
    let mut selection = Selection {
        json_text: source().to_string(),
        ..Selection::default()
    };
    selection.stage_json(&draft, false).unwrap();
    assert!(
        selection
            .preview
            .as_ref()
            .unwrap()
            .settings
            .get("id")
            .is_none()
    );
    selection.json_text = "invalid JSON".into();
    assert!(selection.stage_json(&draft, false).is_err());
    assert!(selection.preview.is_none());
}

#[test]
fn deleted_plain_and_group_sources_cannot_be_used_and_available_agent_values_are_not_guessed() {
    let draft = crate::chat_ui::fresh_bot();
    let mut snapshot = snapshot();
    let mut selection = Selection::default();
    for (key, value) in [
        ("deleted", json!(true)),
        ("plain", json!(true)),
        ("kind", json!("group")),
    ] {
        snapshot.bots[0].config = source();
        snapshot.bots[0].config[key] = value;
        assert!(selection.choose_bot(&snapshot, "a", &draft, false).is_err());
    }
    assert!(agent_notice(&snapshot, "future-agent").contains("没有可用性资料"));
    snapshot.page_data.insert(
        "hello".into(),
        json!({"backends":[{"id":"future-agent","available":false}]}).to_string(),
    );
    assert!(agent_notice(&snapshot, "future-agent").contains("尚不可用"));
    snapshot.page_data.insert(
        "hello".into(),
        json!({"backends":[{"id":"future-agent","available":true}]}).to_string(),
    );
    assert!(agent_notice(&snapshot, "future-agent").contains("已报告可用"));
}
