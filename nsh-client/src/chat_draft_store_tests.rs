use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn test_path(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir()
        .join(format!(
            "codync-nsh-drafts-{label}-{}-{nonce}",
            std::process::id()
        ))
        .join("nsh-chat-drafts.json")
}

#[test]
fn bot_and_thread_text_restore_under_exact_stable_identities() {
    let path = test_path("identity");
    let mut store = Store::load_from(&path).unwrap();
    store.set_bot_text("bot-a", "主聊天草稿".into()).unwrap();
    store
        .set_thread_text("bot-a", "task-a", "thread-a", "线程草稿".into())
        .unwrap();
    store
        .set_thread_text("bot-a", "task-b", "thread-a", "另一任务草稿".into())
        .unwrap();

    let restored = Store::load_from(&path).unwrap();
    assert_eq!(restored.bot_text("bot-a"), "主聊天草稿");
    assert_eq!(restored.bot_text("bot-b"), "");
    assert_eq!(
        restored.thread_text("bot-a", "task-a", "thread-a"),
        "线程草稿"
    );
    assert_eq!(
        restored.thread_text("bot-a", "task-b", "thread-a"),
        "另一任务草稿"
    );
    assert_eq!(restored.thread_text("bot-b", "task-a", "thread-a"), "");
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn clearing_one_draft_preserves_other_bots_and_threads() {
    let path = test_path("clear");
    let mut store = Store::load_from(&path).unwrap();
    store.set_bot_text("bot-a", "a".into()).unwrap();
    store.set_bot_text("bot-b", "b".into()).unwrap();
    store
        .set_thread_text("bot-a", "task", "thread", "thread".into())
        .unwrap();
    store.set_bot_text("bot-a", String::new()).unwrap();

    let restored = Store::load_from(&path).unwrap();
    assert_eq!(restored.bot_text("bot-a"), "");
    assert_eq!(restored.bot_text("bot-b"), "b");
    assert_eq!(restored.thread_text("bot-a", "task", "thread"), "thread");
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn clearing_a_submitted_draft_is_durable_and_does_not_clear_other_targets() {
    let path = test_path("submitted");
    let mut store = Store::load_from(&path).unwrap();
    store.set_bot_text("bot-a", "submitted".into()).unwrap();
    store.set_bot_text("bot-b", "still unsent".into()).unwrap();
    store.set_bot_text("bot-a", String::new()).unwrap();

    let restored = Store::load_from(&path).unwrap();
    assert_eq!(restored.bot_text("bot-a"), "");
    assert_eq!(restored.bot_text("bot-b"), "still unsent");
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn invalid_or_oversized_store_is_preserved_instead_of_silently_overwritten() {
    let path = test_path("invalid");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, br#"{"version":99,"drafts":[]}"#).unwrap();
    let (mut store, warning) = Store::load_or_readonly(&path);
    assert!(warning.is_some());
    assert!(store.set_bot_text("bot", String::new()).is_ok());
    assert!(store.set_bot_text("bot", "new draft".into()).is_err());
    assert_eq!(fs::read(&path).unwrap(), br#"{"version":99,"drafts":[]}"#);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();

    let path = test_path("size");
    let mut store = Store::load_from(&path).unwrap();
    let result = store.set_bot_text("bot", "x".repeat(MAX_TEXT_BYTES + 1));
    assert!(result.is_err());
    assert_eq!(store.bot_text("bot"), "");
    assert!(!path.exists());
}

#[cfg(unix)]
#[test]
fn persisted_file_is_created_with_user_only_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let path = test_path("mode");
    let mut store = Store::load_from(&path).unwrap();
    store.set_bot_text("bot", "private draft".into()).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn restoring_a_draft_never_dispatches_or_changes_other_state() {
    let path = test_path("restore-only");
    let mut first = Store::load_from(&path).unwrap();
    first
        .set_bot_text("bot", "do not auto send".into())
        .unwrap();
    let restored = Store::load_from(&path).unwrap();
    assert_eq!(restored.bot_text("bot"), "do not auto send");
    assert_eq!(restored.drafts.len(), 1);
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn complete_draft_persists_text_file_references_and_reply_quote() {
    let path = test_path("complete-draft");
    let attachment_dir = path.parent().unwrap().join("attachments");
    fs::create_dir_all(&attachment_dir).unwrap();
    let attachment = attachment_dir.join("private file.txt");
    fs::write(&attachment, b"content is not copied into the draft store").unwrap();
    let file = codync_nshm::UploadFile {
        name: "private file.txt".into(),
        path: attachment.clone(),
        size: fs::metadata(&attachment).unwrap().len(),
    };
    let draft = Draft {
        text: "exact draft text\nwith lines".into(),
        files: vec![StoredFileReference::from_upload(&file)],
        reply_quote: Some(json!({"id":"entry-7","text":"quoted excerpt","author":"Ada"})),
    };
    let mut store = Store::load_from(&path).unwrap();
    store.set_bot_draft("bot-a", draft.clone()).unwrap();
    store
        .set_thread_draft("bot-a", "task-a", "thread-a", draft.clone())
        .unwrap();

    let restored = Store::load_from(&path).unwrap();
    assert_eq!(restored.bot_draft("bot-a"), draft);
    assert_eq!(restored.thread_draft("bot-a", "task-a", "thread-a"), draft);
    let encoded = fs::read_to_string(&path).unwrap();
    assert!(!encoded.contains("content is not copied"));
    assert_eq!(
        validate_files_for_dispatch(&restored.bot_draft("bot-a").files).unwrap(),
        vec![file]
    );
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn complete_drafts_are_isolated_by_bot_task_and_thread_identity() {
    let path = test_path("draft-isolation");
    let bot_draft = Draft {
        text: "bot".into(),
        reply_quote: Some(json!({"id":"bot-entry"})),
        ..Draft::default()
    };
    let thread_draft = Draft {
        text: "thread".into(),
        reply_quote: Some(json!({"id":"thread-entry"})),
        ..Draft::default()
    };
    let mut store = Store::load_from(&path).unwrap();
    store.set_bot_draft("bot-a", bot_draft.clone()).unwrap();
    store
        .set_thread_draft("bot-a", "task-a", "thread-a", thread_draft.clone())
        .unwrap();

    let restored = Store::load_from(&path).unwrap();
    assert_eq!(restored.bot_draft("bot-a"), bot_draft);
    assert_eq!(restored.bot_draft("bot-b"), Draft::default());
    assert_eq!(
        restored.thread_draft("bot-a", "task-a", "thread-a"),
        thread_draft
    );
    assert_eq!(
        restored.thread_draft("bot-a", "task-b", "thread-a"),
        Draft::default()
    );
    assert_eq!(
        restored.thread_draft("bot-b", "task-a", "thread-a"),
        Draft::default()
    );
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn legacy_v1_text_entries_load_and_migrate_to_v2_on_write() {
    let path = test_path("migration");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        br#"{"version":1,"drafts":[["bot:\"legacy-bot\"","preserved legacy text"]]}"#,
    )
    .unwrap();
    let mut store = Store::load_from(&path).unwrap();
    assert_eq!(store.bot_text("legacy-bot"), "preserved legacy text");
    store.set_bot_text("new-bot", "new text".into()).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap()["version"],
        2
    );
    let restored = Store::load_from(&path).unwrap();
    assert_eq!(restored.bot_text("legacy-bot"), "preserved legacy text");
    assert_eq!(restored.bot_text("new-bot"), "new text");
    fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn attachment_validation_rejects_missing_oversized_and_unreadable_files() {
    let reference = StoredFileReference {
        name: "attachment.bin".into(),
        path: PathBuf::from("opaque-test-path"),
        size: 7,
        modified_nanos: None,
    };
    let missing = validate_file_references_with(std::slice::from_ref(&reference), |_| {
        Err("No such file".into())
    });
    assert!(missing.unwrap_err().contains("No such file"));
    let unreadable = validate_file_references_with(std::slice::from_ref(&reference), |_| {
        Err("Permission denied".into())
    });
    assert!(unreadable.unwrap_err().contains("Permission denied"));
    let oversized = validate_file_references_with(std::slice::from_ref(&reference), |_| {
        Ok(FileInfo {
            size: MAX_ATTACHMENT_BYTES + 1,
            modified_nanos: None,
        })
    });
    assert!(oversized.unwrap_err().contains("100 MiB"));
}

#[test]
fn attachment_validation_rejects_changed_file_metadata() {
    let reference = StoredFileReference {
        name: "attachment.bin".into(),
        path: PathBuf::from("opaque-test-path"),
        size: 7,
        modified_nanos: Some(10),
    };
    let changed = validate_file_references_with(std::slice::from_ref(&reference), |_| {
        Ok(FileInfo {
            size: 7,
            modified_nanos: Some(11),
        })
    });
    assert!(changed.unwrap_err().contains("已更改"));
}
