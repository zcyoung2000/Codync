//! Volatile, computer-scoped remote chat mirror. Transport and crypto stay in nshm.
//! Never log entry payloads, replay a mutation, or route a remote action to local HTTP.
use codync_nshm::remote::runtime::RemoteReply;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq)]
pub enum Call {
    Subscribe,
    History { bot: String, before: i64 },
    Send { bot: String, text: String },
    Stop { bot: String },
}
impl Call {
    pub fn rpc(&self) -> Option<(&'static str, Value)> {
        match self {
            Self::Subscribe => None,
            Self::History { bot, before } => Some((
                "history",
                json!({"botId":bot,"beforeSeq":before,"limit":100}),
            )),
            Self::Send { bot, text } => Some(("send", json!({"botId":bot,"text":text}))),
            Self::Stop { bot } => Some(("stop", json!({"botId":bot}))),
        }
    }
}
#[derive(Clone, PartialEq)]
struct Pending {
    epoch: u64,
    computer: String,
    call: Call,
}
#[derive(Clone, Default, PartialEq)]
pub struct RemoteChat {
    pub computer: Option<String>,
    pub name: String,
    pub connected: bool,
    pub ready: bool,
    pub needs_resync: bool,
    pub revision: i64,
    pub selected: Option<String>,
    pub bots: BTreeMap<String, Value>,
    pub entries: BTreeMap<String, Value>,
    pub drafts: BTreeMap<String, String>,
    pub notice: String,
    epoch: u64,
    subscription: Option<u64>,
    catch_up: usize,
    target_revision: i64,
    pending: BTreeMap<u64, Pending>,
    deleted_bots: BTreeSet<String>,
}
impl RemoteChat {
    pub fn begin(&mut self, computer: &str, hello: &Value) {
        let epoch = self.epoch.saturating_add(1);
        // Fresh snapshot on every explicit connection; no cursor survives an identity change.
        *self = Self {
            epoch,
            computer: Some(computer.into()),
            name: hello["name"].as_str().unwrap_or("远程电脑").into(),
            connected: true,
            ..Self::default()
        };
    }
    pub fn clear(&mut self) {
        let epoch = self.epoch.saturating_add(1);
        *self = Self {
            epoch,
            ..Self::default()
        };
    }
    pub fn disconnected(&mut self) {
        self.connected = false;
        self.ready = false;
        self.notice = "远程连接已断开；保留只读快照，重连后重新同步，不重发消息。".into();
    }
    pub fn track(&mut self, id: u64, call: Call) {
        if let Some(computer) = &self.computer {
            self.pending.insert(
                id,
                Pending {
                    epoch: self.epoch,
                    computer: computer.clone(),
                    call,
                },
            );
        }
    }
    pub fn owns(&self, id: u64) -> bool {
        self.pending.contains_key(&id)
    }
    pub fn sending(&self) -> bool {
        self.pending
            .values()
            .any(|p| matches!(p.call, Call::Send { .. }))
    }
    pub fn can_send(&self) -> bool {
        self.connected
            && self.ready
            && !self.needs_resync
            && self
                .selected
                .as_ref()
                .is_some_and(|id| self.bots.contains_key(id))
            && !self.sending()
    }
    pub fn select(&mut self, bot: &str) -> Option<Call> {
        if !self.bots.contains_key(bot) {
            return None;
        }
        self.selected = Some(bot.into());
        Some(Call::History {
            bot: bot.into(),
            before: i64::MAX,
        })
    }
    /// Returns the exact accepted draft, only for its original computer and Bot.
    pub fn complete(&mut self, reply: &RemoteReply) -> Option<(String, String)> {
        let pending = self.pending.remove(&reply.id)?;
        if pending.epoch != self.epoch || self.computer.as_deref() != Some(&pending.computer) {
            return None;
        }
        if !reply.succeeded {
            self.notice = if matches!(pending.call, Call::Send { .. }) {
                "发送结果未确认；请重新连接并查看历史，不会自动重发。"
            } else {
                "远程请求失败；请检查连接后手动操作。"
            }
            .into();
            return None;
        }
        let value = reply.value.as_ref().unwrap_or(&Value::Null);
        match pending.call {
            Call::Subscribe => self.subscription = value["subscriptionId"].as_u64(),
            Call::History { bot, .. } => {
                if self.deleted_bots.contains(&bot) {
                    return None;
                }
                for entry in value["entries"].as_array().into_iter().flatten() {
                    if entry["botId"] == bot {
                        self.put_entry(entry);
                    }
                }
                self.notice = "远程历史已更新".into();
            }
            Call::Send { bot, text } => {
                self.notice = "远程 Host 已接受消息；等待事件确认".into();
                if self.drafts.get(&bot) == Some(&text) {
                    self.drafts.insert(bot.clone(), String::new());
                }
                return Some((bot, text));
            }
            Call::Stop { .. } => self.notice = "已向远程 Host 提交停止请求".into(),
        }
        None
    }
    fn put_entry(&mut self, entry: &Value) {
        if entry["botId"]
            .as_str()
            .is_some_and(|id| self.deleted_bots.contains(id))
        {
            return;
        }
        let Some(id) = entry["id"].as_str() else {
            return;
        };
        if self.entries.get(id).is_some_and(|old| {
            old["rev"].as_i64().unwrap_or(0) > entry["rev"].as_i64().unwrap_or(0)
        }) {
            return;
        }
        if self.entries.len() >= 5000 && !self.entries.contains_key(id) {
            self.needs_resync = true;
            self.ready = false;
            self.notice = "远程缓存达到上限；请断开后重新同步。".into();
            return;
        }
        self.entries.insert(id.into(), entry.clone());
    }
    /// Only consume payloads from the authenticated computer and active subscription.
    /// Return false for a transport envelope that isn't an event for this mirror.
    pub fn apply(&mut self, computer: &str, envelope: &Value) -> bool {
        let Some(subscription) = self.subscription else {
            return false;
        };
        if !self.connected
            || self.computer.as_deref() != Some(computer)
            || Some(subscription) != envelope["id"].as_u64()
        {
            return false;
        }
        let event = &envelope["ev"];
        let Some(kind) = event["type"].as_str() else {
            return false;
        };
        if kind == "resync" {
            self.ready = false;
            self.needs_resync = true;
            self.notice = "事件流要求重新同步；请显式断开并重新连接。未重放消息。".into();
            return true;
        }
        if kind == "hello" {
            if event["computerId"].as_str() != Some(computer) {
                self.ready = false;
                self.needs_resync = true;
                self.notice = "远程事件身份不一致；已禁用发送，请断开并核对电脑。".into();
                return true;
            }
            self.catch_up = event["catchUp"].as_u64().unwrap_or(0) as usize;
            self.target_revision = event["rev"].as_i64().unwrap_or(0);
            self.ready = self.catch_up == 0 && !self.needs_resync;
            if self.ready {
                self.revision = self.target_revision;
            }
            return true;
        }
        match kind {
            "bot" => {
                let bot = &event["bot"];
                if let Some(id) = bot["id"].as_str()
                    && !self.deleted_bots.contains(id)
                    && !self.bots.get(id).is_some_and(|old| {
                        old["rev"].as_i64().unwrap_or(0) > bot["rev"].as_i64().unwrap_or(0)
                    })
                {
                    self.bots.insert(id.into(), bot.clone());
                }
            }
            "botDeleted" => {
                if let Some(id) = event["id"].as_str() {
                    self.deleted_bots.insert(id.into());
                    self.bots.remove(id);
                    self.entries.retain(|_, entry| entry["botId"] != id);
                    self.drafts.remove(id);
                    if self.selected.as_deref() == Some(id) {
                        self.selected = None;
                    }
                }
            }
            "entry" => self.put_entry(&event["entry"]),
            _ => (),
        }
        let revision = event["rev"]
            .as_i64()
            .unwrap_or(0)
            .max(event["bot"]["rev"].as_i64().unwrap_or(0))
            .max(event["entry"]["rev"].as_i64().unwrap_or(0));
        if self.catch_up > 0 {
            self.target_revision = self.target_revision.max(revision);
            self.catch_up -= 1;
            if self.catch_up == 0 {
                self.revision = self.revision.max(self.target_revision);
                self.ready = !self.needs_resync;
            }
        } else {
            self.revision = self.revision.max(revision);
        }
        true
    }
    pub fn visible_entries(&self) -> Vec<Value> {
        let mut entries = self
            .entries
            .values()
            .filter(|e| {
                e["botId"].as_str() == self.selected.as_deref()
                    && e["data"]["removed"] != true
                    && (e["kind"] == "user"
                        || e["kind"] == "notice"
                        || (e["kind"] == "agent" && e["data"]["final"] == true))
            })
            .cloned()
            .collect::<Vec<_>>();
        entries.sort_by_key(|e| e["seq"].as_i64().unwrap_or(0));
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use codync_nshm::remote::runtime::RemoteAction;
    fn reply(id: u64, value: Value) -> RemoteReply {
        RemoteReply {
            id,
            action: RemoteAction::ChannelCall,
            succeeded: true,
            error: None,
            value: Some(value),
        }
    }
    fn connected() -> RemoteChat {
        let mut state = RemoteChat::default();
        state.begin("c1", &json!({"rev":9}));
        state.track(1, Call::Subscribe);
        state.complete(&reply(1, json!({"subscriptionId":5})));
        state
    }
    #[test]
    fn catch_up_is_applied_before_cursor_and_send_readiness() {
        let mut s = connected();
        s.apply(
            "c1",
            &json!({"id":5,"ev":{"type":"hello","computerId":"c1","rev":9,"catchUp":2}}),
        );
        assert!(!s.ready);
        assert_eq!(s.revision, 0);
        s.apply(
            "c1",
            &json!({"id":5,"ev":{"type":"bot","bot":{"id":"b","rev":8}}}),
        );
        assert!(!s.ready);
        assert_eq!(s.revision, 0);
        s.apply("c1", &json!({"id":5,"ev":{"type":"icons"}}));
        assert!(s.ready);
        assert_eq!(s.revision, 9);
        s.select("b");
        assert!(s.can_send());
        assert!(!s.apply(
            "other",
            &json!({"id":5,"ev":{"type":"bot","bot":{"id":"x"}}})
        ));
        assert!(!s.bots.contains_key("x"));
    }
    #[test]
    fn stale_history_cannot_resurrect_deleted_or_newer_live_entries() {
        let mut s = connected();
        s.selected = Some("b".into());
        s.apply("c1",&json!({"id":5,"ev":{"type":"entry","entry":{"id":"e","botId":"b","seq":1,"rev":8,"kind":"user","data":{"text":"live","removed":true}}}}));
        s.track(
            2,
            Call::History {
                bot: "b".into(),
                before: i64::MAX,
            },
        );
        s.complete(&reply(
            2,
            json!({"entries":[{"id":"e","botId":"b","rev":3,"kind":"user","data":{"text":"old"}}]}),
        ));
        assert!(s.visible_entries().is_empty());
    }
    #[test]
    fn identity_change_drops_old_replies_and_resync_never_replays_mutations() {
        let mut s = connected();
        s.track(
            3,
            Call::Send {
                bot: "b".into(),
                text: "private".into(),
            },
        );
        s.begin("c2", &json!({}));
        assert!(s.complete(&reply(3, json!({}))).is_none());
        assert!(s.entries.is_empty());
        assert!(!s.sending());
        let mut s = connected();
        s.apply("c1", &json!({"id":5,"ev":{"type":"resync"}}));
        assert!(s.needs_resync);
        assert!(!s.can_send());
    }
    #[test]
    fn late_send_reply_preserves_newer_draft_and_original_bot_scope() {
        let mut s = connected();
        s.drafts.insert("a".into(), "new".into());
        s.selected = Some("b".into());
        s.track(
            9,
            Call::Send {
                bot: "a".into(),
                text: "old".into(),
            },
        );
        assert_eq!(
            s.complete(&reply(9, json!({}))),
            Some(("a".into(), "old".into()))
        );
        assert_eq!(s.drafts["a"], "new");
    }
    #[test]
    fn missing_subscription_and_wrong_hello_identity_fail_closed() {
        let mut s = RemoteChat::default();
        s.begin("c1", &json!({}));
        assert!(!s.apply(
            "c1",
            &json!({"ev":{"type":"hello","computerId":"c1","catchUp":0}})
        ));
        assert!(!s.ready);
        let mut s = connected();
        assert!(!s.apply(
            "c1",
            &json!({"id":6,"ev":{"type":"hello","computerId":"c1","catchUp":0}})
        ));
        assert!(s.apply(
            "c1",
            &json!({"id":5,"ev":{"type":"hello","computerId":"other","catchUp":0}})
        ));
        assert!(s.needs_resync);
        assert!(!s.can_send());
    }
    #[test]
    fn deleted_bot_cannot_be_revived_by_an_inflight_history_or_event() {
        let mut s = connected();
        s.apply(
            "c1",
            &json!({"id":5,"ev":{"type":"bot","bot":{"id":"b","rev":1}}}),
        );
        let history = s.select("b").unwrap();
        s.track(2, history);
        s.apply(
            "c1",
            &json!({"id":5,"ev":{"type":"botDeleted","id":"b","rev":9}}),
        );
        s.complete(&reply(2,json!({"entries":[{"id":"e","botId":"b","kind":"user","data":{"text":"late"},"rev":2}]})));
        s.apply(
            "c1",
            &json!({"id":5,"ev":{"type":"bot","bot":{"id":"b","rev":1}}}),
        );
        assert!(!s.bots.contains_key("b"));
        assert!(s.entries.is_empty());
        assert!(s.selected.is_none());
    }
}
