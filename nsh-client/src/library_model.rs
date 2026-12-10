use base64::{Engine as _, engine::general_purpose::STANDARD};
use codync_nshm::{Message, Snapshot, ThreadSelection, shared_files::SharedFile};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::{collections::BTreeSet, sync::Arc};

pub const MAX_ITEMS: usize = 4096;
pub const MAX_ARTIFACT: usize = 5 * 1024 * 1024;
pub const CHUNK: usize = 384 * 1024;
pub const PREVIEW_CHARS: usize = 24_000;

#[path = "library_events.rs"]
pub mod events;
#[path = "library_images.rs"]
pub mod images;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub bot: String,
    pub history_generation: u64,
    pub thread: Option<ThreadSelection>,
    pub host_version: String,
}

impl Context {
    pub fn from_snapshot(snapshot: &Snapshot) -> Option<Self> {
        let bot = snapshot.selected_bot.as_ref()?;
        if !snapshot.online || !snapshot.bots.iter().any(|row| &row.id == bot) || !identity(bot) {
            return None;
        }
        Some(Self {
            bot: bot.clone(),
            history_generation: snapshot.history_request_generation,
            thread: snapshot.selected_thread.clone(),
            host_version: snapshot.host_version.clone(),
        })
    }

    pub fn current(&self, snapshot: &Snapshot) -> bool {
        Self::from_snapshot(snapshot).as_ref() == Some(self)
    }
}

pub fn identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn label(value: &Value, limit: usize) -> Result<String, String> {
    let value = value.as_str().ok_or("Library 文本元数据缺失")?;
    if value.is_empty() || value.len() > limit || value.chars().any(char::is_control) {
        return Err("Library 文本元数据无效或超出预算".into());
    }
    Ok(value.into())
}

fn id(value: &Value) -> Result<String, String> {
    let value = value
        .as_str()
        .filter(|value| identity(value))
        .ok_or("Library 身份元数据无效")?;
    Ok(value.into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub bot: String,
    pub entry: String,
    pub artifact: String,
    pub title: String,
    pub updated: i64,
}

impl Card {
    pub fn from_message(message: &Message, context: &Context) -> Option<Self> {
        if context.thread.is_some()
            || message.bot_id != context.bot
            || message.kind != "agent"
            || message.data["final"] != true
            || message.data["removed"] == true
            || message
                .data
                .get("author")
                .is_some_and(|author| author.as_str() != Some(context.bot.as_str()))
            || !identity(&message.id)
        {
            return None;
        }
        let value = &message.data["artifact"];
        let artifact = id(&value["id"]).ok()?;
        uuid::Uuid::parse_str(&artifact).ok()?;
        Some(Self {
            bot: context.bot.clone(),
            entry: message.id.clone(),
            artifact,
            title: label(&value["title"], 200).ok()?,
            updated: value["updatedAt"].as_i64().filter(|time| *time >= 0)?,
        })
    }

    pub fn current(&self, snapshot: &Snapshot) -> bool {
        let Some(context) = Context::from_snapshot(snapshot) else {
            return false;
        };
        snapshot.messages.iter().any(|message| {
            Self::from_message(message, &context).is_some_and(|card| {
                card.bot == self.bot && card.entry == self.entry && card.artifact == self.artifact
            })
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub id: String,
    pub bot: String,
    pub entry: Option<String>,
    pub title: String,
    pub size: usize,
    pub sha256: String,
    pub created: i64,
    pub updated: i64,
    pub revision: i64,
}

impl Artifact {
    pub fn parse(value: &Value, bot: &str) -> Result<Self, String> {
        let artifact_id = id(&value["id"])?;
        uuid::Uuid::parse_str(&artifact_id).map_err(|_| "Artifact ID 无效")?;
        let owner = id(&value["botId"])?;
        let size = value["size"]
            .as_u64()
            .and_then(|size| usize::try_from(size).ok())
            .filter(|size| *size > 0 && *size <= MAX_ARTIFACT)
            .ok_or("Artifact 大小无效或超过 5 MiB")?;
        let sha256 = value["sha256"]
            .as_str()
            .filter(|digest| {
                digest.len() == 64
                    && digest
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            })
            .ok_or("Artifact SHA-256 元数据无效")?
            .to_owned();
        let created = value["createdAt"]
            .as_i64()
            .filter(|time| *time >= 0)
            .ok_or("Artifact 创建时间无效")?;
        let updated = value["updatedAt"]
            .as_i64()
            .filter(|time| *time >= created)
            .ok_or("Artifact 更新时间无效")?;
        let entry = match value.get("entryId").filter(|entry| !entry.is_null()) {
            Some(entry) => Some(id(entry)?),
            None => None,
        };
        let revision = match value.get("rev") {
            Some(revision) => revision
                .as_i64()
                .filter(|revision| *revision >= 0)
                .ok_or("Artifact revision 无效")?,
            None => 0,
        };
        if owner != bot {
            return Err("Artifact 所属 Bot 不匹配；已丢弃响应".into());
        }
        Ok(Self {
            id: artifact_id,
            bot: owner,
            entry,
            title: label(&value["title"], 200)?,
            size,
            sha256,
            created,
            updated,
            revision,
        })
    }

    pub fn same_content(&self, other: &Self) -> bool {
        self.id == other.id
            && self.bot == other.bot
            && self.entry == other.entry
            && self.size == other.size
            && self.sha256 == other.sha256
            && self.created == other.created
            && self.updated == other.updated
    }

    pub fn read_body(&self, offset: usize) -> Value {
        json!({"botId": self.bot, "artifactId": self.id, "offset": offset})
    }

    pub fn rename_body(&self, title: &str) -> Result<Value, String> {
        let title = title.trim();
        if title.is_empty() || title.len() > 200 || title.chars().any(char::is_control) {
            return Err("标题须为 1–200 bytes，且不能含控制字符".into());
        }
        Ok(json!({"botId": self.bot, "artifactId": self.id, "title": title}))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Artifact,
    File,
    Attachment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Artifact(Artifact),
    File {
        entry: String,
        id: String,
        name: String,
        size: u64,
        readable: Option<SharedFile>,
    },
    Attachment {
        entry: String,
        id: String,
        name: String,
        size: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub at: i64,
    pub content: Content,
}

impl Item {
    pub fn kind(&self) -> Filter {
        match &self.content {
            Content::Artifact(_) => Filter::Artifact,
            Content::File { .. } => Filter::File,
            Content::Attachment { .. } => Filter::Attachment,
        }
    }

    pub fn key(&self) -> String {
        match &self.content {
            Content::Artifact(artifact) => format!("artifact:{}", artifact.id),
            Content::File { entry, id, .. } => format!("file:{entry}:{id}"),
            Content::Attachment { entry, id, .. } => format!("attachment:{entry}:{id}"),
        }
    }
}

pub fn parse_list(value: &Value, bot: &str) -> Result<Vec<Item>, String> {
    let rows = value["items"]
        .as_array()
        .filter(|rows| rows.len() <= MAX_ITEMS)
        .ok_or("Library 列表缺失或超过 4096 项；未使用旧缓存替代")?;
    let mut items = Vec::with_capacity(rows.len());
    let mut keys = BTreeSet::new();
    for row in rows {
        let at = row["at"]
            .as_i64()
            .filter(|at| *at >= 0)
            .ok_or("Library 日期无效")?;
        let content = match row["kind"].as_str() {
            Some("artifact") => {
                let artifact = Artifact::parse(&row["artifact"], bot)?;
                if artifact.updated != at {
                    return Err("Library 日期与 Artifact 版本不匹配".into());
                }
                Content::Artifact(artifact)
            }
            Some(kind @ ("file" | "attachment")) => {
                let entry = id(&row["entryId"])?;
                let metadata = &row["file"];
                let file_id = id(&metadata["id"])?;
                let name = label(&metadata["name"], 512)?;
                let size = metadata["size"].as_u64().ok_or("Library 文件大小无效")?;
                if kind == "file" {
                    Content::File {
                        entry,
                        id: file_id,
                        name,
                        size,
                        readable: SharedFile::parse(metadata),
                    }
                } else {
                    Content::Attachment {
                        entry,
                        id: file_id,
                        name,
                        size,
                    }
                }
            }
            _ => return Err("Library 包含不支持的类型；请核对 Host 版本".into()),
        };
        let item = Item { at, content };
        if !keys.insert(item.key()) {
            return Err("Library 身份重复；未接受有歧义的列表".into());
        }
        items.push(item);
    }
    items.sort_by(|left, right| {
        right
            .at
            .cmp(&left.at)
            .then_with(|| left.key().cmp(&right.key()))
    });
    Ok(items)
}

pub fn date_group(at: i64, now: i64) -> &'static str {
    let today = now.div_euclid(86_400_000) * 86_400_000;
    if at >= today {
        "今天 (UTC)"
    } else if at >= today - 86_400_000 {
        "昨天 (UTC)"
    } else if at >= today - 6 * 86_400_000 {
        "最近七天 (UTC)"
    } else {
        "更早 (UTC)"
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub artifact: Artifact,
    pub bytes: Arc<Vec<u8>>,
}

impl Document {
    pub fn source_preview(&self) -> (String, bool) {
        let decoded = String::from_utf8_lossy(&self.bytes);
        let mut characters = decoded.chars();
        let preview = characters
            .by_ref()
            .take(PREVIEW_CHARS)
            .map(|character| {
                if character.is_control() && !matches!(character, '\n' | '\r' | '\t') {
                    '\u{fffd}'
                } else {
                    character
                }
            })
            .collect();
        (preview, characters.next().is_some())
    }
}

pub fn append_chunk(
    expected: &Artifact,
    bytes: &mut Vec<u8>,
    value: &Value,
) -> Result<bool, String> {
    let artifact = Artifact::parse(&value["artifact"], &expected.bot)?;
    if &artifact != expected || value["size"].as_u64() != Some(expected.size as u64) {
        return Err("Artifact 版本在读取中变化；已停止，请刷新后重新打开".into());
    }
    let encoded = value["data"]
        .as_str()
        .filter(|data| data.len() <= 4 * CHUNK / 3)
        .ok_or("Artifact 分块无效或超过预算")?;
    let chunk = STANDARD
        .decode(encoded)
        .map_err(|_| "Artifact 分块编码无效")?;
    let remaining = expected
        .size
        .checked_sub(bytes.len())
        .ok_or("Artifact 大小不一致")?;
    if chunk.len() != remaining.min(CHUNK) || remaining == 0 {
        return Err("Artifact 分块长度或偏移不一致".into());
    }
    bytes.extend_from_slice(&chunk);
    if bytes.len() == expected.size {
        if format!("{:x}", Sha256::digest(bytes.as_slice())) != expected.sha256 {
            bytes.clear();
            return Err("Artifact SHA-256 校验失败；未显示内容".into());
        }
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
#[path = "library_model_tests.rs"]
mod tests;
