use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

const FORMAT_VERSION: u64 = 2;
const LEGACY_FORMAT_VERSION: u64 = 1;
const MAX_ENTRIES: usize = 256;
const MAX_KEY_BYTES: usize = 4096;
const MAX_TEXT_BYTES: usize = 128 * 1024;
const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
const MAX_ATTACHMENTS: usize = 32;
const MAX_ATTACHMENT_NAME_BYTES: usize = 1024;
const MAX_ATTACHMENT_PATH_BYTES: usize = 4096;
const MAX_ATTACHMENT_BYTES: u64 = 100 * 1024 * 1024;
const MAX_QUOTE_BYTES: usize = 64 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub text: String,
    pub files: Vec<StoredFileReference>,
    pub reply_quote: Option<Value>,
}

impl Draft {
    pub fn from_composer(
        previous: &Self,
        text: String,
        uploads: &[codync_nshm::UploadFile],
        reply_quote: Option<Value>,
    ) -> Self {
        let files = uploads
            .iter()
            .map(|upload| {
                previous
                    .files
                    .iter()
                    .find(|file| {
                        file.name == upload.name
                            && file.path == upload.path
                            && file.size == upload.size
                    })
                    .cloned()
                    .unwrap_or_else(|| StoredFileReference::from_upload(upload))
            })
            .collect();
        Self {
            text,
            files,
            reply_quote,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFileReference {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    modified_nanos: Option<u64>,
}

impl StoredFileReference {
    pub fn from_upload(file: &codync_nshm::UploadFile) -> Self {
        let modified_nanos = fs::metadata(&file.path)
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
            .and_then(|duration| u64::try_from(duration.as_nanos()).ok());
        Self {
            name: file.name.clone(),
            path: file.path.clone(),
            size: file.size,
            modified_nanos,
        }
    }

    pub fn unverified_upload_reference(&self) -> codync_nshm::UploadFile {
        codync_nshm::UploadFile {
            name: self.name.clone(),
            path: self.path.clone(),
            size: self.size,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileInfo {
    size: u64,
    modified_nanos: Option<u64>,
}

fn file_info(path: &Path) -> Result<FileInfo, String> {
    let link_metadata =
        fs::symlink_metadata(path).map_err(|error| format!("无法读取附件路径：{error}"))?;
    if link_metadata.file_type().is_symlink() || !link_metadata.is_file() {
        return Err("附件路径不再指向普通文件。".into());
    }
    let file = File::open(path).map_err(|error| format!("无法读取附件：{error}"))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("无法检查附件：{error}"))?;
    let modified_nanos = metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .and_then(|duration| u64::try_from(duration.as_nanos()).ok());
    Ok(FileInfo {
        size: metadata.len(),
        modified_nanos,
    })
}

fn validate_file_references_with(
    files: &[StoredFileReference],
    mut inspect: impl FnMut(&Path) -> Result<FileInfo, String>,
) -> Result<Vec<codync_nshm::UploadFile>, String> {
    if files.len() > MAX_ATTACHMENTS {
        return Err(format!("草稿附件超过 {MAX_ATTACHMENTS} 个限制。"));
    }
    files
        .iter()
        .map(|file| {
            if file.name.is_empty()
                || file.name.len() > MAX_ATTACHMENT_NAME_BYTES
                || file.path.as_os_str().len() > MAX_ATTACHMENT_PATH_BYTES
            {
                return Err("草稿附件名称或路径超过安全限制。".into());
            }
            let info = inspect(&file.path).map_err(|error| format!("{}：{error}", file.name))?;
            if info.size > MAX_ATTACHMENT_BYTES {
                return Err(format!("{} 超过 100 MiB 限制。", file.name));
            }
            if info.size != file.size
                || (file.modified_nanos.is_some() && info.modified_nanos != file.modified_nanos)
            {
                return Err(format!(
                    "{} 自保存草稿后已更改，请重新添加附件。",
                    file.name
                ));
            }
            Ok(codync_nshm::UploadFile {
                name: file.name.clone(),
                path: file.path.clone(),
                size: info.size,
            })
        })
        .collect()
}

pub fn validate_files_for_dispatch(
    files: &[StoredFileReference],
) -> Result<Vec<codync_nshm::UploadFile>, String> {
    validate_file_references_with(files, file_info)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Bot(String),
    Thread {
        bot_id: String,
        task_id: String,
        thread_id: String,
    },
}

impl Target {
    fn key(&self) -> String {
        match self {
            Self::Bot(bot_id) => format!("bot:{}", serde_json::to_string(bot_id).unwrap()),
            Self::Thread {
                bot_id,
                task_id,
                thread_id,
            } => format!(
                "thread:{}",
                serde_json::to_string(&[bot_id, task_id, thread_id]).unwrap()
            ),
        }
    }

    fn validate(&self) -> Result<String, String> {
        let key = self.key();
        if key.len() > MAX_KEY_BYTES || key.trim().is_empty() {
            return Err("草稿目标标识无效，当前内容只保留在窗口内。".into());
        }
        Ok(key)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    path: Option<PathBuf>,
    drafts: BTreeMap<String, Draft>,
    writable: bool,
}

impl Store {
    pub fn load_default() -> (Self, Option<String>) {
        let Some(path) = default_path() else {
            return (
                Self::default(),
                Some("找不到本机草稿目录；草稿只会保留到关闭应用。".into()),
            );
        };
        Self::load_or_readonly(&path)
    }

    fn load_or_readonly(path: &Path) -> (Self, Option<String>) {
        match Self::load_from(path) {
            Ok(store) => (store, None),
            Err(error) => (
                Self {
                    path: Some(path.to_path_buf()),
                    drafts: BTreeMap::new(),
                    writable: false,
                },
                Some(error),
            ),
        }
    }

    pub fn load_from(path: &Path) -> Result<Self, String> {
        let mut store = Self {
            path: Some(path.to_path_buf()),
            drafts: BTreeMap::new(),
            writable: true,
        };
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(store),
            Err(error) => return Err(format!("无法读取本机草稿，原输入仍在窗口内：{error}")),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err("本机草稿文件类型无效；原输入未删除，请检查草稿目录。".into());
        }
        if metadata.len() > MAX_FILE_BYTES as u64 {
            return Err("本机草稿文件超过安全大小限制；原输入未删除。".into());
        }
        let raw = fs::read(path)
            .map_err(|error| format!("无法读取本机草稿，原输入仍在窗口内：{error}"))?;
        let value: Value = serde_json::from_slice(&raw)
            .map_err(|_| "本机草稿格式无法识别；原文件已保留，当前可继续输入。".to_owned())?;
        let version = value["version"].as_u64();
        if version != Some(FORMAT_VERSION) && version != Some(LEGACY_FORMAT_VERSION) {
            return Err("本机草稿版本不受支持；原文件已保留，当前可继续输入。".into());
        }
        let rows = value["drafts"]
            .as_array()
            .ok_or_else(|| "本机草稿内容无效；原文件已保留，当前可继续输入。".to_owned())?;
        if rows.len() > MAX_ENTRIES {
            return Err("本机草稿数量超过安全限制；原文件已保留。".into());
        }
        let mut total_text_bytes = 0usize;
        for row in rows {
            let Some(values) = row.as_array().filter(|values| values.len() == 2) else {
                return Err("本机草稿条目无效；原文件已保留。".into());
            };
            let Some(key) = values[0].as_str() else {
                return Err("本机草稿条目无效；原文件已保留。".into());
            };
            if key.is_empty() || key.len() > MAX_KEY_BYTES {
                return Err("本机草稿条目超过安全限制；原文件已保留。".into());
            }
            let draft = match version {
                Some(LEGACY_FORMAT_VERSION) => {
                    let Some(text) = values[1].as_str() else {
                        return Err("本机草稿条目无效；原文件已保留。".into());
                    };
                    if text.len() > MAX_TEXT_BYTES {
                        return Err("本机草稿条目超过安全限制；原文件已保留。".into());
                    }
                    Draft {
                        text: text.to_owned(),
                        ..Draft::default()
                    }
                }
                Some(FORMAT_VERSION) => decode_draft(&values[1])?,
                _ => unreachable!(),
            };
            total_text_bytes = total_text_bytes.saturating_add(draft.text.len());
            if total_text_bytes > MAX_FILE_BYTES || store.drafts.contains_key(key) {
                return Err("本机草稿大小或目标不符合限制；原文件已保留。".into());
            }
            store.drafts.insert(key.to_owned(), draft);
        }
        Ok(store)
    }

    #[cfg(test)]
    pub fn bot_text(&self, bot_id: &str) -> String {
        self.get(&Target::Bot(bot_id.to_owned())).text
    }

    #[cfg(test)]
    pub fn thread_text(&self, bot_id: &str, task_id: &str, thread_id: &str) -> String {
        self.get(&Target::Thread {
            bot_id: bot_id.to_owned(),
            task_id: task_id.to_owned(),
            thread_id: thread_id.to_owned(),
        })
        .text
    }

    pub fn bot_draft(&self, bot_id: &str) -> Draft {
        self.get(&Target::Bot(bot_id.to_owned()))
    }

    pub fn thread_draft(&self, bot_id: &str, task_id: &str, thread_id: &str) -> Draft {
        self.get(&Target::Thread {
            bot_id: bot_id.to_owned(),
            task_id: task_id.to_owned(),
            thread_id: thread_id.to_owned(),
        })
    }

    pub fn set_bot_text(&mut self, bot_id: &str, text: String) -> Result<(), String> {
        let mut draft = self.bot_draft(bot_id);
        draft.text = text;
        self.set(Target::Bot(bot_id.to_owned()), draft)
    }

    pub fn set_thread_text(
        &mut self,
        bot_id: &str,
        task_id: &str,
        thread_id: &str,
        text: String,
    ) -> Result<(), String> {
        let mut draft = self.thread_draft(bot_id, task_id, thread_id);
        draft.text = text;
        self.set(
            Target::Thread {
                bot_id: bot_id.to_owned(),
                task_id: task_id.to_owned(),
                thread_id: thread_id.to_owned(),
            },
            draft,
        )
    }

    pub fn set_bot_draft(&mut self, bot_id: &str, draft: Draft) -> Result<(), String> {
        self.set(Target::Bot(bot_id.to_owned()), draft)
    }

    pub fn set_thread_draft(
        &mut self,
        bot_id: &str,
        task_id: &str,
        thread_id: &str,
        draft: Draft,
    ) -> Result<(), String> {
        self.set(
            Target::Thread {
                bot_id: bot_id.to_owned(),
                task_id: task_id.to_owned(),
                thread_id: thread_id.to_owned(),
            },
            draft,
        )
    }

    fn get(&self, target: &Target) -> Draft {
        target
            .validate()
            .ok()
            .and_then(|key| self.drafts.get(&key).cloned())
            .unwrap_or_default()
    }

    fn set(&mut self, target: Target, draft: Draft) -> Result<(), String> {
        let key = target.validate()?;
        if draft.text.len() > MAX_TEXT_BYTES {
            return Err("草稿超过 128 KiB 保存限制；当前输入仍在窗口内。".into());
        }
        validate_draft(&draft)?;
        if self.drafts.get(&key) == Some(&draft)
            || (!self.drafts.contains_key(&key) && draft == Draft::default())
        {
            return Ok(());
        }
        if !self.writable {
            return Err("本机草稿文件未能安全读取；原文件已保留，本次不会覆盖。".into());
        }
        let previous = self.drafts.remove(&key);
        if draft != Draft::default() {
            self.drafts.insert(key.clone(), draft);
        }
        if self.drafts.len() > MAX_ENTRIES || self.encoded()?.len() > MAX_FILE_BYTES {
            self.drafts.remove(&key);
            if let Some(previous) = previous {
                self.drafts.insert(key, previous);
            }
            return Err("本机草稿总量超过安全限制；当前输入仍在窗口内。".into());
        }
        if let Err(error) = self.save() {
            self.drafts.remove(&key);
            if let Some(previous) = previous {
                self.drafts.insert(key, previous);
            }
            return Err(format!("草稿仍在窗口内，但未能保存到本机：{error}"));
        }
        Ok(())
    }

    fn encoded(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&json!({
            "version": FORMAT_VERSION,
            "drafts": self.drafts.iter().map(|(key, draft)| json!([key, encode_draft(draft)])).collect::<Vec<_>>(),
        }))
        .map_err(|error| format!("无法编码本机草稿：{error}"))
    }

    fn save(&self) -> Result<(), String> {
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| "本机草稿目录不可用".to_owned())?;
        let parent = path.parent().ok_or_else(|| "本机草稿路径无效".to_owned())?;
        fs::create_dir_all(parent).map_err(|error| format!("无法创建本机草稿目录：{error}"))?;
        let bytes = self.encoded()?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err("本机草稿文件超过安全大小限制".into());
        }
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!(
            ".nsh-chat-drafts-{}-{sequence}.tmp",
            std::process::id()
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
                .open(&temp)
                .map_err(|error| format!("无法创建本机草稿临时文件：{error}"))?;
            file.write_all(&bytes)
                .map_err(|error| format!("无法写入本机草稿：{error}"))?;
            file.sync_all()
                .map_err(|error| format!("无法完成本机草稿保存：{error}"))?;
            fs::rename(&temp, path).map_err(|error| format!("无法替换本机草稿文件：{error}"))?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

fn validate_draft(draft: &Draft) -> Result<(), String> {
    if draft.files.len() > MAX_ATTACHMENTS {
        return Err(format!(
            "草稿附件超过 {MAX_ATTACHMENTS} 个限制；当前输入仍在窗口内。"
        ));
    }
    for file in &draft.files {
        if file.name.is_empty()
            || file.name.len() > MAX_ATTACHMENT_NAME_BYTES
            || file.path.as_os_str().len() > MAX_ATTACHMENT_PATH_BYTES
            || file.size > MAX_ATTACHMENT_BYTES
        {
            return Err("草稿附件超过安全限制；当前输入仍在窗口内。".into());
        }
    }
    if let Some(quote) = &draft.reply_quote
        && serde_json::to_vec(quote).map_or(true, |encoded| encoded.len() > MAX_QUOTE_BYTES)
    {
        return Err("回复引用超过 64 KiB 保存限制；当前输入仍在窗口内。".into());
    }
    Ok(())
}

fn encode_draft(draft: &Draft) -> Value {
    json!({
        "text": draft.text,
        "files": draft.files.iter().map(|file| json!({
            "name": file.name,
            "path": file.path.to_string_lossy(),
            "size": file.size,
            "modified_nanos": file.modified_nanos,
        })).collect::<Vec<_>>(),
        "reply_quote": draft.reply_quote,
    })
}

fn decode_draft(value: &Value) -> Result<Draft, String> {
    let text = value["text"]
        .as_str()
        .ok_or_else(|| "本机草稿文本无效；原文件已保留。".to_owned())?;
    let rows = value["files"]
        .as_array()
        .ok_or_else(|| "本机草稿附件信息无效；原文件已保留。".to_owned())?;
    if rows.len() > MAX_ATTACHMENTS {
        return Err("本机草稿附件数量超过安全限制；原文件已保留。".into());
    }
    let mut files = Vec::with_capacity(rows.len());
    for row in rows {
        let (Some(name), Some(path), Some(size)) = (
            row["name"].as_str(),
            row["path"].as_str(),
            row["size"].as_u64(),
        ) else {
            return Err("本机草稿附件信息无效；原文件已保留。".into());
        };
        let modified_nanos = match row.get("modified_nanos") {
            Some(Value::Null) | None => None,
            Some(value) => Some(
                value
                    .as_u64()
                    .ok_or_else(|| "本机草稿附件时间信息无效；原文件已保留。".to_owned())?,
            ),
        };
        files.push(StoredFileReference {
            name: name.to_owned(),
            path: PathBuf::from(path),
            size,
            modified_nanos,
        });
    }
    let reply_quote = value
        .get("reply_quote")
        .filter(|value| !value.is_null())
        .cloned();
    let draft = Draft {
        text: text.to_owned(),
        files,
        reply_quote,
    };
    if draft.text.len() > MAX_TEXT_BYTES {
        return Err("本机草稿条目超过安全限制；原文件已保留。".into());
    }
    validate_draft(&draft)
        .map_err(|_| "本机草稿附件或引用超过安全限制；原文件已保留。".to_owned())?;
    Ok(draft)
}

fn default_path() -> Option<PathBuf> {
    std::env::var_os("CODYNC_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codync")))
        .map(|home| home.join("nsh-chat-drafts.json"))
}

#[cfg(test)]
#[path = "chat_draft_store_tests.rs"]
mod tests;
