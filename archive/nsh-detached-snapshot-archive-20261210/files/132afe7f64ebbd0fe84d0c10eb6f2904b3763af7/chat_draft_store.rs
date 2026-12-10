use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const FORMAT_VERSION: u64 = 1;
const MAX_ENTRIES: usize = 256;
const MAX_KEY_BYTES: usize = 4096;
const MAX_TEXT_BYTES: usize = 128 * 1024;
const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);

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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Store {
    path: Option<PathBuf>,
    drafts: BTreeMap<String, String>,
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
        if value["version"].as_u64() != Some(FORMAT_VERSION) {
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
            let (Some(key), Some(text)) = (values[0].as_str(), values[1].as_str()) else {
                return Err("本机草稿条目无效；原文件已保留。".into());
            };
            if key.is_empty() || key.len() > MAX_KEY_BYTES || text.len() > MAX_TEXT_BYTES {
                return Err("本机草稿条目超过安全限制；原文件已保留。".into());
            }
            total_text_bytes = total_text_bytes.saturating_add(text.len());
            if total_text_bytes > MAX_FILE_BYTES || store.drafts.contains_key(key) {
                return Err("本机草稿大小或目标不符合限制；原文件已保留。".into());
            }
            store.drafts.insert(key.to_owned(), text.to_owned());
        }
        Ok(store)
    }

    pub fn bot_text(&self, bot_id: &str) -> String {
        self.get(&Target::Bot(bot_id.to_owned()))
    }

    pub fn thread_text(&self, bot_id: &str, task_id: &str, thread_id: &str) -> String {
        self.get(&Target::Thread {
            bot_id: bot_id.to_owned(),
            task_id: task_id.to_owned(),
            thread_id: thread_id.to_owned(),
        })
    }

    pub fn set_bot_text(&mut self, bot_id: &str, text: String) -> Result<(), String> {
        self.set(Target::Bot(bot_id.to_owned()), text)
    }

    pub fn set_thread_text(
        &mut self,
        bot_id: &str,
        task_id: &str,
        thread_id: &str,
        text: String,
    ) -> Result<(), String> {
        self.set(
            Target::Thread {
                bot_id: bot_id.to_owned(),
                task_id: task_id.to_owned(),
                thread_id: thread_id.to_owned(),
            },
            text,
        )
    }

    fn get(&self, target: &Target) -> String {
        target
            .validate()
            .ok()
            .and_then(|key| self.drafts.get(&key).cloned())
            .unwrap_or_default()
    }

    fn set(&mut self, target: Target, text: String) -> Result<(), String> {
        let key = target.validate()?;
        if text.len() > MAX_TEXT_BYTES {
            return Err("草稿超过 128 KiB 保存限制；当前输入仍在窗口内。".into());
        }
        if self.drafts.get(&key) == Some(&text)
            || (!self.drafts.contains_key(&key) && text.is_empty())
        {
            return Ok(());
        }
        if !self.writable {
            return Err("本机草稿文件未能安全读取；原文件已保留，本次不会覆盖。".into());
        }
        let previous = self.drafts.remove(&key);
        if !text.is_empty() {
            self.drafts.insert(key.clone(), text);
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
            "drafts": self.drafts.iter().map(|(key, text)| [key, text]).collect::<Vec<_>>(),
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

fn default_path() -> Option<PathBuf> {
    std::env::var_os("CODYNC_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".codync")))
        .map(|home| home.join("nsh-chat-drafts.json"))
}

#[cfg(test)]
#[path = "chat_draft_store_tests.rs"]
mod tests;
