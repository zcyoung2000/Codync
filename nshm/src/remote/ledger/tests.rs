use super::*;

fn directory() -> (tempfile::TempDir, PathBuf) {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().canonicalize().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    }
    (temporary, root)
}

#[test]
fn lease_is_exclusive_and_replacement_rotates_scope_without_read_pulses() {
    let (_temporary, root) = directory();
    let ledger = Ledger::open(root.clone()).unwrap();
    let scope = ledger.scope().to_owned();
    let revision = ledger.revision();
    assert!(uuid(&scope));
    assert!(ledger.receipt("missing", &scope).is_none());
    assert_eq!(ledger.revision(), revision);
    assert!(Ledger::open(root.clone()).is_err());
    drop(ledger);
    let replacement = Ledger::open(root).unwrap();
    assert_ne!(replacement.scope(), scope);
    assert!(!replacement.sealed());
}

#[test]
fn restart_proves_queued_not_sent_and_never_replays_a_dispatched_operation() {
    let (_temporary, root) = directory();
    let mut ledger = Ledger::open(root.clone()).unwrap();
    let scope = ledger.scope().to_owned();
    let queued = ledger.admit(&scope, Action::CloudCreate).unwrap();
    drop(ledger);
    let mut ledger = Ledger::open(root.clone()).unwrap();
    assert_eq!(
        ledger.receipt(&queued.id, &scope).unwrap().outcome,
        Outcome::NotSent
    );
    ledger.acknowledge(&queued.id, &scope).unwrap();
    let current = ledger.scope().to_owned();
    let dispatched = ledger.admit(&current, Action::CloudCreate).unwrap();
    ledger.dispatch(&dispatched.id, &current).unwrap();
    drop(ledger);
    let mut ledger = Ledger::open(root).unwrap();
    assert_ne!(ledger.scope(), current);
    assert_eq!(
        ledger.receipt(&dispatched.id, &current).unwrap().outcome,
        Outcome::Unknown
    );
    assert!(ledger.acknowledge(&dispatched.id, &current).is_err());
    let replacement_scope = ledger.scope().to_owned();
    assert!(
        ledger
            .admit(&replacement_scope, Action::CloudCreate)
            .is_err()
    );
    assert!(
        ledger
            .complete(&dispatched.id, &current, Outcome::Succeeded)
            .is_err()
    );
}

#[test]
fn identity_transition_seals_before_dispatch_and_receipt_belongs_to_original_scope() {
    let (_temporary, root) = directory();
    let mut ledger = Ledger::open(root).unwrap();
    let scope = ledger.scope().to_owned();
    let queued = ledger.admit(&scope, Action::FinishSignIn).unwrap();
    assert!(!ledger.sealed());
    assert!(ledger.admit(&scope, Action::SetCloud).is_err());
    ledger.dispatch(&queued.id, &scope).unwrap();
    assert!(ledger.sealed());
    let completion = ledger.complete_identity(&queued.id, &scope, true).unwrap();
    assert_eq!(completion.scope, scope);
    assert_eq!(completion.next_scope.as_deref(), Some(ledger.scope()));
    assert_ne!(ledger.scope(), scope);
    assert!(!ledger.sealed());
    assert!(ledger.receipt(&queued.id, ledger.scope()).is_none());
    assert!(ledger.admit(&scope, Action::SetCloud).is_err());
    ledger.acknowledge(&queued.id, &scope).unwrap();
}

#[test]
fn failure_does_not_claim_new_identity_and_unknown_cannot_be_acked_or_retried() {
    let (_temporary, root) = directory();
    let mut ledger = Ledger::open(root).unwrap();
    let scope = ledger.scope().to_owned();
    let refused = ledger.admit(&scope, Action::SignOut).unwrap();
    ledger.dispatch(&refused.id, &scope).unwrap();
    let result = ledger
        .complete(&refused.id, &scope, Outcome::Failed)
        .unwrap();
    assert_eq!(ledger.scope(), scope);
    assert!(result.next_scope.is_none());
    assert!(!ledger.sealed());
    ledger.acknowledge(&refused.id, &scope).unwrap();
    let uncertain = ledger.admit(&scope, Action::DeleteAccount).unwrap();
    ledger.dispatch(&uncertain.id, &scope).unwrap();
    ledger
        .complete(&uncertain.id, &scope, Outcome::Unknown)
        .unwrap();
    assert_eq!(ledger.scope(), scope);
    assert!(ledger.sealed());
    assert!(ledger.acknowledge(&uncertain.id, &scope).is_err());
    assert!(ledger.admit(&scope, Action::DeleteAccount).is_err());
}

#[test]
fn capacity_is_retained_until_exact_terminal_ack_and_close_leaves_no_pending() {
    let (_temporary, root) = directory();
    let mut ledger = Ledger::open(root).unwrap();
    let scope = ledger.scope().to_owned();
    let mut first = None;
    for _ in 0..LIMIT {
        let receipt = ledger.admit(&scope, Action::SshSave).unwrap();
        assert!(
            ledger
                .complete(&receipt.id, &scope, Outcome::Succeeded)
                .is_err()
        );
        ledger
            .complete(&receipt.id, &scope, Outcome::NotSent)
            .unwrap();
        first.get_or_insert(receipt);
    }
    assert!(ledger.admit(&scope, Action::SshSave).is_err());
    let first = first.unwrap();
    assert!(
        ledger
            .acknowledge(&first.id, &uuid::Uuid::new_v4().to_string())
            .is_err()
    );
    ledger.acknowledge(&first.id, &scope).unwrap();
    let queued = ledger.admit(&scope, Action::SshConnect).unwrap();
    ledger.close().unwrap();
    assert!(ledger.sealed());
    assert_eq!(
        ledger.receipt(&queued.id, &scope).unwrap().outcome,
        Outcome::NotSent
    );
    assert!(ledger.dispatch(&queued.id, &scope).is_err());
}

#[test]
fn corruption_or_oversize_preserves_original_and_never_creates_an_empty_success() {
    let (_temporary, root) = directory();
    let path = root.join("remote-ledger.json");
    for bytes in [b"{invalid".to_vec(), vec![b' '; BYTE_LIMIT as usize + 1]] {
        fs::write(&path, &bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert!(Ledger::open(root.clone()).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}

#[cfg(unix)]
#[test]
fn symlink_or_public_permissions_fail_closed_without_touching_referenced_data() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (_temporary, root) = directory();
    let target = root.join("outside.json");
    fs::write(&target, b"private sentinel").unwrap();
    let path = root.join("remote-ledger.json");
    symlink(&target, &path).unwrap();
    assert!(Ledger::open(root.clone()).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"private sentinel");
    fs::remove_file(&path).unwrap();
    fs::write(&path, b"private sentinel").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(Ledger::open(root).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"private sentinel");
}

#[test]
fn storage_failure_poisoning_prevents_side_effect_admission() {
    let (_temporary, root) = directory();
    let mut ledger = Ledger::open(root.clone()).unwrap();
    let scope = ledger.scope().to_owned();
    fs::remove_file(root.join("remote-ledger.json")).unwrap();
    fs::create_dir(root.join("remote-ledger.json")).unwrap();
    assert!(ledger.admit(&scope, Action::CloudCreate).is_err());
    assert!(ledger.sealed());
    assert!(ledger.admit(&scope, Action::CloudCreate).is_err());
}

#[test]
fn duplicate_id_cannot_replace_an_unknown_receipt_with_a_fake_terminal_result() {
    let (_temporary, root) = directory();
    let mut ledger = Ledger::open(root.clone()).unwrap();
    let scope = ledger.scope().to_owned();
    let receipt = ledger.admit(&scope, Action::CloudCreate).unwrap();
    ledger.dispatch(&receipt.id, &scope).unwrap();
    ledger
        .complete(&receipt.id, &scope, Outcome::Unknown)
        .unwrap();
    assert!(ledger.admission_locked());
    assert_eq!(ledger.retained().len(), 1);
    let stored = serde_json::to_string(&ledger.stored).unwrap();
    let marker = format!("\"{}\":", receipt.id);
    let replacement = format!(
        "{marker}{},",
        serde_json::to_string(&Receipt {
            outcome: Outcome::Succeeded,
            ..receipt
        })
        .unwrap()
    );
    let corrupted = stored.replacen(&marker, &format!("{replacement}{marker}"), 1);
    drop(ledger);
    fs::write(root.join("remote-ledger.json"), &corrupted).unwrap();
    assert!(Ledger::open(root.clone()).is_err());
    assert_eq!(
        fs::read_to_string(root.join("remote-ledger.json")).unwrap(),
        corrupted
    );
}

#[test]
fn verified_callback_needing_more_verification_does_not_claim_an_identity_change() {
    let (_temporary, root) = directory();
    let mut ledger = Ledger::open(root).unwrap();
    let scope = ledger.scope().to_owned();
    let receipt = ledger.admit(&scope, Action::FinishSignIn).unwrap();
    ledger.dispatch(&receipt.id, &scope).unwrap();
    assert!(
        ledger
            .complete(&receipt.id, &scope, Outcome::Succeeded)
            .is_err()
    );
    let completion = ledger
        .complete_identity(&receipt.id, &scope, false)
        .unwrap();
    assert_eq!(completion.outcome, Outcome::Succeeded);
    assert!(completion.next_scope.is_none());
    assert_eq!(ledger.scope(), scope);
    assert!(!ledger.sealed());
}
