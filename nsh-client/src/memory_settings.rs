use codync_nshm::{ApiActionOutcome, ApiActionReceipt, Runtime, Snapshot};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::{collections::BTreeMap, rc::Rc};

pub(crate) const SHARED_LABEL: &str = "Memory 共享记忆设置";
pub(crate) const HARNESS_LABEL: &str = "Memory Harness 记忆设置";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Field {
    Shared,
    Harness,
}

impl Field {
    pub fn key(self) -> &'static str {
        match self {
            Self::Shared => "sharedMemory",
            Self::Harness => "harnessMemory",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Shared => SHARED_LABEL,
            Self::Harness => HARNESS_LABEL,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Context {
    pub bot_id: String,
    pub backend: String,
    pub folder: String,
    pub shared: Option<bool>,
    pub harness: Option<bool>,
    pub harness_shared: bool,
}

impl Context {
    fn from_snapshot(snapshot: &Snapshot) -> Option<Self> {
        let bot = snapshot
            .bots
            .iter()
            .find(|bot| Some(&bot.id) == snapshot.selected_bot.as_ref())?;
        if bot.config["deleted"] == true
            || bot.config["kind"] == "group"
            || bot.config["kind"] == "thread"
            || bot.backend == "group"
            || bot.config["offline"] == true
            || bot.status == "offline"
        {
            return None;
        }
        Some(Self {
            bot_id: bot.id.clone(),
            backend: bot.backend.clone(),
            folder: bot.config["cwd"].as_str().unwrap_or_default().into(),
            shared: bot.config["sharedMemory"].as_bool(),
            harness: bot.config["harnessMemory"].as_bool(),
            harness_shared: bot.config["harnessMemoryShared"] == true,
        })
    }

    fn same_selection(&self, other: &Self) -> bool {
        self.bot_id == other.bot_id
            && self.backend == other.backend
            && self.folder == other.folder
            && self.harness.is_some() == other.harness.is_some()
            && self.harness_shared == other.harness_shared
    }

    pub fn value(&self, field: Field) -> Option<bool> {
        match field {
            Field::Shared => self.shared,
            Field::Harness => self.harness,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Intent {
    pub context: Context,
    pub generation: u64,
    pub field: Field,
    pub previous: bool,
    pub target: bool,
}

impl Intent {
    pub fn payload(&self) -> Value {
        let mut payload = json!({"id": self.context.bot_id});
        payload[self.field.key()] = json!(self.target);
        payload
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attempt {
    id: u64,
    intent: Intent,
    unknown: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub context: Option<Context>,
    pub notice: String,
    generation: u64,
    online: bool,
    active: bool,
    attempts: BTreeMap<(String, Field), Attempt>,
}

impl State {
    pub fn observe(&mut self, snapshot: &Snapshot, active: bool) {
        let context = Context::from_snapshot(snapshot);
        let same = match (&self.context, &context) {
            (Some(previous), Some(next)) => previous.same_selection(next),
            (None, None) => true,
            _ => false,
        };
        if !same || self.active != active || self.online != snapshot.online {
            self.generation = self.generation.saturating_add(1);
            self.notice.clear();
        }
        self.context = context;
        self.active = active;
        self.online = snapshot.online;
    }

    pub fn intent(&self, field: Field) -> Option<Intent> {
        if !self.active || !self.online {
            return None;
        }
        let context = self.context.as_ref()?;
        if self.attempts.contains_key(&(context.bot_id.clone(), field)) {
            return None;
        }
        let previous = context.value(field)?;
        Some(Intent {
            context: context.clone(),
            generation: self.generation,
            field,
            previous,
            target: !previous,
        })
    }

    pub fn submit(
        &mut self,
        intent: Intent,
        snapshot: &Snapshot,
        active: bool,
        send: impl FnOnce(Value, &'static str) -> Result<u64, String>,
    ) -> Result<(), String> {
        self.observe(snapshot, active);
        let current = self
            .context
            .as_ref()
            .ok_or("目标 Bot 已离线、删除或不可设置；未发送。")?;
        if !self.active
            || !self.online
            || intent.generation != self.generation
            || !intent.context.same_selection(current)
            || current.value(intent.field) != Some(intent.previous)
            || intent.target == intent.previous
        {
            return Err("Memory 设置目标、状态或能力已变化；请核对当前面板后再操作。".into());
        }
        let key = (current.bot_id.clone(), intent.field);
        if self.attempts.contains_key(&key) {
            return Err("该设置仍在提交或结果未知；本次未重复发送。".into());
        }
        if self.attempts.len() >= 32 {
            return Err("待确认的 Memory 设置过多，请先核对已有操作。".into());
        }
        let id = send(intent.payload(), intent.field.label())?;
        if id == 0 {
            return Err("Memory 设置请求未获准入；未记录成功。".into());
        }
        self.attempts.insert(
            key,
            Attempt {
                id,
                intent,
                unknown: false,
            },
        );
        self.notice = "设置请求已提交，等待 Host 确认；显示值仍以 Host 为准。".into();
        Ok(())
    }

    pub fn receive(&mut self, receipt: &ApiActionReceipt) -> bool {
        let Some(key) = self.attempts.iter().find_map(|(key, attempt)| {
            (attempt.id == receipt.id && attempt.intent.field.label() == receipt.label)
                .then(|| key.clone())
        }) else {
            return false;
        };
        let Some(attempt) = self.attempts.get(&key).cloned() else {
            return false;
        };
        let identity_matches =
            receipt.target_bot_id.as_deref() == Some(attempt.intent.context.bot_id.as_str());
        let unknown = !identity_matches || receipt.outcome == ApiActionOutcome::Unknown;
        if unknown {
            if let Some(pending) = self.attempts.get_mut(&key) {
                pending.unknown = true;
            }
        } else {
            self.attempts.remove(&key);
        }
        let current = self.active
            && attempt.intent.generation == self.generation
            && self
                .context
                .as_ref()
                .is_some_and(|context| context.same_selection(&attempt.intent.context));
        if current {
            self.notice = if !identity_matches {
                "Memory 设置回执的 Bot 身份不匹配；结果未知，未解除防重锁。".into()
            } else {
                match receipt.outcome {
                    ApiActionOutcome::Succeeded => {
                        "Host 已确认设置请求；开关显示以 Host 当前同步值为准。".into()
                    }
                    ApiActionOutcome::Rejected => {
                        "Host 拒绝此设置；未更改显示值，可核对能力后手动重试。".into()
                    }
                    ApiActionOutcome::NotSent => {
                        "设置请求未发送；未更改显示值，可检查连接后手动重试。".into()
                    }
                    ApiActionOutcome::Unknown => {
                        "设置结果未知；请先核对 Host 当前设置。没有自动重发，防重锁仍保留。".into()
                    }
                }
            };
        }
        true
    }

    pub fn status(&self, field: Field) -> Option<(u64, bool)> {
        let context = self.context.as_ref()?;
        self.attempts
            .get(&(context.bot_id.clone(), field))
            .map(|attempt| (attempt.id, attempt.unknown))
    }

    pub fn unlock(&mut self, intent: &Intent, request_id: u64) -> bool {
        if !self.active
            || !self.online
            || intent.generation != self.generation
            || !self
                .context
                .as_ref()
                .is_some_and(|context| context.same_selection(&intent.context))
        {
            return false;
        }
        let key = (intent.context.bot_id.clone(), intent.field);
        if self
            .attempts
            .get(&key)
            .is_some_and(|attempt| attempt.id == request_id && attempt.unknown)
        {
            self.attempts.remove(&key);
            self.notice = "已按你的确认解除本次防重锁；这不证明原请求成功，也没有重发。".into();
            true
        } else {
            false
        }
    }

    fn unlock_intent(&self, field: Field) -> Option<Intent> {
        let context = self.context.as_ref()?;
        let attempt = self.attempts.get(&(context.bot_id.clone(), field))?;
        attempt.unknown.then(|| Intent {
            context: context.clone(),
            generation: self.generation,
            ..attempt.intent.clone()
        })
    }
}

#[derive(Clone)]
pub(crate) struct Controls {
    runtime: Runtime,
    pub state: Signal<State>,
    active: Rc<dyn Fn() -> bool>,
}

impl Controls {
    pub fn new(runtime: Runtime, active: impl Fn() -> bool + 'static) -> Self {
        Self {
            runtime,
            state: signal(State::default()),
            active: Rc::new(active),
        }
    }

    pub fn observe(&self, snapshot: &Snapshot) {
        let mut next = self.state.get_untracked();
        next.observe(snapshot, (self.active)());
        if next != self.state.get_untracked() {
            self.state.set(next);
        }
    }

    pub fn receive(&self, receipt: &ApiActionReceipt) {
        self.observe(&self.runtime.snapshot());
        let mut next = self.state.get_untracked();
        if next.receive(receipt) {
            self.state.set(next);
        }
    }

    pub fn submit(&self, intent: Intent) {
        let snapshot = self.runtime.snapshot();
        let mut next = self.state.get_untracked();
        if let Err(error) = next.submit(intent, &snapshot, (self.active)(), |body, label| {
            self.runtime
                .try_tracked_api_action("updateBot", body, label)
                .map_err(|error| error.message().into())
        }) {
            next.notice = error;
        }
        self.state.set(next);
    }

    pub fn confirm_unlock(&self, field: Field) {
        self.observe(&self.runtime.snapshot());
        let model = self.state.get_untracked();
        let Some(intent) = model.unlock_intent(field) else {
            return;
        };
        let Some((request_id, true)) = model.status(field) else {
            return;
        };
        let controls = self.clone();
        spawn(async move {
            let confirmed = match nsh_base::alert_dialog()
                .title("解除 Memory 设置防重锁？")
                .description("请先到 Bot 设置核对 Host 当前值。解除只清除这次本机防重锁，不证明原请求成功，不会重发或修改 Host。")
                .cancel("cancel", "取消")
                .action("unlock", "我已核对，解除防重锁")
                .show().await {
                    Ok(result) => result.action.as_deref() == Some("unlock"),
                    Err(_) => false,
                };
            if confirmed {
                controls.observe(&controls.runtime.snapshot());
                controls.state.update(|model| {
                    model.unlock(&intent, request_id);
                });
            }
        });
    }
}

pub(crate) fn encode_fields(extra: &Value, payload: &mut Value) {
    for key in ["sharedMemory", "harnessMemory"] {
        let same_harness = extra["backend"].as_str().is_some()
            && extra["backend"] == payload["backend"]
            && extra["cwd"] == payload["cwd"];
        if let Some(value) = extra[key]
            .as_bool()
            .filter(|_| key != "harnessMemory" || same_harness)
        {
            payload[key] = json!(value);
        } else if let Some(object) = payload.as_object_mut() {
            object.remove(key);
        }
    }
}

pub(crate) fn editor_fields(
    extra: Signal<Value>,
    backend: Signal<String>,
    folder: Signal<String>,
) -> impl IntoElement {
    dynamic(move || {
        let draft = extra.get();
        let current_backend = backend.get();
        let current_folder = folder.get();
        let same_harness = draft["backend"].as_str() == Some(current_backend.as_str())
            && draft["cwd"].as_str() == Some(current_folder.as_str());
        let mut fields = view().gap_2();
        for (field, label) in [
            (Field::Shared, "共享记忆"),
            (Field::Harness, "Harness 记忆"),
        ] {
            if field == Field::Harness && !same_harness {
                fields = fields.child(
                    text("Agent 或目录已编辑；保存并重新打开后才能核对 Harness 记忆能力。")
                        .text_xs(),
                );
                continue;
            }
            if let Some(enabled) = draft[field.key()].as_bool() {
                fields = fields.child(crate::action_button(
                    format!("{label}：{}", if enabled { "开启" } else { "关闭" }),
                    format!("Bot 设置:{label}"),
                    move || {
                        extra.update(|draft| {
                            draft[field.key()] = json!(!enabled);
                        })
                    },
                ));
            } else if field == Field::Harness && draft["harnessMemoryShared"] == true {
                fields =
                    fields.child(text("Harness 记忆：所有会话共享，不能按 Bot 关闭。").text_xs());
            } else {
                fields = fields.child(text(format!("{label}：Host 未提供可切换能力。")).text_xs());
            }
        }
        fields.into_element()
    })
}

#[cfg(test)]
#[path = "memory_settings_tests.rs"]
mod tests;
