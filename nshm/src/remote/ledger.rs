use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const LIMIT: usize = 32;
const BYTE_LIMIT: u64 = 128 * 1024;
const MAX_REVISION: u64 = (1_u64 << 53) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    BeginSignIn,
    FinishSignIn,
    CancelSignIn,
    SignOut,
    DeleteAccount,
    SetCloud,
    SetRelay,
    SetApproval,
    SetAssistants,
    JoinAccount,
    LeaveAccount,
    RemoveAccountComputer,
    PairingOffer,
    ClearPairingOffer,
    DecidePairing,
    DecideAccess,
    RevokeDevice,
    SshSave,
    SshRemove,
    SshConnect,
    SshDisconnect,
    SshTrustHostKey,
    SshInstall,
    SshConfigAccess,
    CloudSaveKey,
    CloudRemoveKey,
    CloudCreate,
    CloudRename,
    CloudDeleteSnapshots,
    CloudDelete,
}

impl Action {
    fn changes_identity(self) -> bool {
        matches!(
            self,
            Self::FinishSignIn | Self::SignOut | Self::DeleteAccount
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Queued,
    Dispatched,
    Succeeded,
    Failed,
    NotSent,
    Unknown,
}

impl Outcome {
    fn locked(self) -> bool {
        matches!(self, Self::Queued | Self::Dispatched | Self::Unknown)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Receipt {
    pub id: String,
    pub scope: String,
    pub action: Action,
    pub outcome: Outcome,
    pub next_scope: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Stored {
    version: u32,
    scope: String,
    revision: u64,
    sealed: bool,
    #[serde(deserialize_with = "unique_receipts")]
    receipts: BTreeMap<String, Receipt>,
}

fn unique_receipts<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, Receipt>, D::Error> {
    struct Unique;
    impl<'de> serde::de::Visitor<'de> for Unique {
        type Value = BTreeMap<String, Receipt>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("unique remote receipt IDs")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut receipts = BTreeMap::new();
            while let Some((id, receipt)) = map.next_entry::<String, Receipt>()? {
                if receipts.insert(id, receipt).is_some() {
                    return Err(serde::de::Error::custom("duplicate remote receipt ID"));
                }
            }
            Ok(receipts)
        }
    }
    deserializer.deserialize_map(Unique)
}

pub struct Ledger {
    path: PathBuf,
    _lease: File,
    stored: Stored,
    poisoned: bool,
}

fn uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok()
}

fn checked_file(path: &Path) -> Result<Option<File>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => bail!("Remote ledger metadata unavailable"),
    };
    ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "Remote ledger must be a regular file"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        ensure!(
            metadata.permissions().mode() & 0o077 == 0 && metadata.nlink() == 1,
            "Remote ledger file permissions or links are unsafe"
        );
    }
    let file = File::open(path).map_err(|_| anyhow::anyhow!("Remote ledger unavailable"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = file.metadata()?;
        ensure!(
            opened.dev() == metadata.dev() && opened.ino() == metadata.ino(),
            "Remote ledger changed while opening"
        );
    }
    Ok(Some(file))
}

fn validate(stored: &Stored) -> Result<()> {
    ensure!(
        stored.version == 1
            && uuid(&stored.scope)
            && stored.revision <= MAX_REVISION
            && stored.receipts.len() <= LIMIT,
        "Remote ledger schema or budget invalid"
    );
    for (id, receipt) in &stored.receipts {
        ensure!(
            uuid(id)
                && *id == receipt.id
                && uuid(&receipt.scope)
                && receipt
                    .next_scope
                    .as_ref()
                    .is_none_or(|scope| uuid(scope) && scope != &receipt.scope),
            "Remote receipt identity invalid"
        );
        ensure!(
            receipt.next_scope.is_none()
                || receipt.action.changes_identity() && receipt.outcome == Outcome::Succeeded,
            "Remote receipt identity transition invalid"
        );
    }
    Ok(())
}

fn replace(path: &Path, stored: &Stored) -> Result<()> {
    validate(stored)?;
    let bytes = serde_json::to_vec(stored)?;
    ensure!(
        bytes.len() as u64 <= BYTE_LIMIT,
        "Remote ledger exceeds storage budget"
    );
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Remote ledger directory absent"))?;
    let temporary = parent.join(format!(".remote-ledger-{}.tmp", uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| -> Result<()> {
        let mut file = options.open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
        .map_err(|_| anyhow::anyhow!("Remote ledger commit failed; no new operation may dispatch"))
}

impl Ledger {
    pub fn open(directory: PathBuf) -> Result<Self> {
        ensure!(
            directory.is_absolute(),
            "Remote ledger needs a native absolute state directory"
        );
        let canonical = directory
            .canonicalize()
            .map_err(|_| anyhow::anyhow!("Remote state directory unavailable"))?;
        ensure!(
            canonical == directory && fs::symlink_metadata(&directory)?.is_dir(),
            "Remote state directory must be canonical and not a link"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                fs::metadata(&directory)?.permissions().mode() & 0o077 == 0,
                "Remote state directory must be private"
            );
        }
        let lock_path = directory.join("remote-ledger.lock");
        if fs::symlink_metadata(&lock_path).is_ok() {
            checked_file(&lock_path)?;
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lease = options
            .open(&lock_path)
            .map_err(|_| anyhow::anyhow!("Remote ledger lease unavailable"))?;
        lease
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Another native Remote owner holds this ledger"))?;
        let path = directory.join("remote-ledger.json");
        let mut stored = if let Some(file) = checked_file(&path)? {
            let mut bytes = Vec::new();
            file.take(BYTE_LIMIT + 1).read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() as u64 <= BYTE_LIMIT,
                "Remote ledger exceeds storage budget"
            );
            let stored: Stored = serde_json::from_slice(&bytes)
                .map_err(|_| anyhow::anyhow!("Remote ledger invalid; original preserved"))?;
            validate(&stored)?;
            stored
        } else {
            Stored {
                version: 1,
                scope: uuid::Uuid::new_v4().to_string(),
                revision: 0,
                sealed: false,
                receipts: BTreeMap::new(),
            }
        };
        for receipt in stored.receipts.values_mut() {
            receipt.outcome = match receipt.outcome {
                Outcome::Queued => Outcome::NotSent,
                Outcome::Dispatched => Outcome::Unknown,
                other => other,
            };
        }
        stored.scope = uuid::Uuid::new_v4().to_string();
        stored.revision = 0;
        stored.sealed = false;
        replace(&path, &stored)?;
        Ok(Self {
            path,
            _lease: lease,
            stored,
            poisoned: false,
        })
    }

    pub fn scope(&self) -> &str {
        &self.stored.scope
    }
    pub fn revision(&self) -> u64 {
        self.stored.revision
    }
    pub fn sealed(&self) -> bool {
        self.stored.sealed || self.poisoned
    }
    pub fn admission_locked(&self) -> bool {
        self.sealed()
            || self
                .stored
                .receipts
                .values()
                .any(|receipt| receipt.outcome.locked())
    }
    pub fn retained(&self) -> Vec<Receipt> {
        self.stored.receipts.values().cloned().collect()
    }
    pub fn receipt(&self, id: &str, original_scope: &str) -> Option<Receipt> {
        self.stored
            .receipts
            .get(id)
            .filter(|receipt| receipt.scope == original_scope)
            .cloned()
    }

    fn commit(&mut self, mut next: Stored) -> Result<()> {
        ensure!(
            !self.poisoned,
            "Remote ledger is unavailable until reopened"
        );
        next.revision = next
            .revision
            .checked_add(1)
            .filter(|revision| *revision <= MAX_REVISION)
            .ok_or_else(|| anyhow::anyhow!("Remote revision exhausted"))?;
        if let Err(error) = replace(&self.path, &next) {
            self.poisoned = true;
            return Err(error);
        }
        self.stored = next;
        Ok(())
    }

    pub fn admit(&mut self, expected_scope: &str, action: Action) -> Result<Receipt> {
        self.admit_request(expected_scope, uuid::Uuid::new_v4().to_string(), action)
    }

    pub fn admit_request(
        &mut self,
        expected_scope: &str,
        id: String,
        action: Action,
    ) -> Result<Receipt> {
        ensure!(
            uuid(&id) && !self.stored.receipts.contains_key(&id),
            "Remote request ID invalid or reused"
        );
        ensure!(
            !self.sealed() && expected_scope == self.scope(),
            "Remote identity unavailable or changed"
        );
        ensure!(
            self.stored.receipts.len() < LIMIT,
            "Remote durable receipt capacity reached"
        );
        ensure!(
            !self
                .stored
                .receipts
                .values()
                .any(|receipt| receipt.outcome.locked()),
            "Remote has a pending or Unknown operation; no automatic retry"
        );
        let receipt = Receipt {
            id,
            scope: expected_scope.into(),
            action,
            outcome: Outcome::Queued,
            next_scope: None,
        };
        let mut next = self.stored.clone();
        next.receipts.insert(receipt.id.clone(), receipt.clone());
        self.commit(next)?;
        Ok(receipt)
    }

    pub fn dispatch(&mut self, id: &str, expected_scope: &str) -> Result<()> {
        ensure!(
            !self.sealed() && expected_scope == self.scope(),
            "Remote identity unavailable or changed"
        );
        let mut next = self.stored.clone();
        let receipt = next
            .receipts
            .get_mut(id)
            .filter(|receipt| receipt.scope == expected_scope && receipt.outcome == Outcome::Queued)
            .ok_or_else(|| anyhow::anyhow!("Remote request is no longer queued"))?;
        receipt.outcome = Outcome::Dispatched;
        next.sealed = receipt.action.changes_identity();
        self.commit(next)
    }

    pub fn complete(
        &mut self,
        id: &str,
        original_scope: &str,
        outcome: Outcome,
    ) -> Result<Receipt> {
        self.complete_checked(id, original_scope, outcome, None)
    }

    pub fn complete_identity(
        &mut self,
        id: &str,
        original_scope: &str,
        changed: bool,
    ) -> Result<Receipt> {
        self.complete_checked(id, original_scope, Outcome::Succeeded, Some(changed))
    }

    fn complete_checked(
        &mut self,
        id: &str,
        original_scope: &str,
        outcome: Outcome,
        identity_changed: Option<bool>,
    ) -> Result<Receipt> {
        ensure!(
            !matches!(outcome, Outcome::Queued | Outcome::Dispatched),
            "Remote completion must be terminal or Unknown"
        );
        let mut next = self.stored.clone();
        let receipt = next
            .receipts
            .get_mut(id)
            .filter(|receipt| receipt.scope == original_scope)
            .ok_or_else(|| anyhow::anyhow!("Remote receipt identity mismatch"))?;
        ensure!(
            matches!(receipt.outcome, Outcome::Queued | Outcome::Dispatched),
            "Remote receipt already final or requires explicit reconciliation"
        );
        ensure!(
            receipt.outcome != Outcome::Queued || outcome == Outcome::NotSent,
            "Undispatched Remote operation cannot claim a remote result"
        );
        ensure!(
            identity_changed.is_none() || receipt.action.changes_identity(),
            "Only account identity operations may report an identity effect"
        );
        ensure!(
            !(receipt.action.changes_identity() && outcome == Outcome::Succeeded)
                || identity_changed.is_some(),
            "Verified account completion must state whether identity actually changed"
        );
        receipt.outcome = outcome;
        if receipt.action.changes_identity() {
            if identity_changed == Some(true) {
                ensure!(
                    original_scope == next.scope,
                    "Late Remote identity result cannot replace the current scope"
                );
                next.scope = uuid::Uuid::new_v4().to_string();
                next.revision = 0;
                next.sealed = false;
                receipt.next_scope = Some(next.scope.clone());
            } else if outcome != Outcome::Unknown && original_scope == next.scope {
                next.sealed = false;
            }
        }
        let answer = receipt.clone();
        self.commit(next)?;
        Ok(answer)
    }

    pub fn acknowledge(&mut self, id: &str, original_scope: &str) -> Result<()> {
        let receipt = self
            .stored
            .receipts
            .get(id)
            .filter(|receipt| receipt.scope == original_scope)
            .ok_or_else(|| anyhow::anyhow!("Remote receipt identity mismatch"))?;
        ensure!(
            !receipt.outcome.locked(),
            "Pending and Unknown Remote receipts cannot be acknowledged"
        );
        let mut next = self.stored.clone();
        next.receipts.remove(id);
        self.commit(next)
    }

    pub fn close(&mut self) -> Result<()> {
        let mut next = self.stored.clone();
        for receipt in next.receipts.values_mut() {
            receipt.outcome = match receipt.outcome {
                Outcome::Queued => Outcome::NotSent,
                Outcome::Dispatched => Outcome::Unknown,
                other => other,
            };
        }
        next.sealed = true;
        self.commit(next)
    }

    pub fn rotate_scope(&mut self) -> Result<()> {
        let mut next = self.stored.clone();
        next.scope = uuid::Uuid::new_v4().to_string();
        next.revision = 0;
        self.commit(next)
    }
}

#[cfg(test)]
mod tests;
