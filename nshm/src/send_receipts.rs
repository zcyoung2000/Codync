use crate::{SendOutcome, SendReceipt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u32 = 1;
const MAX_RECEIPTS: usize = 256;
const MAX_FILE_BYTES: u64 = 256 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReceiptFile {
    version: u32,
    next_id: u64,
    receipts: Vec<StoredReceipt>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredReceipt {
    id: u64,
    bot_id: String,
    nonce: String,
    entry_id: Option<String>,
    outcome: StoredOutcome,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StoredOutcome {
    Sending,
    Sent,
    NotSent,
    Rejected,
    Unknown,
}

pub struct Store {
    path: PathBuf,
    next_id: u64,
    writable: bool,
}

impl Store {
    pub fn open(path: PathBuf) -> (Self, BTreeMap<u64, SendReceipt>, Option<String>) {
        let mut store = Self {
            path,
            next_id: 1,
            writable: true,
        };
        let parsed = match store.read() {
            Ok(Some(file)) => file,
            Ok(None) => return (store, BTreeMap::new(), None),
            Err(error) => {
                store.writable = false;
                return (store, BTreeMap::new(), Some(error));
            }
        };
        let mut receipts = BTreeMap::new();
        let mut recovered = false;
        for stored in parsed.receipts {
            let mut receipt = stored.into_receipt();
            if receipt.outcome == SendOutcome::Sending {
                receipt.outcome = SendOutcome::Unknown;
                recovered = true;
            }
            receipts.insert(receipt.id, receipt);
        }
        store.next_id = parsed.next_id;
        if recovered && let Err(error) = store.persist(&receipts) {
            store.writable = false;
            return (
                store,
                receipts,
                Some(format!("恢复未完成发送回执失败：{error}")),
            );
        }
        (store, receipts, None)
    }

    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    pub fn persist(&mut self, receipts: &BTreeMap<u64, SendReceipt>) -> Result<(), String> {
        if !self.writable {
            return Err("本地发送回执存储不可写".into());
        }
        if receipts.len() > MAX_RECEIPTS {
            return Err("本地发送回执数量超过安全上限".into());
        }
        let mut next_id = self.next_id;
        if let Some(max_id) = receipts.keys().next_back().copied() {
            let after_max = max_id
                .checked_add(1)
                .ok_or_else(|| "发送请求 ID 已耗尽".to_owned())?;
            next_id = next_id.max(after_max);
        }
        if next_id == 0 {
            return Err("发送请求 ID 无效".into());
        }
        let file = ReceiptFile {
            version: SCHEMA_VERSION,
            next_id,
            receipts: receipts.values().map(StoredReceipt::from).collect(),
        };
        let bytes = serde_json::to_vec(&file).map_err(|error| error.to_string())?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err("本地发送回执文件超过安全上限".into());
        }
        atomic_replace(&self.path, &bytes)?;
        self.next_id = next_id;
        Ok(())
    }

    fn read(&self) -> Result<Option<ReceiptFile>, String> {
        let metadata = match fs::symlink_metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("读取本地发送回执失败：{error}")),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err("本地发送回执路径不是普通文件".into());
        }
        if metadata.len() > MAX_FILE_BYTES {
            return Err("本地发送回执文件超过安全上限".into());
        }
        let mut file =
            File::open(&self.path).map_err(|error| format!("读取本地发送回执失败：{error}"))?;
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("读取本地发送回执失败：{error}"))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err("本地发送回执文件超过安全上限".into());
        }
        let parsed: ReceiptFile = serde_json::from_slice(&bytes)
            .map_err(|_| "本地发送回执格式损坏，原文件已保留".to_owned())?;
        validate(&parsed)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600))
                .map_err(|error| format!("限制本地发送回执权限失败：{error}"))?;
        }
        Ok(Some(parsed))
    }
}

pub fn storage_path() -> PathBuf {
    if let Some(root) = std::env::var_os("CODYNC_HOME") {
        return PathBuf::from(root).join("send-receipts.json");
    }
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".codync/send-receipts.json"))
        .unwrap_or_default()
}

fn validate(file: &ReceiptFile) -> Result<(), String> {
    if file.version != SCHEMA_VERSION || file.next_id == 0 || file.receipts.len() > MAX_RECEIPTS {
        return Err("本地发送回执版本或数量无效，原文件已保留".into());
    }
    let mut ids = BTreeSet::new();
    let mut nonces = BTreeSet::new();
    let mut max_id = 0;
    for receipt in &file.receipts {
        if receipt.id == 0
            || receipt.bot_id.len() > 512
            || receipt.nonce.is_empty()
            || receipt.nonce.len() > 256
            || receipt
                .entry_id
                .as_ref()
                .is_some_and(|entry_id| entry_id.is_empty() || entry_id.len() > 2048)
            || !ids.insert(receipt.id)
            || !nonces.insert((receipt.bot_id.as_str(), receipt.nonce.as_str()))
        {
            return Err("本地发送回执字段无效，原文件已保留".into());
        }
        max_id = max_id.max(receipt.id);
    }
    if max_id
        .checked_add(1)
        .is_none_or(|minimum| file.next_id < minimum)
    {
        return Err("本地发送回执请求 ID 游标无效，原文件已保留".into());
    }
    Ok(())
}

fn atomic_replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| "本地发送回执目录无效".to_owned())?;
    if !parent.exists() {
        fs::create_dir_all(parent).map_err(|error| format!("创建本地发送回执目录失败：{error}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                .map_err(|error| format!("限制本地发送回执目录权限失败：{error}"))?;
        }
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "本地发送回执文件名无效".to_owned())?;
    let temporary = parent.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options
            .open(&temporary)
            .map_err(|error| format!("创建本地发送回执临时文件失败：{error}"))?;
        file.write_all(bytes)
            .map_err(|error| format!("写入本地发送回执失败：{error}"))?;
        file.sync_all()
            .map_err(|error| format!("同步本地发送回执失败：{error}"))?;
        fs::rename(&temporary, path).map_err(|error| format!("替换本地发送回执失败：{error}"))?;
        File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| format!("同步本地发送回执目录失败：{error}"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

impl StoredReceipt {
    fn into_receipt(self) -> SendReceipt {
        SendReceipt {
            id: self.id,
            bot_id: self.bot_id,
            nonce: self.nonce,
            entry_id: self.entry_id,
            outcome: self.outcome.into(),
        }
    }
}

impl From<&SendReceipt> for StoredReceipt {
    fn from(receipt: &SendReceipt) -> Self {
        Self {
            id: receipt.id,
            bot_id: receipt.bot_id.clone(),
            nonce: receipt.nonce.clone(),
            entry_id: receipt.entry_id.clone(),
            outcome: receipt.outcome.into(),
        }
    }
}

impl From<StoredOutcome> for SendOutcome {
    fn from(outcome: StoredOutcome) -> Self {
        match outcome {
            StoredOutcome::Sending => Self::Sending,
            StoredOutcome::Sent => Self::Sent,
            StoredOutcome::NotSent => Self::NotSent,
            StoredOutcome::Rejected => Self::Rejected,
            StoredOutcome::Unknown => Self::Unknown,
        }
    }
}

impl From<SendOutcome> for StoredOutcome {
    fn from(outcome: SendOutcome) -> Self {
        match outcome {
            SendOutcome::Sending => Self::Sending,
            SendOutcome::Sent => Self::Sent,
            SendOutcome::NotSent => Self::NotSent,
            SendOutcome::Rejected => Self::Rejected,
            SendOutcome::Unknown => Self::Unknown,
        }
    }
}
