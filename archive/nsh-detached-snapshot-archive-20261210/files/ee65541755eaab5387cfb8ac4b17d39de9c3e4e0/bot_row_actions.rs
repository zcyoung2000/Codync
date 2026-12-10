use codync_nshm::{
    ApiActionAdmissionError, ApiActionOutcome, ApiActionReceipt, BotSummary, Snapshot,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pin(bool),
    Hide(bool),
    Edit,
    Template,
}

impl Action {
    pub fn key(self) -> &'static str {
        match self {
            Self::Pin(true) => "pin",
            Self::Pin(false) => "unpin",
            Self::Hide(true) => "hide",
            Self::Hide(false) => "unhide",
            Self::Edit => "settings",
            Self::Template => "template",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pin(true) => "固定 Bot",
            Self::Pin(false) => "取消固定 Bot",
            Self::Hide(true) => "隐藏 Bot",
            Self::Hide(false) => "取消隐藏 Bot",
            Self::Edit => "编辑 Bot",
            Self::Template => "以此 Bot 为模板新建",
        }
    }

    pub fn is_update(self) -> bool {
        matches!(self, Self::Pin(_) | Self::Hide(_))
    }

    fn change(self) -> Option<(&'static str, bool)> {
        match self {
            Self::Pin(value) => Some(("pinned", value)),
            Self::Hide(value) => Some(("hidden", value)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub action: Action,
    pub enabled: bool,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    None,
    Submitted,
    Edit(BotSummary),
    Template(Value),
}

pub fn guard_route(
    effect: &Effect,
    settings_saving: bool,
    form_pending: bool,
) -> Result<(), &'static str> {
    match effect {
        Effect::Edit(bot) if bot.config["kind"] != "group" && settings_saving => {
            Err("Bot 设置仍在保存；收到本次结果后再打开其他设置，当前草稿已保留。")
        }
        Effect::Edit(bot) if bot.config["kind"] == "group" && form_pending => {
            Err("Bot 表单仍在提交或结果未知；请先处理原表单，当前草稿已保留。")
        }
        Effect::Template(_) if form_pending => {
            Err("Bot 表单仍在提交或结果未知；请先处理原表单，当前草稿已保留。")
        }
        _ => Ok(()),
    }
}

pub fn guard_editor(action: Action, editing_same_bot: bool) -> Result<(), &'static str> {
    if action.is_update() && editing_same_bot {
        Err("请先完成或取消此 Bot 的配置编辑，再修改固定/隐藏状态；当前草稿已保留。")
    } else {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    request_id: u64,
    generation: u64,
    action: Action,
    unknown: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RowState {
    generation: u64,
    pending: Option<Pending>,
    notice: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    rows: BTreeMap<String, RowState>,
}

fn bot<'a>(snapshot: &'a Snapshot, bot_id: &str) -> Result<&'a BotSummary, &'static str> {
    let bot = snapshot
        .bots
        .iter()
        .find(|bot| bot.id == bot_id && !bot_id.is_empty())
        .ok_or("此 Bot 已不存在；操作未发送。")?;
    if !snapshot.online || bot.config["offline"] == true || bot.status == "offline" {
        return Err("此 Bot 当前离线；操作未发送。");
    }
    if !bot.config.is_object() || bot.config["deleted"] == true {
        return Err("此 Bot 配置已失效；操作未发送。");
    }
    Ok(bot)
}

fn flag(config: &Value, name: &str) -> Option<bool> {
    match config.get(name) {
        None => Some(false),
        Some(value) => value.as_bool(),
    }
}

fn can_hide(config: &Value) -> bool {
    flag(config, "lead") == Some(false)
}

impl Actions {
    pub fn configuration_ready(&self, bot_id: &str) -> Result<(), &'static str> {
        if self.blocked(bot_id) {
            Err(
                "此 Bot 的行配置仍在等待确认或结果未知；编辑配置可能覆盖旧值，因此暂不打开。请先核对 Host；本版没有 Unknown 解锁入口。",
            )
        } else {
            Ok(())
        }
    }

    pub fn blocked(&self, bot_id: &str) -> bool {
        self.rows
            .get(bot_id)
            .is_some_and(|row| row.pending.is_some())
    }

    pub fn notice(&self, bot_id: &str) -> String {
        self.rows
            .get(bot_id)
            .map(|row| row.notice.clone())
            .unwrap_or_default()
    }

    pub fn menu(&self, snapshot: &Snapshot, bot_id: &str) -> Vec<Entry> {
        let Some(row) = snapshot.bots.iter().find(|row| row.id == bot_id) else {
            return Vec::new();
        };
        let available = bot(snapshot, bot_id).is_ok();
        let mut actions = Vec::new();
        if let Some(pinned) = flag(&row.config, "pinned") {
            actions.push(Action::Pin(!pinned));
        }
        if let Some(hidden) = flag(&row.config, "hidden")
            && (hidden || can_hide(&row.config))
        {
            actions.push(Action::Hide(!hidden));
        }
        actions.push(Action::Edit);
        if row.config["kind"] != "group" {
            actions.push(Action::Template);
        }
        actions
            .into_iter()
            .map(|action| Entry {
                action,
                enabled: available
                    && (!(action.is_update() || action == Action::Edit) || !self.blocked(bot_id)),
            })
            .collect()
    }

    pub fn activate(
        &mut self,
        snapshot: &Snapshot,
        bot_id: &str,
        action: Option<Action>,
        dispatch: impl FnOnce(&str, Value, &str) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<Effect, String> {
        let Some(action) = action else {
            return Ok(Effect::None);
        };
        let bot = bot(snapshot, bot_id)?;
        if action == Action::Edit {
            self.configuration_ready(bot_id)?;
            return Ok(Effect::Edit(bot.clone()));
        }
        if action == Action::Template {
            let mut draft =
                crate::bot_template::decode(&crate::bot_template::encode(&bot.config)?)?;
            draft["name"] = json!(format!("{} 副本", bot.name));
            return Ok(Effect::Template(draft));
        }
        if self.blocked(bot_id) {
            return Err("此 Bot 的行操作尚未确认；不会重复发送，请先核对 Host。".into());
        }
        if action == Action::Hide(true) && !can_hide(&bot.config) {
            return Err("主 Bot 不能从侧栏隐藏。".into());
        }
        let (field, value) = action.change().expect("row configuration action");
        let current = flag(&bot.config, field).ok_or("Host 返回了未知设置格式；操作未发送。")?;
        if current == value {
            return Err("此设置已变化；请重新打开该 Bot 的菜单。".into());
        }
        let mut body = json!({"id":bot.id});
        body[field] = json!(value);
        let row = self.rows.entry(bot_id.into()).or_default();
        row.generation = row.generation.saturating_add(1);
        let request_id = dispatch("updateBot", body, action.label())
            .map_err(|error| error.message().to_owned())?;
        row.pending = Some(Pending {
            request_id,
            generation: row.generation,
            action,
            unknown: false,
        });
        row.notice = format!("{}已提交，等待 Host 确认。", action.label());
        Ok(Effect::Submitted)
    }

    pub fn resolve(&mut self, receipt: &ApiActionReceipt) -> Option<String> {
        let row = self.rows.get_mut(receipt.target_bot_id.as_deref()?)?;
        let pending = row.pending.as_ref()?;
        if pending.request_id != receipt.id
            || pending.generation != row.generation
            || receipt.label != pending.action.label()
        {
            return None;
        }
        let label = pending.action.label();
        match receipt.outcome {
            ApiActionOutcome::Unknown => {
                row.pending.as_mut().expect("matched pending").unknown = true;
                row.notice = format!(
                    "{label}结果未知；此 Bot 的固定/隐藏及配置编辑在本次会话暂停，请在 Host 核对。本版暂无核对后解锁入口，不会自动重发，也不把刷新后的相同值视为成功。{}",
                    receipt.message
                );
            }
            ApiActionOutcome::Rejected | ApiActionOutcome::NotSent => {
                row.pending = None;
                row.notice = format!(
                    "{label}未完成，未在本地更改配置；可重试。{}",
                    receipt.message
                );
            }
            ApiActionOutcome::Succeeded => {
                row.pending = None;
                row.notice = format!("{label}已由 Host 确认。{}", receipt.message);
            }
        }
        Some(row.notice.clone())
    }
}

#[cfg(test)]
#[path = "bot_row_actions_tests.rs"]
mod tests;
