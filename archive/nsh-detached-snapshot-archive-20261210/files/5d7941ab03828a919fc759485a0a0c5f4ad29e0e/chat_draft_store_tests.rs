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
