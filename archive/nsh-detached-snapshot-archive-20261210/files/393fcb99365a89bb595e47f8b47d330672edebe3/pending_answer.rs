use super::*;
use codync_nshm::pending_answer::{Key, Target, blocked, validate};
use codync_nshm::{ApiActionOutcome, ApiActionReceipt, Snapshot};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Forms {
    editors: BTreeMap<Key, Editor>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Editor {
    version: Value,
    revision: u64,
    text: String,
    pending: Option<Submission>,
    notice: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Submission {
    id: u64,
    target: Target,
    revision: u64,
    text: String,
}

impl Forms {
    pub fn blocks_choice(&self, bot_id: &str, entry_id: &str) -> bool {
        self.editors
            .values()
            .filter_map(|editor| editor.pending.as_ref())
            .any(|pending| {
                pending.target.key.bot_id == bot_id && pending.target.key.entry_id == entry_id
            })
    }

    pub fn text(&self, target: &Target) -> String {
        self.editors
            .get(&target.key)
            .filter(|editor| editor.version == target.question_version)
            .map(|editor| editor.text.clone())
            .unwrap_or_default()
    }

    pub fn edit(&mut self, target: &Target, text: String) {
        let editor = self.editors.entry(target.key.clone()).or_default();
        editor.version = target.question_version.clone();
        editor.revision = editor.revision.saturating_add(1);
        editor.text = text;
    }

    pub fn clear(&mut self, target: &Target) {
        self.edit(target, String::new());
        self.editors.get_mut(&target.key).expect("editor").notice =
            "本问题的草稿已清空；没有发送、取消或重试远端回答。".into();
    }

    pub fn reason(&self, snapshot: &Snapshot, target: &Target) -> Option<String> {
        if self
            .editors
            .get(&target.key)
            .is_some_and(|editor| editor.pending.is_some())
        {
            return Some("此问题的回答仍在提交或待确认；编辑不会解除防重保护。".into());
        }
        validate(snapshot, target, &self.text(target))
            .err()
            .map(str::to_owned)
    }

    pub fn submit(
        &mut self,
        snapshot: &Snapshot,
        target: &Target,
        dispatch: impl FnOnce(Target, String) -> Result<u64, String>,
    ) -> Result<(), String> {
        if let Some(reason) = self.reason(snapshot, target) {
            return Err(reason);
        }
        let text = self.text(target);
        let id = dispatch(target.clone(), text.clone())?;
        let editor = self.editors.get_mut(&target.key).expect("nonempty editor");
        editor.pending = Some(Submission {
            id,
            target: target.clone(),
            revision: editor.revision,
            text,
        });
        editor.notice = "回答已排入本地提交；只有对应问题的 Host 事件确认后才清稿。".into();
        Ok(())
    }

    pub fn resolve(
        &mut self,
        id: u64,
        target: &Target,
        outcome: ApiActionOutcome,
        in_flight: bool,
        notice: &str,
    ) -> bool {
        let Some(editor) = self.editors.get_mut(&target.key) else {
            return false;
        };
        let Some(pending) = editor
            .pending
            .as_ref()
            .filter(|pending| pending.id == id && pending.target == *target)
        else {
            return false;
        };
        editor.notice = notice.into();
        if in_flight || outcome == ApiActionOutcome::Unknown {
            return false;
        }
        if outcome == ApiActionOutcome::Succeeded
            && editor.revision == pending.revision
            && editor.version == pending.target.question_version
            && editor.text == pending.text
        {
            editor.text.clear();
            editor.revision = editor.revision.saturating_add(1);
        }
        editor.pending = None;
        true
    }

    pub fn resolve_not_sent(&mut self, receipt: &ApiActionReceipt) {
        if receipt.label != codync_nshm::pending_answer::LABEL
            || !matches!(
                receipt.outcome,
                ApiActionOutcome::NotSent | ApiActionOutcome::Rejected
            )
        {
            return;
        }
        let target = self
            .editors
            .values()
            .filter_map(|editor| editor.pending.as_ref())
            .find(|pending| {
                pending.id == receipt.id
                    && receipt.target_bot_id.as_deref() == Some(&pending.target.key.bot_id)
            })
            .map(|pending| pending.target.clone());
        if let Some(target) = target {
            self.resolve(
                receipt.id,
                &target,
                receipt.outcome,
                false,
                &receipt.message,
            );
        }
    }

    fn report(&mut self, target: &Target, notice: String) {
        self.editors.entry(target.key.clone()).or_default().notice = notice;
    }
}

pub fn render(
    runtime: Runtime,
    snapshot: Signal<Snapshot>,
    forms: Signal<Forms>,
    card: Message,
) -> impl IntoElement {
    let Some(target) = Target::from_card(&card) else {
        let notice = if !card.data["thread"].is_null() {
            "官方线程待办只接受选项；文字会发到 Bot 主聊天，不能作为此线程问题的回答。"
        } else {
            "此卡不支持自由文本回答，请使用它提供的选项；不会将登录或权限请求当作文本问题。"
        };
        return text(notice).text_xs().into_element();
    };
    dynamic(move || {
        let target = target.clone();
        let value_target = target.clone();
        let edit_target = target.clone();
        let submit_target = target.clone();
        let clear_target = target.clone();
        let submit_runtime = runtime.clone();
        let reason = forms.with(|forms| forms.reason(&snapshot.get(), &target));
        let notice = forms.with(|forms| {
            forms
                .editors
                .get(&target.key)
                .map(|editor| editor.notice.clone())
                .unwrap_or_default()
        });
        let value = computed(move || forms.with(|forms| forms.text(&value_target)));
        let mut panel = view()
            .gap_2()
            .child(text("用自己的话回答此问题").text_sm())
            .child(
                input()
                    .label(format!(
                        "问题回答:{}:{}",
                        target.key.bot_id, target.key.entry_id
                    ))
                    .value(value)
                    .on_change(move |value: &str| {
                        forms.update(|forms| forms.edit(&edit_target, value.into()))
                    })
                    .multiline(true)
                    .submit_behavior(nsh_core::element::SubmitBehavior::Newline)
                    .min_h(px(64.0))
                    .w_full()
                    .placeholder("输入回答；换行不会自动提交。不支持附件或命令。"),
            )
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .child(guarded_action_button(
                        "提交回答",
                        "明确提交此问题的文字回答",
                        reason.is_none(),
                        "此回答暂不可提交，请核对问题、连接及待确认状态。",
                        move || {
                            forms.update(|forms| {
                                if let Err(reason) = forms.submit(
                                    &submit_runtime.snapshot(),
                                    &submit_target,
                                    |target, text| {
                                        submit_runtime
                                            .answer_pending_question(target, text)
                                            .map_err(|error| error.message().to_owned())
                                    },
                                ) {
                                    forms.report(&submit_target, reason);
                                }
                            });
                        },
                    ))
                    .child(action_button(
                        "清空草稿",
                        "仅清空此问题的草稿，不撤回已提交回答",
                        move || forms.update(|forms| forms.clear(&clear_target)),
                    )),
            );
        if let Some(reason) = reason {
            panel = panel.child(text(reason).text_xs());
        }
        if !notice.is_empty() {
            panel = panel.child(text(notice).text_sm());
        }
        if blocked(&snapshot.get(), &target.key.bot_id) {
            panel = panel.child(
                text("此 Bot 的文字回答尚待确认；切卡、改字和清稿均不会自动重发。").text_xs(),
            );
        }
        panel.into_element()
    })
    .into_element()
}

#[cfg(test)]
#[path = "pending_answer_tests.rs"]
mod tests;
