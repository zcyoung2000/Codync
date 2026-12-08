use super::*;

fn test_config(directory: &std::path::Path) -> Config {
    Config {
        base_url: "https://not-a-host.invalid".into(),
        port: 0,
        host_bin: "unused-test-host".into(),
        token_path: directory.join("missing-token"),
    }
}

fn receipt(id: u64, bot_id: &str, nonce: &str, outcome: SendOutcome) -> SendReceipt {
    SendReceipt {
        id,
        bot_id: bot_id.into(),
        nonce: nonce.into(),
        entry_id: None,
        outcome,
    }
}

fn user_entry(id: &str, bot_id: &str, nonce: &str) -> Message {
    Message {
        id: id.into(),
        bot_id: bot_id.into(),
        seq: 1,
        rev: None,
        kind: "user".into(),
        text: "memory-only caller content".into(),
        status: "sent".into(),
        data: json!({"clientNonce":nonce, "text":"must not be persisted"}),
    }
}

fn wait_for_receipt(runtime: &Runtime, id: u64, outcome: SendOutcome) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if runtime
            .snapshot()
            .send_receipts
            .get(&id)
            .is_some_and(|receipt| receipt.outcome == outcome)
        {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("send receipt {id} did not reach {outcome:?}");
}

#[test]
fn runtime_recovers_sending_as_unknown_and_never_reuses_receipt_ids() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("send-receipts.json");
    let (mut store, _, _) = send_receipts::Store::open(path.clone());
    let mut records = BTreeMap::new();
    records.insert(
        41,
        receipt(41, "prior-bot", "nsh-prior-nonce", SendOutcome::Sending),
    );
    store.persist(&records).unwrap();
    drop(store);

    let runtime = Runtime::start_with_config(test_config(directory.path()), path.clone());
    assert_eq!(
        runtime.snapshot().send_receipts[&41].outcome,
        SendOutcome::Unknown
    );
    let (recovered_store, recovered, recovery_error) = send_receipts::Store::open(path.clone());
    assert!(recovery_error.is_none());
    assert_eq!(recovered[&41].outcome, SendOutcome::Unknown);
    assert_eq!(recovered_store.next_id(), 42);

    runtime.0.state.lock().unwrap().selected_bot = Some("new-bot".into());
    let id = runtime.send("not sent without a token".into());
    assert_eq!(id, 42);
    wait_for_receipt(&runtime, id, SendOutcome::NotSent);
    drop(runtime);

    let restarted = Runtime::start_with_config(test_config(directory.path()), path.clone());
    assert_eq!(
        restarted.snapshot().send_receipts[&41].outcome,
        SendOutcome::Unknown
    );
    assert_eq!(
        restarted.snapshot().send_receipts[&42].outcome,
        SendOutcome::NotSent
    );
    restarted.0.state.lock().unwrap().selected_bot = Some("new-bot".into());
    let next_id = restarted.send("also not sent".into());
    assert_eq!(next_id, 43);
    wait_for_receipt(&restarted, next_id, SendOutcome::NotSent);
}

#[test]
fn explicit_history_confirmation_requires_exact_bot_nonce_and_entry() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("send-receipts.json");
    let (mut store, _, _) = send_receipts::Store::open(path.clone());
    let mut records = BTreeMap::new();
    records.insert(7, receipt(7, "bot-a", "nonce-a", SendOutcome::Unknown));
    records.insert(8, receipt(8, "bot-a", "nonce-b", SendOutcome::Unknown));
    store.persist(&records).unwrap();

    let runtime = Runtime::start_with_config(test_config(directory.path()), path.clone());
    {
        let mut current = runtime.0.state.lock().unwrap();
        current.send_result_id = 8;
        current.response_state = "unknown".into();
        current.response_bot_id = Some("bot-a".into());
        current
            .messages
            .push(user_entry("entry-a", "bot-a", "nonce-a"));
        current
            .messages
            .push(user_entry("same-nonce-other-bot", "bot-b", "nonce-a"));
        current
            .messages
            .push(user_entry("entry-b", "bot-a", "nonce-b"));
    }

    assert!(!runtime.confirm_unknown_send(7, "bot-b", "same-nonce-other-bot"));
    assert!(!runtime.confirm_unknown_send(7, "bot-a", "entry-b"));
    assert!(!runtime.confirm_unknown_send(7, "bot-a", "missing-entry"));
    assert!(runtime.confirm_unknown_send(7, "bot-a", "entry-a"));

    let current = runtime.snapshot();
    assert_eq!(current.send_receipts[&7].outcome, SendOutcome::Sent);
    assert_eq!(
        current.send_receipts[&7].entry_id.as_deref(),
        Some("entry-a")
    );
    assert_eq!(current.send_receipts[&8].outcome, SendOutcome::Unknown);
    assert_eq!(current.response_state, "unknown");
    drop(current);

    let (_, persisted, error) = send_receipts::Store::open(path);
    assert!(error.is_none());
    assert_eq!(persisted[&7].outcome, SendOutcome::Sent);
    assert_eq!(persisted[&7].entry_id.as_deref(), Some("entry-a"));
    assert_eq!(persisted[&8].outcome, SendOutcome::Unknown);
}

#[test]
fn definite_not_sent_and_rejected_receipts_never_become_unknown_matches() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("send-receipts.json");
    let (mut store, _, _) = send_receipts::Store::open(path.clone());
    let mut records = BTreeMap::new();
    records.insert(
        9,
        receipt(9, "bot-a", "nonce-not-sent", SendOutcome::NotSent),
    );
    records.insert(
        10,
        receipt(10, "bot-a", "nonce-rejected", SendOutcome::Rejected),
    );
    store.persist(&records).unwrap();

    let runtime = Runtime::start_with_config(test_config(directory.path()), path.clone());
    {
        let mut current = runtime.0.state.lock().unwrap();
        current
            .messages
            .push(user_entry("not-sent-entry", "bot-a", "nonce-not-sent"));
        current
            .messages
            .push(user_entry("rejected-entry", "bot-a", "nonce-rejected"));
    }
    assert!(!runtime.confirm_unknown_send(9, "bot-a", "not-sent-entry"));
    assert!(!runtime.confirm_unknown_send(10, "bot-a", "rejected-entry"));
    assert_eq!(
        runtime.snapshot().send_receipts[&9].outcome,
        SendOutcome::NotSent
    );
    assert_eq!(
        runtime.snapshot().send_receipts[&10].outcome,
        SendOutcome::Rejected
    );
    drop(runtime);

    let (_, persisted, error) = send_receipts::Store::open(path);
    assert!(error.is_none());
    assert_eq!(persisted[&9].outcome, SendOutcome::NotSent);
    assert_eq!(persisted[&10].outcome, SendOutcome::Rejected);
}

#[test]
fn receipt_file_is_private_and_corrupt_data_is_preserved() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("send-receipts.json");
    let (mut store, _, _) = send_receipts::Store::open(path.clone());
    let mut records = BTreeMap::new();
    records.insert(1, receipt(1, "bot", "nonce", SendOutcome::Unknown));
    store.persist(&records).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let bytes = std::fs::read(&path).unwrap();
    let serialized = String::from_utf8(bytes.clone()).unwrap();
    assert!(!serialized.contains("must not be persisted"));
    assert!(!serialized.contains("memory-only caller content"));

    std::fs::write(&path, b"{corrupt").unwrap();
    let (mut read_only_store, receipts, error) = send_receipts::Store::open(path.clone());
    assert!(receipts.is_empty());
    assert!(error.is_some());
    assert!(read_only_store.persist(&BTreeMap::new()).is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"{corrupt");
}
