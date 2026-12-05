use crate::{
    remote_chat::{Call, RemoteChat},
    remote_transfer::{self, CHUNK, Incoming, MAX_FILE, Outgoing},
};
use serde_json::{Value, json};
impl Call {
    pub fn bot(&self) -> Option<&str> {
        match self {
            Self::Subscribe | Self::Capabilities => None,
            Self::History { bot, .. }
            | Self::Send { bot, .. }
            | Self::Stop { bot }
            | Self::SendFiles { bot, .. }
            | Self::Upload { bot, .. }
            | Self::ReadUpload { bot, .. }
            | Self::Models { bot, .. }
            | Self::Patch { bot, .. }
            | Self::Permission { bot, .. }
            | Self::React { bot, .. }
            | Self::Queue { bot, .. }
            | Self::ReadShared { bot, .. } => Some(bot),
        }
    }
    pub fn key(&self) -> String {
        match self {
            Self::Subscribe => "subscribe".into(),
            Self::Capabilities => "capabilities".into(),
            Self::Send { bot, .. } | Self::SendFiles { bot, .. } => format!("send:{bot}"),
            Self::Stop { bot } => format!("stop:{bot}"),
            Self::History { bot, .. } => format!("history:{bot}"),
            Self::Upload { bot, file, .. } => format!("upload:{bot}:{}", file.id),
            Self::ReadUpload { bot, id, .. } => format!("read:{bot}:{id}"),
            Self::Models { bot, .. } => format!("models:{bot}"),
            Self::Patch { bot, .. } => format!("patch:{bot}"),
            Self::Permission { entry, .. } => format!("permission:{entry}"),
            Self::React { entry, .. } => format!("react:{entry}"),
            Self::Queue { entry, .. } => format!("queue:{entry}"),
            Self::ReadShared {
                bot, entry, file, ..
            } => format!("shared:{bot}:{entry}:{}", file.id),
        }
    }
}
impl RemoteChat {
    /// These concrete contracts were audited in 2.56.0 source and exercised on Host 2.57.2.
    /// Unknown versions are conservative; flags for threads do not authorize plain-chat extensions.
    pub fn feature_contract(&self) -> bool {
        matches!(self.host_version.as_str(), "2.56.0" | "2.57.2")
    }
    pub fn available(&self) -> bool {
        self.connected && self.ready && !self.needs_resync
    }
    pub fn allows(&self, call: &Call) -> bool {
        if !self.connected || self.needs_resync || self.has_pending_key(&call.key()) {
            return false;
        }
        if matches!(call, Call::Subscribe) {
            return true;
        }
        if matches!(call, Call::Capabilities) {
            return self.available();
        }
        let Some(bot) = call.bot() else {
            return false;
        };
        if !self.bots.contains_key(bot) {
            return false;
        }
        if matches!(call, Call::History { .. }) {
            return true;
        }
        if !self.available() {
            return false;
        }
        if matches!(call, Call::Send { .. } | Call::Stop { .. }) {
            return self.selected.as_deref() == Some(bot);
        }
        if !self.feature_contract() {
            return false;
        }
        if matches!(call, Call::Patch { .. })
            && self.bots.get(bot).is_some_and(|b| {
                b["kind"] == "group" || b["kind"] == "thread" || b["backend"] == "group"
            })
        {
            return false;
        }
        match call {
            Call::SendFiles {
                files, text, reply, ..
            } => {
                self.selected.as_deref() == Some(bot)
                    && !self.sending()
                    && (!text.trim().is_empty() || !files.is_empty())
                    && reply.as_ref().is_none_or(|q| self.reply_valid(bot, q))
                    && files.iter().all(|id| {
                        self.transfers.outgoing.get(bot).is_some_and(|fs| {
                            fs.iter().any(|f| &f.id == id && f.complete && !f.uncertain)
                        })
                    })
            }
            Call::Upload { file, offset, .. } => {
                self.transfers.outgoing.get(bot).is_some_and(|fs| {
                    fs.iter().any(|f| {
                        f.id == file.id && f.confirmed == *offset && !f.uncertain && !f.complete
                    })
                })
            }
            Call::ReadUpload { id, offset, .. } => self
                .transfers
                .incoming
                .get(&(bot.into(), id.clone()))
                .is_some_and(|f| !f.failed && !f.complete && f.bytes.len() == *offset),
            Call::Permission { entry, option, .. } => {
                self.selected.as_deref() == Some(bot)
                    && !self.answered.contains(entry)
                    && self.entries.get(entry).is_some_and(|e| {
                        e["kind"] == "permission"
                            && e["botId"] == bot
                            && e["data"]["status"] == "pending"
                            && e["data"]["options"]
                                .as_array()
                                .is_some_and(|os| os.iter().any(|o| o["optionId"] == *option))
                    })
            }
            Call::Models {
                backend,
                login_profile,
                ..
            } => self
                .bots
                .get(bot)
                .is_some_and(|b| b["backend"] == *backend && b["loginProfile"] == *login_profile),
            Call::Patch { patch, .. } => {
                self.selected.as_deref() == Some(bot)
                    && patch["id"] == bot
                    && patch.as_object().is_some_and(|p| {
                        p.keys().all(|k| {
                            matches!(
                                k.as_str(),
                                "id" | "backend" | "model" | "modelOptions" | "loginProfile"
                            )
                        })
                    })
                    && patch.get("backend").is_none_or(|v| {
                        self.backends
                            .iter()
                            .any(|a| a["id"] == *v && a["installed"] == true)
                    })
            }
            _ => self.conversation_allowed(call),
        }
    }
    pub fn add_file(&mut self, bot: &str, file: Outgoing) -> bool {
        if !self.available() || !self.feature_contract() || !self.bots.contains_key(bot) {
            self.notice = "远程未同步或 Host 版本未验证，未读取/上传附件。".into();
            return false;
        }
        let size: usize = self.orphan_upload_bytes()
            + self
                .transfers
                .outgoing
                .values()
                .flatten()
                .map(|f| f.bytes.len())
                .sum::<usize>();
        let files = self.transfers.outgoing.entry(bot.into()).or_default();
        if files.len() >= 8 || size + file.bytes.len() > 2 * MAX_FILE {
            self.notice = "最多同时保留 8 个附件，所选文件合计不超过 40 MiB。".into();
            return false;
        }
        self.outbox.push_back(Call::Upload {
            bot: bot.into(),
            file: file.clone(),
            offset: 0,
        });
        files.push(file);
        true
    }
    pub fn remove_file(&mut self, bot: &str, id: &str) {
        if let Some(files) = self.transfers.outgoing.get_mut(bot) {
            files.retain(|f| f.id != id);
        }
        self.outbox
            .retain(|c| !matches!(c,Call::Upload{bot:b,file,..}if b==bot&&file.id==id));
    }
    pub fn retry_file(&mut self, bot: &str, id: &str) {
        if !self.available() || !self.feature_contract() {
            return;
        }
        if self.has_pending_key(&format!("upload:{bot}:{id}")) {
            return;
        }
        let Some(f) = self
            .transfers
            .outgoing
            .get_mut(bot)
            .and_then(|fs| fs.iter_mut().find(|f| f.id == id && f.uncertain))
        else {
            return;
        };
        f.id = remote_transfer::fresh_id();
        f.confirmed = 0;
        f.complete = false;
        f.uncertain = false;
        self.outbox.push_back(Call::Upload {
            bot: bot.into(),
            file: f.clone(),
            offset: 0,
        });
    }
    pub fn prepare_send(&self, bot: &str, text: String) -> Option<Call> {
        if !self.can_send()
            || self.selected.as_deref() != Some(bot)
            || self
                .replies
                .get(bot)
                .is_some_and(|q| !self.reply_valid(bot, q))
        {
            return None;
        }
        let fs = self
            .transfers
            .outgoing
            .get(bot)
            .cloned()
            .unwrap_or_default();
        if fs.iter().any(|f| !f.complete || f.uncertain) {
            return None;
        }
        if text.trim().is_empty() && fs.is_empty() {
            return None;
        }
        if !self.feature_contract() {
            return if fs.is_empty() && !self.replies.contains_key(bot) {
                Some(Call::Send {
                    bot: bot.into(),
                    text,
                })
            } else {
                None
            };
        }
        Some(Call::SendFiles {
            bot: bot.into(),
            text,
            files: fs.iter().map(|f| f.id.clone()).collect(),
            nonce: remote_transfer::fresh_id(),
            reply: self.replies.get(bot).cloned(),
        })
    }
    pub fn download(&mut self, bot: &str, id: &str, name: &str) {
        if !self.available() || !self.feature_contract() {
            return;
        }
        let key = (bot.to_owned(), id.to_owned());
        if self.transfers.incoming.contains_key(&key) {
            return;
        }
        let count: usize = self
            .transfers
            .incoming
            .values()
            .map(|d| d.bytes.len())
            .sum();
        if count >= 2 * MAX_FILE || self.transfers.incoming.len() >= 8 {
            self.notice = "下载缓存已达 40 MiB；断开/退出后清理，未再下载。".into();
            return;
        }
        self.transfers.incoming.insert(key, Incoming::new(name));
        self.outbox.push_back(Call::ReadUpload {
            bot: bot.into(),
            id: id.into(),
            offset: 0,
        });
    }
    pub fn request_models(&mut self, bot: &str) {
        if let Some(b) = self.bots.get(bot) {
            let c = Call::Models {
                bot: bot.into(),
                backend: b["backend"].as_str().unwrap_or_default().into(),
                login_profile: b["loginProfile"].clone(),
            };
            if self.allows(&c) {
                self.outbox.push_back(c);
            }
        }
    }
    pub fn complete_feature(&mut self, call: Call, value: &Value) -> Option<(String, String)> {
        match call {
            Call::Capabilities => {
                if value["computerId"].as_str() != self.computer.as_deref() {
                    self.invalidate("能力回执的电脑身份不一致，已禁用操作。");
                    return None;
                }
                self.host_version = value["version"].as_str().unwrap_or_default().into();
                self.backends = value["backends"].as_array().cloned().unwrap_or_default();
                self.catalogs.clear();
            }
            Call::SendFiles {
                bot,
                text,
                files,
                reply,
                ..
            } => {
                if self.replies.get(&bot) == reply.as_ref() {
                    self.replies.remove(&bot);
                }
                if let Some(fs) = self.transfers.outgoing.get_mut(&bot) {
                    fs.retain(|f| !files.contains(&f.id));
                }
                if self.drafts.get(&bot) == Some(&text) {
                    self.drafts.insert(bot.clone(), String::new());
                }
                self.notice = "远程 Host 已接受消息和附件；等待事件确认。".into();
                return Some((bot, text));
            }
            Call::Upload { bot, file, offset } => {
                if let Some(f) = self.transfers.outgoing.get_mut(&bot).and_then(|fs| {
                    fs.iter_mut()
                        .find(|f| f.id == file.id && f.confirmed == offset && !f.uncertain)
                }) {
                    let end = (offset + CHUNK).min(f.bytes.len());
                    if end == f.bytes.len() {
                        if value["attachment"]["id"] != f.id
                            || value["attachment"]["name"] != f.name
                            || value["attachment"]["size"].as_u64() != Some(f.bytes.len() as u64)
                        {
                            f.uncertain = true;
                            self.notice = "上传最终回执不匹配；未发送附件。".into();
                            return None;
                        }
                        f.complete = true;
                    }
                    f.confirmed = end;
                    if !f.complete {
                        self.outbox.push_back(Call::Upload {
                            bot,
                            file: f.clone(),
                            offset: end,
                        });
                    }
                }
            }
            Call::ReadUpload { bot, id, offset } => {
                let reserved: usize = self
                    .transfers
                    .incoming
                    .iter()
                    .filter(|((b, i), _)| b != &bot || i != &id)
                    .map(|(_, f)| f.total.unwrap_or(f.bytes.len()))
                    .sum();
                if reserved.saturating_add(
                    value["size"]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or(MAX_FILE + 1),
                ) > 2 * MAX_FILE
                {
                    if let Some(f) = self.transfers.incoming.get_mut(&(bot, id)) {
                        f.failed = true;
                    }
                    self.notice = "附件下载缓存上限为 40 MiB，已停止读取。".into();
                    return None;
                }
                if let Some(f) = self.transfers.incoming.get_mut(&(bot.clone(), id.clone())) {
                    match f.append(offset, value) {
                        Ok(false) => self.outbox.push_back(Call::ReadUpload {
                            bot,
                            id,
                            offset: f.bytes.len(),
                        }),
                        Ok(true) => self.notice = "已通过加密通道接收附件；尚未保存到磁盘。".into(),
                        Err(e) => self.notice = e.into(),
                    }
                }
            }
            Call::Models {
                bot,
                backend,
                login_profile,
            } => {
                if self
                    .bots
                    .get(&bot)
                    .is_some_and(|b| b["backend"] == backend && b["loginProfile"] == login_profile)
                {
                    self.catalogs.insert(bot, value.clone());
                }
            }
            Call::Patch { bot, .. } => {
                let b = &value["bot"];
                if b["id"] == bot
                    && self.bots.contains_key(&bot)
                    && !self.bots.get(&bot).is_some_and(|old| {
                        old["rev"].as_i64().unwrap_or(0) > b["rev"].as_i64().unwrap_or(0)
                    })
                {
                    self.bots.insert(bot.clone(), b.clone());
                    self.catalogs.remove(&bot);
                    self.request_models(&bot);
                }
                self.notice =
                    "Host 已保存运行设置；实际模型与 Thinking 以 Agent 后续回报为准。".into();
            }
            Call::Permission { entry, .. } => {
                self.answered.insert(entry);
                self.notice = "审批已提交；等待远程请求卡更新，不会重复提交。".into();
            }
            other => self.complete_conversation(other, value),
        }
        None
    }
    pub fn permission_pending(&self, entry: &Value) -> bool {
        entry["data"]["status"] == "pending"
            && !entry["id"].as_str().is_some_and(|id| {
                self.answered.contains(id) || self.has_pending_key(&format!("permission:{id}"))
            })
    }
    pub fn controls_patch(&self, model: &str, options: &str) -> Result<Call, &'static str> {
        let bot = self.selected.as_ref().ok_or("先选择远程 Bot")?;
        let options: Value =
            serde_json::from_str(options).map_err(|_| "模型选项必须是 JSON 对象")?;
        if !options.is_object() || options.to_string().len() > 4096 {
            return Err("模型选项必须是 4 KiB 以内 JSON 对象");
        }
        let model = if model.trim().is_empty() {
            Value::Null
        } else {
            json!(model.trim())
        };
        Ok(Call::Patch {
            bot: bot.clone(),
            patch: json!({"id":bot,"model":model,"modelOptions":options}),
        })
    }
}
