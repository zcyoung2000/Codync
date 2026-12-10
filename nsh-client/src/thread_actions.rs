use codync_nshm::thread_actions::{
    drop_allowed, normalized_title, rename_allowed, task, task_by_id,
};
use codync_nshm::{
    ApiActionAdmissionError, ApiActionOutcome, ApiActionReceipt, Snapshot, ThreadSelection,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Key = (String, String);

fn key(target: &ThreadSelection) -> Key {
    (target.bot_id.clone(), target.task_id.clone())
}

pub fn bot_drop_allowed(snapshot: &Snapshot, target: &ThreadSelection) -> Result<(), &'static str> {
    if snapshot.selected_bot.as_deref() != Some(target.bot_id.as_str()) {
        return Err("当前 Bot 已变化；本次移出操作未发送。");
    }
    let current = crate::bot_task_actions::target_for(snapshot, &target.bot_id, &target.task_id)?;
    if current != *target {
        return Err("此工作任务的线程已变化，请重新确认。");
    }
    drop_allowed(snapshot, target)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    Rename(String),
    Drop,
}

impl Operation {
    pub fn method(&self) -> &'static str {
        match self {
            Self::Rename(_) => "renameWork",
            Self::Drop => "dropWork",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Rename(_) => "重命名线程",
            Self::Drop => "移出工作列表",
        }
    }

    pub fn body(&self, target: &ThreadSelection) -> Value {
        let mut body = json!({"botId":target.bot_id,"taskId":target.task_id});
        if let Self::Rename(title) = self {
            body["title"] = json!(title);
        }
        body
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    id: u64,
    revision: u64,
    operation: Operation,
    unknown: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Editor {
    pub open: bool,
    pub title: String,
    pub notice: String,
    revision: u64,
    pending: Option<Pending>,
}

impl Editor {
    pub fn blocked(&self) -> bool {
        self.pending.is_some()
    }
    pub fn unknown(&self) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.unknown)
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Actions {
    editors: BTreeMap<Key, Editor>,
}

impl Actions {
    pub fn editor(&self, target: &ThreadSelection) -> Editor {
        self.editors.get(&key(target)).cloned().unwrap_or_default()
    }

    pub fn begin(
        &mut self,
        snapshot: &Snapshot,
        target: &ThreadSelection,
    ) -> Result<(), &'static str> {
        rename_allowed(snapshot, target)?;
        let editor = self.editors.entry(key(target)).or_default();
        if editor.blocked() {
            return Err("此任务有待确认操作；请先核对结果。");
        }
        editor.open = true;
        editor.title = task(snapshot, target)
            .and_then(|task| task["title"].as_str().map(str::to_owned))
            .unwrap_or_default();
        editor.revision = editor.revision.saturating_add(1);
        editor.notice.clear();
        Ok(())
    }

    pub fn edit(&mut self, target: &ThreadSelection, value: String) {
        let editor = self.editors.entry(key(target)).or_default();
        editor.title = value;
        editor.revision = editor.revision.saturating_add(1);
    }

    pub fn cancel(&mut self, target: &ThreadSelection) {
        let editor = self.editors.entry(key(target)).or_default();
        editor.open = false;
        editor.revision = editor.revision.saturating_add(1);
        if !editor.blocked() {
            editor.title.clear();
            editor.notice.clear();
        }
    }

    pub fn report(&mut self, target: &ThreadSelection, message: String) {
        self.editors.entry(key(target)).or_default().notice = message;
    }

    pub fn confirm_drop(
        &mut self,
        snapshot: &Snapshot,
        target: &ThreadSelection,
        confirmed: bool,
        dispatch: impl FnOnce(&str, Value, &str) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<(), String> {
        if !confirmed {
            return Ok(());
        }
        self.submit(snapshot, target, Operation::Drop, dispatch)
    }

    pub fn submit(
        &mut self,
        snapshot: &Snapshot,
        target: &ThreadSelection,
        operation: Operation,
        dispatch: impl FnOnce(&str, Value, &str) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<(), String> {
        if snapshot.selected_thread.as_ref() != Some(target) {
            return Err("当前线程已变化；本次操作未发送。".into());
        }
        self.submit_operation(snapshot, target, operation, dispatch)
    }

    pub fn confirm_bot_drop(
        &mut self,
        snapshot: &Snapshot,
        target: &ThreadSelection,
        confirmed: bool,
        dispatch: impl FnOnce(&str, Value, &str) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<(), String> {
        if !confirmed {
            return Ok(());
        }
        bot_drop_allowed(snapshot, target)?;
        self.submit_operation(snapshot, target, Operation::Drop, dispatch)
    }

    fn submit_operation(
        &mut self,
        snapshot: &Snapshot,
        target: &ThreadSelection,
        operation: Operation,
        dispatch: impl FnOnce(&str, Value, &str) -> Result<u64, ApiActionAdmissionError>,
    ) -> Result<(), String> {
        let editor = self.editors.entry(key(target)).or_default();
        if editor.blocked() {
            return Err("此任务的操作结果尚未确认；请刷新核对，避免重复发送。".into());
        }
        let operation = match operation {
            Operation::Rename(title) => {
                rename_allowed(snapshot, target)?;
                Operation::Rename(normalized_title(&title)?)
            }
            Operation::Drop => {
                drop_allowed(snapshot, target)?;
                Operation::Drop
            }
        };
        let id = dispatch(
            operation.method(),
            operation.body(target),
            operation.label(),
        )
        .map_err(|error| error.message().to_owned())?;
        editor.pending = Some(Pending {
            id,
            revision: editor.revision,
            operation,
            unknown: false,
        });
        editor.notice = "请求已提交，正在等待 Host 确认；当前内容已保留。".into();
        Ok(())
    }

    pub fn resolve(&mut self, receipt: &ApiActionReceipt) -> bool {
        for ((bot_id, _), editor) in &mut self.editors {
            let Some(pending) = &editor.pending else {
                continue;
            };
            if receipt.id != pending.id
                || receipt.label != pending.operation.label()
                || receipt.target_bot_id.as_deref() != Some(bot_id.as_str())
            {
                continue;
            }
            match receipt.outcome {
                ApiActionOutcome::Unknown => {
                    editor.pending.as_mut().expect("pending operation").unknown = true;
                    editor.notice = format!(
                        "操作结果未知；请刷新工作列表核对，未确认前不能重复提交。{}",
                        receipt.message
                    );
                }
                ApiActionOutcome::Succeeded => {
                    if pending.revision == editor.revision {
                        editor.open = false;
                    }
                    editor.notice = if pending.revision == editor.revision {
                        format!("{}已确认。", pending.operation.label())
                    } else {
                        "先前操作已确认；当前是修改后的新草稿，尚未保存。".into()
                    };
                    editor.pending = None;
                }
                ApiActionOutcome::NotSent | ApiActionOutcome::Rejected => {
                    editor.notice = format!(
                        "操作未完成，输入与线程已保留，可修正后重试。{}",
                        receipt.message
                    );
                    editor.pending = None;
                }
            }
            return true;
        }
        false
    }

    pub fn review(&mut self, snapshot: &Snapshot, target: &ThreadSelection) {
        let editor = self.editors.entry(key(target)).or_default();
        let Some(pending) = editor.pending.as_ref().filter(|pending| pending.unknown) else {
            return;
        };
        let current = task_by_id(snapshot, &target.bot_id, &target.task_id);
        let confirmed = match &pending.operation {
            Operation::Rename(title) => current.is_some_and(|task| task["title"] == *title),
            Operation::Drop => current.is_none(),
        };
        if confirmed {
            if pending.revision == editor.revision {
                editor.open = false;
            }
            editor.pending = None;
            editor.notice =
                "当前工作列表已与请求目标一致，已解除重复提交保护；没有重发请求。".into();
        } else {
            editor.notice =
                "当前列表尚不能确认该操作。请等待同步后再次核对；没有重发请求，输入已保留。".into();
        }
    }
}

#[cfg(test)]
#[path = "thread_actions_tests.rs"]
mod tests;
