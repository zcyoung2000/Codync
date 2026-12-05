//! Message-scoped operations. Only canonical entries of the authenticated computer authorize RPCs.
use crate::{
    remote_chat::{Call, RemoteChat},
    remote_transfer::{Incoming, MAX_FILE},
};
use serde_json::Value;

pub const REACTIONS: &[&str] = &["👍", "❤️", "🎉", "😂", "🤔", "👀"];
#[derive(Clone, PartialEq, Debug)]
pub struct ReplyDraft {
    // Local intent identity; never serialized into the Host RPC.
    pub generation: String,
    pub id: String,
    pub part: Option<String>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct SharedFile {
    pub id: String,
    pub name: String,
    pub size: usize,
    pub sha256: String,
}
impl SharedFile {
    pub fn parse(v: &Value) -> Option<Self> {
        let id = v["id"].as_str()?;
        uuid::Uuid::parse_str(id).ok()?;
        let name = v["name"].as_str()?;
        let size = usize::try_from(v["size"].as_u64()?).ok()?;
        let digest = v["sha256"].as_str()?;
        if name.is_empty()
            || name.len() > 200
            || matches!(name, "." | "..")
            || name.contains(['/', '\\', ':'])
            || name.chars().any(char::is_control)
            || size > MAX_FILE
            || digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        Some(Self {
            id: id.into(),
            name: name.into(),
            size,
            sha256: digest.into(),
        })
    }
    pub fn key(&self, entry: &str) -> String {
        format!("shared:{entry}:{}", self.id)
    }
}
pub fn message(e: &Value) -> bool {
    e["data"]["removed"] != true
        && (e["kind"] == "user" || (e["kind"] == "agent" && e["data"]["final"] == true))
}
pub fn preview(e: &Value) -> String {
    let text = e["data"]["text"].as_str().unwrap_or_default();
    if !text.is_empty() {
        return text.chars().take(500).collect();
    }
    ["attachments", "files"]
        .iter()
        .flat_map(|k| e["data"][*k].as_array().into_iter().flatten())
        .filter_map(|f| f["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ")
        .chars()
        .take(500)
        .collect()
}
impl RemoteChat {
    pub fn reply_valid(&self, bot: &str, q: &ReplyDraft) -> bool {
        self.entries
            .get(&q.id)
            .is_some_and(|e| e["botId"] == bot && message(e) && e["data"]["status"] != "queued")
            && q.part
                .as_ref()
                .is_none_or(|p| !p.trim().is_empty() && p.len() <= 4000)
    }
    pub fn quote(&mut self, bot: &str, entry: &str, part: Option<String>) -> bool {
        let q = ReplyDraft {
            generation: crate::remote_transfer::fresh_id(),
            id: entry.into(),
            part,
        };
        if !self.available()
            || !self.feature_contract()
            || self.selected.as_deref() != Some(bot)
            || !self.reply_valid(bot, &q)
        {
            return false;
        }
        self.replies.insert(bot.into(), q);
        true
    }
    pub fn conversation_allowed(&self, call: &Call) -> bool {
        let Some(bot) = call.bot() else {
            return false;
        };
        match call {
            Call::React { entry, emoji, .. } => {
                self.selected.as_deref() == Some(bot)
                    && self.entries.get(entry).is_some_and(|e| {
                        e["botId"] == bot
                            && message(e)
                            && e["data"]["status"] != "queued"
                            && (REACTIONS.contains(&emoji.as_str())
                                || e["data"]["reactions"]
                                    .as_array()
                                    .is_some_and(|r| r.iter().any(|v| v == emoji)))
                    })
            }
            Call::Queue { entry, .. } => {
                self.selected.as_deref() == Some(bot)
                    && !self.answered.contains(&format!("queue:{entry}"))
                    && self.bots.get(bot).is_some_and(|b| {
                        b["kind"] != "thread" && b["kind"] != "group" && b["backend"] != "group"
                    })
                    && self.entries.get(entry).is_some_and(|e| {
                        e["botId"] == bot
                            && e["kind"] == "user"
                            && e["data"]["removed"] != true
                            && e["data"]["status"] == "queued"
                    })
            }
            Call::ReadShared {
                entry,
                file,
                offset,
                ..
            } => {
                self.shared_file(bot, entry, &file.id).as_ref() == Some(file)
                    && self
                        .transfers
                        .incoming
                        .get(&(bot.into(), file.key(entry)))
                        .is_some_and(|f| {
                            !f.failed
                                && !f.complete
                                && f.bytes.len() == *offset
                                && f.expected.as_ref() == Some(file)
                        })
            }
            _ => false,
        }
    }
    pub fn shared_file(&self, bot: &str, entry: &str, id: &str) -> Option<SharedFile> {
        let e = self.entries.get(entry)?;
        if e["botId"] != bot || e["data"]["author"] != bot || e["kind"] != "agent" || !message(e) {
            return None;
        }
        SharedFile::parse(
            e["data"]["files"]
                .as_array()?
                .iter()
                .find(|v| v["id"] == id)?,
        )
    }
    pub fn download_shared(&mut self, bot: &str, entry: &str, id: &str) {
        if !self.available() || !self.feature_contract() || !self.bots.contains_key(bot) {
            return;
        }
        let Some(file) = self.shared_file(bot, entry, id) else {
            self.notice = "Agent 文件元数据未验证或超出 20 MiB；未读取。".into();
            return;
        };
        let key = (bot.to_owned(), file.key(entry));
        let reserved: usize = self
            .transfers
            .incoming
            .values()
            .map(|f| f.total.unwrap_or(f.bytes.len()))
            .sum();
        if self.transfers.incoming.contains_key(&key) {
            return;
        }
        if self.transfers.incoming.len() >= 8 || reserved.saturating_add(file.size) > 2 * MAX_FILE {
            self.notice = "下载缓存预算为 40 MiB / 8 项，未读取 Agent 文件。".into();
            return;
        }
        let mut incoming = Incoming::new(&file.name);
        incoming.total = Some(file.size);
        incoming.expected = Some(file.clone());
        self.transfers.incoming.insert(key, incoming);
        self.outbox.push_back(Call::ReadShared {
            bot: bot.into(),
            entry: entry.into(),
            file,
            offset: 0,
        });
    }
    pub fn complete_conversation(&mut self, call: Call, value: &Value) {
        match call {
            Call::React { bot, entry, .. } => {
                let e = &value["entry"];
                if e["id"] != entry || e["botId"] != bot || !message(e) {
                    self.invalidate("反应回执身份不匹配；已禁用操作。");
                    return;
                }
                if self.bots.contains_key(&bot) {
                    self.put_entry(e);
                    self.notice = "远程反应已由 Host 确认。".into();
                }
            }
            Call::Queue { entry, .. } => {
                self.answered.insert(format!("queue:{entry}"));
                self.notice = "队列操作已提交；等待 Host 条目更新，不自动重试。".into();
            }
            Call::ReadShared {
                bot,
                entry,
                file,
                offset,
            } => {
                let key = (bot.clone(), file.key(&entry));
                if !self.available()
                    || self.shared_file(&bot, &entry, &file.id).as_ref() != Some(&file)
                {
                    if let Some(f) = self.transfers.incoming.get_mut(&key) {
                        f.failed = true;
                    }
                    return;
                }
                if let Some(f) = self.transfers.incoming.get_mut(&key) {
                    match f.append(offset, value) {
                        Ok(false) => self.outbox.push_back(Call::ReadShared {
                            bot,
                            entry,
                            file,
                            offset: f.bytes.len(),
                        }),
                        Ok(true) => {
                            self.notice = "Agent 文件 SHA-256 已校验；尚未保存到磁盘。".into()
                        }
                        Err(_) => {
                            f.failed = true;
                            f.complete = false;
                            self.notice =
                                "Agent 文件分块或 SHA-256 校验失败；未预览/保存，不自动重试。"
                                    .into()
                        }
                    }
                }
            }
            _ => (),
        }
    }
    pub fn queued_entries(&self) -> Vec<Value> {
        let mut rows = self
            .entries
            .values()
            .filter(|e| {
                e["botId"].as_str() == self.selected.as_deref()
                    && e["kind"] == "user"
                    && e["data"]["status"] == "queued"
                    && e["data"]["removed"] != true
            })
            .cloned()
            .collect::<Vec<_>>();
        rows.sort_by_key(|e| e["seq"].as_i64().unwrap_or(0));
        rows
    }
}
