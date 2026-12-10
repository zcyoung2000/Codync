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
    Review,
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
            Self::Review => "review",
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
            Self::Review => "核对 Host 当前设置",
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
    last_unconfirmed_request: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Review {
    session: u64,
    bot_id: String,
    generation: u64,
    original_id: u64,
    read_id: Option<u64>,
    reading: bool,
    result: Option<Result<codync_nshm::bot_config_read::Observation, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewView {
    pub session: u64,
    pub bot_id: String,
    pub message: String,
    pub can_read: bool,
    pub can_continue: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actions {
    rows: BTreeMap<String, RowState>,
    review: Option<Review>,
    review_generation: u64,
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
                "此 Bot 的行配置仍在等待确认或结果未知；请从该行菜单核对 Host 当前设置，再明确选择继续。当前草稿已保留。",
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
            .map(|row| match row.last_unconfirmed_request {
                Some(id) => format!(
                    "{} 历史操作 #{id} 仍未确认，曾由用户选择按 Host 当前设置恢复。",
                    row.notice
                ),
                None => row.notice.clone(),
            })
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
        if self
            .rows
            .get(bot_id)
            .and_then(|row| row.pending.as_ref())
            .is_some_and(|pending| pending.unknown)
        {
            actions.push(Action::Review);
        }
        if row.config["kind"] != "group" {
            actions.push(Action::Template);
        }
        actions
            .into_iter()
            .map(|action| Entry {
                action,
                enabled: action == Action::Review
                    || available
                        && (!(action.is_update() || action == Action::Edit)
                            || !self.blocked(bot_id)),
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
        if action == Action::Review {
            let row = self.rows.get(bot_id).ok_or("没有待核对操作")?;
            let pending = row
                .pending
                .as_ref()
                .filter(|pending| pending.unknown)
                .ok_or("此操作仍在等待结果，尚不能核对恢复")?;
            self.review_generation = self.review_generation.saturating_add(1);
            self.review = Some(Review {
                session: self.review_generation,
                bot_id: bot_id.into(),
                generation: row.generation,
                original_id: pending.request_id,
                read_id: None,
                reading: false,
                result: None,
            });
            return Ok(Effect::None);
        }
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
        if pending.unknown {
            return None;
        }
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
                    "{label}结果未知；此 Bot 的固定/隐藏及配置编辑暂停。请从行菜单选择「核对 Host 当前设置」；不会自动重发，也不把相同值视为原请求成功。{}",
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

    pub fn review_view(&self, snapshot: &Snapshot) -> Option<ReviewView> {
        let review = self.review.as_ref()?;
        let valid = self.review_matches(review);
        let mut message = format!(
            "Bot {} · 原操作 #{} 结果仍未确认。",
            review.bot_id, review.original_id
        );
        let mut can_continue = false;
        if review.reading {
            message.push_str("正在新建只读请求，等待 Host 完整快照；不会修改设置。");
        } else if let Some(result) = &review.result {
            match result {
                Err(reason) => {
                    message.push_str(&format!("读取失败：{reason}。可显式重试，原状态保留。"))
                }
                Ok(observation) => match &observation.bot {
                    None => message.push_str(
                        "本次 Host 完整快照中该 Bot 已删除或不存在；不能解锁另一个 Bot。",
                    ),
                    Some(bot) => {
                        let show = |field| match flag(&bot.config, field) {
                            Some(true) => "是",
                            Some(false) => "否",
                            None => "未知格式",
                        };
                        message.push_str(&format!("已重新读取：固定={}，隐藏={}（快照 rev {}）。同值不证明原操作成功；稍后远端写入仍可能改变设置。", show("pinned"), show("hidden"), observation.revision));
                        if let Some(current) =
                            snapshot.bots.iter().find(|row| row.id == review.bot_id)
                            && current.config["rev"]
                                .as_i64()
                                .zip(bot.config["rev"].as_i64())
                                .is_some_and(|(current, read)| current > read)
                        {
                            let value = |field| match flag(&current.config, field) {
                                Some(true) => "是",
                                Some(false) => "否",
                                None => "未知格式",
                            };
                            message.push_str(&format!("后续 Host 事件已更新为：固定={}，隐藏={}；继续将以该当前状态为准。", value("pinned"), value("hidden")));
                        }
                        match self.continuation_ready(snapshot, review) {
                            Ok(()) => can_continue = valid,
                            Err(reason) => message.push_str(&format!("暂不能继续：{reason}。")),
                        }
                    }
                },
            }
        } else {
            message.push_str("请显式读取当前配置；旧缓存和已有 SSE 不作为本次核对凭据。");
        }
        if !snapshot.online {
            message.push_str("Host 当前离线，恢复连接后可重试。");
        }
        if !valid {
            message.push_str("原核对已过期，请取消后重新打开目标行核对。");
        }
        Some(ReviewView {
            session: review.session,
            bot_id: review.bot_id.clone(),
            message,
            can_read: valid && snapshot.online && !review.reading,
            can_continue,
        })
    }

    fn review_matches(&self, review: &Review) -> bool {
        self.rows.get(&review.bot_id).is_some_and(|row| {
            row.generation == review.generation
                && row.pending.as_ref().is_some_and(|pending| {
                    pending.unknown && pending.request_id == review.original_id
                })
        })
    }

    pub fn begin_read(
        &mut self,
        snapshot: &Snapshot,
        session: u64,
        editing_same_bot: bool,
        dispatch: impl FnOnce(String) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<(), String> {
        let review = self.review.as_ref().ok_or("没有核对目标")?;
        if review.session != session
            || editing_same_bot
            || !self.review_matches(review)
            || review.reading
            || !snapshot.online
        {
            return Err("核对目标已变化、读取正在进行或 Host 离线；未发送读取。".into());
        }
        let request = dispatch(review.bot_id.clone());
        let review = self.review.as_mut().expect("validated review");
        let id = match request {
            Ok(id) => id,
            Err(error) => {
                let reason = error.message().to_owned();
                review.read_id = None;
                review.result = Some(Err(reason.clone()));
                return Err(reason);
            }
        };
        review.read_id = Some(id);
        review.reading = true;
        review.result = None;
        Ok(())
    }

    pub fn resolve_read(
        &mut self,
        receipt: &ApiActionReceipt,
        result: Option<&Result<codync_nshm::bot_config_read::Observation, String>>,
    ) -> bool {
        let Some(review) = &self.review else {
            return false;
        };
        if !self.review_matches(review)
            || !review.reading
            || review.read_id != Some(receipt.id)
            || receipt.target_bot_id.as_deref() != Some(review.bot_id.as_str())
            || receipt.label != codync_nshm::bot_config_read::LABEL
        {
            return false;
        }
        let result = match result {
            Some(Ok(observation))
                if receipt.outcome == ApiActionOutcome::Succeeded
                    && observation
                        .bot
                        .as_ref()
                        .is_none_or(|bot| bot.id == review.bot_id) =>
            {
                Ok(observation.clone())
            }
            Some(Err(reason)) => Err(reason.clone()),
            _ => Err("本次读取缺少匹配的完整结果；未使用旧快照代替".into()),
        };
        let review = self.review.as_mut().expect("matched review");
        review.result = Some(result);
        review.reading = false;
        true
    }

    fn continuation_ready(&self, snapshot: &Snapshot, review: &Review) -> Result<(), String> {
        let observation = review
            .result
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .ok_or("请先完成新读取")?;
        let observed = observation.bot.as_ref().ok_or("该 Bot 已不存在")?;
        let current = bot(snapshot, &review.bot_id)?;
        if flag(&observed.config, "pinned").is_none()
            || flag(&observed.config, "hidden").is_none()
            || flag(&current.config, "pinned").is_none()
            || flag(&current.config, "hidden").is_none()
        {
            return Err("Host 设置格式无法确认，请重新核对".into());
        }
        if current.config["rev"]
            .as_i64()
            .zip(observed.config["rev"].as_i64())
            .is_none_or(|(current, read)| current < read)
        {
            return Err("当前 Bot 尚未同步本次读取版本，请重新核对".into());
        }
        Ok(())
    }

    pub fn continue_with_host(
        &mut self,
        snapshot: &Snapshot,
        session: u64,
        editing_same_bot: bool,
    ) -> Result<String, String> {
        let review = self.review.as_ref().ok_or("没有核对目标")?;
        if review.session != session
            || editing_same_bot
            || !self.review_matches(review)
            || review.reading
        {
            return Err("原核对已过期或此 Bot 正在编辑；草稿已保留".into());
        }
        self.continuation_ready(snapshot, review)?;
        let row = self.rows.get_mut(&review.bot_id).expect("matched row");
        row.pending = None;
        row.last_unconfirmed_request = Some(review.original_id);
        row.generation = row.generation.saturating_add(1);
        row.notice = format!(
            "已选择按 Host 当前设置继续；原操作 #{} 的结果仍未确认。未重复写入，后续 Host 事件仍会更新设置。",
            review.original_id
        );
        let notice = row.notice.clone();
        self.review = None;
        Ok(notice)
    }

    pub fn cancel_review(&mut self, session: u64) {
        if self
            .review
            .as_ref()
            .is_some_and(|review| review.session == session)
        {
            self.review = None;
        }
    }
}

#[cfg(test)]
#[path = "bot_row_actions_tests.rs"]
mod tests;
