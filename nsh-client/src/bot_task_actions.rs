use crate::thread_actions::{Actions, bot_drop_allowed};
use codync_nshm::{ApiActionAdmissionError, Snapshot, ThreadSelection};
use nsh_base::{alert_dialog, theme};
use nsh_core::prelude::*;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmation {
    pub target: ThreadSelection,
    pub title: String,
    generation: u64,
    selection_generation: u64,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Confirmations {
    generation: u64,
    current: Option<Confirmation>,
}

pub fn target_for(
    snapshot: &Snapshot,
    bot_id: &str,
    task_id: &str,
) -> Result<ThreadSelection, &'static str> {
    if bot_id.is_empty() || task_id.is_empty() {
        return Err("缺少所属 Bot 或工作任务身份；本次操作未发送。");
    }
    let bot = snapshot
        .bots
        .iter()
        .find(|bot| bot.id == bot_id)
        .ok_or("此 Bot 已不在当前列表中。");
    let bot = bot?;
    let task = bot.config["work"]
        .as_array()
        .and_then(|tasks| tasks.iter().find(|task| task["id"] == task_id))
        .ok_or("此工作任务已变化或移出列表，请刷新核对。");
    let task = task?;
    Ok(ThreadSelection {
        bot_id: bot.id.clone(),
        task_id: task_id.into(),
        thread_id: task["thread"].as_str().unwrap_or_default().into(),
    })
}

impl Confirmations {
    pub fn is_open(&self) -> bool {
        self.current.is_some()
    }

    pub fn begin(
        &mut self,
        snapshot: &Snapshot,
        actions: &Actions,
        target: &ThreadSelection,
    ) -> Result<Confirmation, String> {
        if self.is_open() {
            return Err("请先完成或取消已打开的移出确认。".into());
        }
        bot_drop_allowed(snapshot, target)?;
        if actions.editor(target).blocked() {
            return Err("此任务有待确认操作；请先核对结果，不能重复发送。".into());
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("确认代次已耗尽；本次操作未发送。")?;
        let title = codync_nshm::thread_actions::task(snapshot, target)
            .and_then(|task| {
                task["title"]
                    .as_str()
                    .or_else(|| task["goal"].as_str())
                    .or_else(|| task["instruction"].as_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "工作任务".into());
        let confirmation = Confirmation {
            target: target.clone(),
            title,
            generation,
            selection_generation: snapshot.history_request_generation,
        };
        self.generation = generation;
        self.current = Some(confirmation.clone());
        Ok(confirmation)
    }

    pub fn finish(
        &mut self,
        snapshot: &Snapshot,
        actions: &mut Actions,
        confirmation: &Confirmation,
        confirmed: bool,
        details_current: bool,
        dispatch: impl FnOnce(&str, Value, &str) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<bool, String> {
        if self.current.as_ref() != Some(confirmation) {
            return Ok(false);
        }
        self.current = None;
        if !confirmed {
            return Ok(false);
        }
        if !details_current
            || snapshot.history_request_generation != confirmation.selection_generation
        {
            return Err("详情或聊天选择已变化；本次移出操作未发送，请重新确认。".into());
        }
        actions.confirm_bot_drop(snapshot, &confirmation.target, true, dispatch)?;
        Ok(true)
    }
}

pub fn render(
    runtime: codync_nshm::Runtime,
    snapshot: Signal<Snapshot>,
    actions: Signal<Actions>,
    confirmations: Signal<Confirmations>,
    bot_id: String,
    task_id: String,
    details_current: impl Fn() -> bool + Clone + 'static,
) -> AnyElement {
    let current = snapshot.get();
    let target = match target_for(&current, &bot_id, &task_id) {
        Ok(target) => target,
        Err(reason) => {
            return crate::disabled_action_button("移出列表", "工作任务已不可用", reason)
                .into_element();
        }
    };
    let editor = actions.with(|actions| actions.editor(&target));
    let allowed = bot_drop_allowed(&current, &target).is_ok()
        && !editor.blocked()
        && !confirmations.with(Confirmations::is_open);
    let notice = editor.notice;
    let mut panel = view().min_w_0().gap_1().child(crate::guarded_action_button(
        "移出列表",
        format!("移除工作任务:{bot_id}:{task_id}，保留聊天历史"),
        allowed,
        "此任务暂不能移出，或有尚未确认的操作。",
        move || {
            let mut state = confirmations.get_untracked();
            let current = runtime.snapshot();
            if !details_current() {
                return;
            }
            let confirmation = match state.begin(&current, &actions.get_untracked(), &target) {
                Ok(confirmation) => confirmation,
                Err(reason) => {
                    actions.update(|actions| actions.report(&target, reason));
                    return;
                }
            };
            confirmations.set(state);
            let runtime = runtime.clone();
            let details_current = details_current.clone();
            spawn(async move {
                let result = alert_dialog()
                    .title("移出工作列表")
                    .description(format!(
                        "将“{}”移出工作列表？聊天历史保留；排队任务会被取消，Host 可能回收该任务的临时目录或 worktree。不会删除 Bot 或其他任务。",
                        confirmation.title
                    ))
                    .cancel("cancel", "取消")
                    .action("drop", "移出")
                    .show()
                    .await;
                let confirmed = result
                    .ok()
                    .is_some_and(|result| result.action.as_deref() == Some("drop"));
                let mut state = confirmations.get_untracked();
                actions.update(|actions| {
                    if let Err(reason) = state.finish(
                        &runtime.snapshot(),
                        actions,
                        &confirmation,
                        confirmed,
                        details_current(),
                        |method, body, label| runtime.try_tracked_api_action(method, body, label),
                    ) {
                        actions.report(&confirmation.target, reason);
                    }
                });
                confirmations.set(state);
            });
        },
    ));
    if !notice.is_empty() {
        panel = panel.child(
            text(notice)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        );
    }
    panel.into_element()
}

#[cfg(test)]
#[path = "bot_task_actions_tests.rs"]
mod tests;
