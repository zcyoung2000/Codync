use super::*;

fn context(bot: &str, revision: u64) -> Context {
    Context {
        bot_id: bot.into(),
        backend: "claude".into(),
        project_folder: "/fixture/project".into(),
        shared_enabled: Some(true),
        harness_enabled: Some(true),
        harness_shared: false,
        supported: true,
        memory_rev: Some(revision),
    }
}

fn view(bot: &str, revision: u64) -> Value {
    let hash = format!("{:x}", Sha256::digest(b"current"));
    json!({
        "shared": true,
        "yours": {"entries": [], "used": 0, "cap": 400},
        "bot": {"entries": [], "used": 7, "cap": 800},
        "files": {
            "yours": {"files": [{"bot": null, "name": "note.md", "description": null,
                "tokens": 4, "deleted": false, "version": 10, "hash": hash, "updatedAt": 1000}], "folder": "/fixture/shared"},
            "bot": {"files": [{"bot": bot, "name": "note.md", "description": "Topic",
                "tokens": 4, "deleted": false, "version": 10, "hash": hash, "updatedAt": 1000}], "folder": "/fixture/bot"},
            "cap": 2000, "folderCap": 20
        },
        "dreams": [], "projectMemory": {"path": "/fixture/project/MEMORY.md", "text": "project"},
        "memoryRev": revision
    })
}

fn detail(bot: &str, shared: bool) -> Value {
    let owner = if shared { Value::Null } else { json!(bot) };
    json!({"file": "note.md", "shared": shared, "content": "current",
    "hash": format!("{:x}", Sha256::digest(b"current")), "path": "/fixture/note.md",
    "versions": [
        {"id": 10, "bot": owner, "name": "note.md", "content": "current", "author": "bot",
            "authorBot": bot, "cause": "edit", "at": 1000, "rev": 5},
        {"id": 9, "bot": owner, "name": "note.md", "content": null, "author": "user",
            "authorBot": null, "cause": "delete", "at": 900, "rev": 4}
    ]})
}

fn loaded() -> State {
    let mut state = State::default();
    let request = state
        .observe(Some(context("alpha", 5)), true, true)
        .unwrap();
    assert!(state.apply(ReadResult {
        request,
        answer: Ok(view("alpha", 5))
    }));
    state
}

#[test]
fn request_payload_contains_only_the_official_read_arguments() {
    let mut state = loaded();
    let request = state.open_file(true, "note.md").unwrap();
    assert_eq!(request.method(), "memoryFile");
    assert_eq!(
        request.body(),
        json!({"botId": "alpha", "shared": true, "file": "note.md"})
    );
    assert_eq!(request.minimum_memory_rev, Some(5));
    let list = state.refresh().unwrap();
    assert_eq!(list.method(), "memory");
    assert_eq!(list.body(), json!({"botId": "alpha"}));
}

#[test]
fn empty_layer_response_is_bound_to_the_original_request_even_after_a_bot_round_trip() {
    let mut state = State::default();
    let old = state
        .observe(Some(context("alpha", 5)), true, true)
        .unwrap();
    state.observe(Some(context("beta", 5)), true, true).unwrap();
    let current = state
        .observe(Some(context("alpha", 5)), true, true)
        .unwrap();
    assert!(!state.apply(ReadResult {
        request: old,
        answer: Ok(view("alpha", 5))
    }));
    assert!(state.view.is_none());
    assert!(state.apply(ReadResult {
        request: current,
        answer: Ok(view("alpha", 5))
    }));
}

#[test]
fn same_filename_in_shared_and_bot_layers_cannot_cross_fill_the_detail() {
    let mut state = loaded();
    let bot_file = state.open_file(false, "note.md").unwrap();
    let shared_file = state.open_file(true, "note.md").unwrap();
    assert!(!state.apply(ReadResult {
        request: bot_file,
        answer: Ok(detail("alpha", false))
    }));
    assert!(state.detail.is_none());
    assert!(state.apply(ReadResult {
        request: shared_file,
        answer: Ok(detail("alpha", true))
    }));
    assert!(state.detail.as_ref().unwrap().target.shared);
}

#[test]
fn newer_memory_revision_invalidates_pending_note_and_rejects_older_list() {
    let mut state = loaded();
    let file = state.open_file(false, "note.md").unwrap();
    let list = state
        .observe(Some(context("alpha", 7)), true, true)
        .unwrap();
    assert!(state.view.is_none());
    assert!(!state.apply(ReadResult {
        request: file,
        answer: Ok(detail("alpha", false))
    }));
    assert!(state.apply(ReadResult {
        request: list,
        answer: Ok(view("alpha", 6))
    }));
    assert!(state.view.is_none());
    assert!(state.error.is_some());
}

#[test]
fn older_roster_event_cannot_lower_an_accepted_memory_revision() {
    let mut state = loaded();
    assert!(
        state
            .observe(Some(context("alpha", 4)), true, true)
            .is_none()
    );
    assert_eq!(state.view.as_ref().unwrap().memory_rev, 5);
    let request = state.refresh().unwrap();
    assert_eq!(request.minimum_memory_rev, Some(5));
    assert!(state.apply(ReadResult {
        request,
        answer: Ok(view("alpha", 4))
    }));
    assert!(state.view.is_none());
}

#[test]
fn settings_change_preserves_the_same_bots_revision_floor() {
    let mut state = loaded();
    let mut changed = context("alpha", 3);
    changed.harness_enabled = Some(false);
    let request = state.observe(Some(changed), true, true).unwrap();
    assert_eq!(request.minimum_memory_rev, Some(5));
}

#[test]
fn closing_panel_or_disconnecting_invalidates_the_in_flight_read() {
    let mut state = loaded();
    let file = state.open_file(false, "note.md").unwrap();
    state.observe(Some(context("alpha", 5)), true, false);
    assert!(!state.apply(ReadResult {
        request: file,
        answer: Ok(detail("alpha", false))
    }));
    let list = state
        .observe(Some(context("alpha", 5)), true, true)
        .unwrap();
    state.observe(Some(context("alpha", 5)), false, true);
    assert!(!state.apply(ReadResult {
        request: list,
        answer: Ok(view("alpha", 5))
    }));
    assert!(state.view.is_none());
}

#[test]
fn closing_and_reopening_the_same_note_does_not_accept_the_old_request() {
    let mut state = loaded();
    let old = state.open_file(false, "note.md").unwrap();
    state.close_file();
    let current = state.open_file(false, "note.md").unwrap();
    assert!(!state.apply(ReadResult {
        request: old,
        answer: Ok(detail("alpha", false))
    }));
    assert!(state.apply(ReadResult {
        request: current,
        answer: Ok(detail("alpha", false))
    }));
}

#[test]
fn historical_deletion_and_current_content_are_distinct_local_choices() {
    let mut state = loaded();
    let request = state.open_file(false, "note.md").unwrap();
    assert!(state.apply(ReadResult {
        request,
        answer: Ok(detail("alpha", false))
    }));
    state.choose_version(Some(9));
    assert_eq!(state.selected_version, Some(9));
    assert!(state.detail.as_ref().unwrap().versions[1].content.is_none());
    state.choose_version(Some(99));
    assert_eq!(state.selected_version, Some(9));
    state.choose_version(None);
    assert_eq!(
        state.detail.as_ref().unwrap().content.as_deref(),
        Some("current")
    );
}

#[test]
fn changed_note_hash_or_version_identity_is_rejected_without_a_preview() {
    let mut state = loaded();
    let request = state.open_file(false, "note.md").unwrap();
    let mut answer = detail("alpha", false);
    answer["content"] = json!("changed");
    assert!(state.apply(ReadResult {
        request,
        answer: Ok(answer)
    }));
    assert!(state.detail.is_none());
    let request = state.open_file(false, "note.md").unwrap();
    let mut answer = detail("alpha", false);
    answer["versions"][0]["bot"] = json!("beta");
    assert!(state.apply(ReadResult {
        request,
        answer: Ok(answer)
    }));
    assert!(state.detail.is_none());
    assert!(state.detail_error.is_some());
}

#[test]
fn transport_failure_is_visible_and_does_not_automatically_retry() {
    let mut state = State::default();
    let request = state
        .observe(Some(context("alpha", 5)), true, true)
        .unwrap();
    assert!(state.apply(ReadResult {
        request,
        answer: Err("offline fixture".into())
    }));
    assert_eq!(state.error.as_deref(), Some("offline fixture"));
    assert!(
        state
            .observe(Some(context("alpha", 5)), true, true)
            .is_none()
    );
    assert!(state.refresh().is_some());
}

#[test]
fn old_or_malformed_memory_payload_is_an_error_rather_than_an_empty_success() {
    assert!(MemoryView::parse(&json!({"entries": []}), "alpha").is_err());
    let mut answer = view("alpha", 5);
    answer["files"]["bot"]["files"][0]["bot"] = json!("beta");
    assert!(MemoryView::parse(&answer, "alpha").is_err());
}

#[test]
fn project_selection_forces_a_new_read_of_external_harness_memory() {
    let mut state = loaded();
    let request = state.choose_section(Section::Project).unwrap();
    assert!(state.view.is_none());
    assert!(state.apply(ReadResult {
        request,
        answer: Ok(view("alpha", 5))
    }));
    assert_eq!(state.section, Section::Project);
    assert_eq!(
        state.view.as_ref().unwrap().project.as_ref().unwrap().text,
        "project"
    );
}

#[test]
fn unsupported_group_has_no_requests_or_cached_memory() {
    let mut state = loaded();
    let mut group = context("group", 5);
    group.supported = false;
    assert!(state.observe(Some(group), true, true).is_none());
    assert!(state.view.is_none());
    assert!(!state.can_read());
}

#[test]
fn info_dismisses_on_bot_or_panel_boundary_and_section_selection() {
    let mut state = loaded();
    state.info = Some(crate::memory_info::Kind::Dreams);
    state.observe(Some(context("alpha", 5)), true, false);
    assert!(state.info.is_none());
    state.observe(Some(context("alpha", 5)), true, true);
    state.info = Some(crate::memory_info::Kind::Harness);
    state.choose_section(Section::Shared);
    assert!(state.info.is_none());
}

#[test]
fn shared_setting_change_refreshes_memory_without_leaving_the_shared_section() {
    let mut state = loaded();
    state.choose_section(Section::Shared);
    let mut changed = context("alpha", 6);
    changed.shared_enabled = Some(false);
    assert!(state.observe(Some(changed), true, true).is_some());
    assert_eq!(state.section, Section::Shared);
    assert!(state.view.is_none());
}
