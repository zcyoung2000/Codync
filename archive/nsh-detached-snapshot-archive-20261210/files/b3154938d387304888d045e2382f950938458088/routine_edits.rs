use codync_nshm::{ApiActionOutcome, ApiActionReceipt};
use serde_json::Value;
use std::collections::BTreeMap;

pub const LABEL: &str = "保存 Routine 编辑";
pub type Target = (String, String);

#[derive(Clone, Default, PartialEq)]
pub struct Draft {
    pub name: String,
    pub instruction: String,
    pub triggers: String,
    pub enabled: bool,
    pub timeout: String,
    pub folder: String,
}

#[derive(Clone, PartialEq)]
pub struct Attempt {
    pub request_id: u64,
    pub selection_generation: u64,
    pub edit_generation: u64,
    pub payload: Value,
}

#[derive(Clone, Default, PartialEq)]
pub struct Session {
    pub draft: Draft,
    pub open: bool,
    pub generation: u64,
    pub pending: Option<Attempt>,
    pub unknown: bool,
    pub notice: String,
}

#[derive(Clone, Default, PartialEq)]
pub struct Edits {
    pub sessions: BTreeMap<Target, Session>,
}

impl Edits {
    pub fn ensure(&mut self, target: Target, draft: Draft) -> Session {
        self.sessions.entry(target).or_insert_with(|| Session {
            draft,
            ..Session::default()
        }).clone()
    }

    pub fn change(&mut self, target: &Target, change: impl FnOnce(&mut Draft)) {
        if let Some(session) = self.sessions.get_mut(target) {
            change(&mut session.draft);
            session.generation = session.generation.wrapping_add(1);
        }
    }

    pub fn set_open(&mut self, target: &Target, open: bool) {
        if let Some(session) = self.sessions.get_mut(target) {
            session.open = open;
            session.generation = session.generation.wrapping_add(1);
        }
    }

    pub fn submit(
        &mut self,
        target: &Target,
        selection_generation: u64,
        payload: Value,
        overwrite_unknown: bool,
        dispatch: impl FnOnce(Value) -> Result<u64, String>,
    ) -> Result<(), String> {
        let session = self.sessions.get_mut(target).ok_or("Routine 编辑已关闭；未发送。")?;
        if session.pending.is_some() {
            return Err("该 Routine 正在保存；未重复提交，草稿保留。".into());
        }
        if session.unknown && !overwrite_unknown {
            return Err("上次保存结果未知；请先核对 Host 当前设置，再明确选择重新保存。".into());
        }
        if payload["botId"].as_str() != Some(target.0.as_str())
            || payload["id"].as_str() != Some(target.1.as_str())
        {
            return Err("Routine 保存目标不匹配；未发送。".into());
        }
        let request_id = dispatch(payload.clone())?;
        session.pending = Some(Attempt {
            request_id,
            selection_generation,
            edit_generation: session.generation,
            payload,
        });
        session.unknown = false;
        session.notice = if overwrite_unknown {
            "已明确重新提交当前设置；先前请求结果仍未确认，未承诺远端写入顺序。".into()
        } else {
            "保存请求已提交，正在等待该请求的 Host 回执；草稿保留。".into()
        };
        Ok(())
    }

    pub fn resolve(&mut self, receipt: &ApiActionReceipt, current_selection_generation: u64) -> bool {
        let Some((target, session)) = self.sessions.iter_mut().find(|(_, session)| {
            session.pending.as_ref().is_some_and(|attempt| attempt.request_id == receipt.id)
        }) else {
            return false;
        };
        let attempt = session.pending.take().expect("matched request");
        if receipt.label != LABEL
            || receipt.target_bot_id.as_deref() != Some(target.0.as_str())
            || attempt.payload["botId"].as_str() != Some(target.0.as_str())
            || attempt.payload["id"].as_str() != Some(target.1.as_str())
        {
            session.unknown = true;
            session.notice = "保存回执身份不匹配；结果未确认，草稿保留，未自动重试。".into();
            return true;
        }
        let changed = session.generation != attempt.edit_generation
            || current_selection_generation != attempt.selection_generation;
        session.unknown = receipt.outcome == ApiActionOutcome::Unknown;
        session.notice = match receipt.outcome {
            ApiActionOutcome::Succeeded if changed =>
                "Host 已确认先前提交的 Routine 设置；后续编辑与取消状态均保留。".into(),
            ApiActionOutcome::Succeeded =>
                "Host 已确认本次 Routine 设置；编辑内容保留。".into(),
            ApiActionOutcome::NotSent =>
                format!("Routine 保存未发送，可重试；草稿保留：{}", receipt.message),
            ApiActionOutcome::Rejected =>
                format!("Host 拒绝 Routine 保存，可修正后重试；草稿保留：{}", receipt.message),
            ApiActionOutcome::Unknown =>
                "Routine 保存结果未知；草稿保留。请核对 Host 当前设置，未自动重发。".into(),
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn setup() -> (Edits, Target, Value) {
        let target = ("bot-a".into(), "routine-a".into());
        let mut edits = Edits::default();
        edits.ensure(target.clone(), Draft { name: "original".into(), ..Draft::default() });
        (edits, target, json!({"botId":"bot-a", "id":"routine-a", "name":"original"}))
    }

    fn receipt(outcome: ApiActionOutcome) -> ApiActionReceipt {
        ApiActionReceipt { id: 41, label: LABEL.into(), target_bot_id: Some("bot-a".into()), outcome, message: "fixture".into() }
    }

    #[test]
    fn production_submit_binds_payload_and_rejects_duplicate_without_dispatch() {
        let (mut edits, target, payload) = setup();
        edits.submit(&target, 7, payload.clone(), false, |body| {
            assert_eq!(body, payload);
            Ok(41)
        }).unwrap();
        assert!(edits.submit(&target, 7, payload, false, |_| panic!("duplicate dispatch")).is_err());
        assert!(!edits.resolve(&ApiActionReceipt { id: 42, ..receipt(ApiActionOutcome::Succeeded) }, 7));
        assert!(edits.sessions[&target].pending.is_some());
    }

    #[test]
    fn late_success_preserves_new_draft_and_closed_editor_for_original_target() {
        let (mut edits, target, payload) = setup();
        edits.submit(&target, 7, payload, false, |_| Ok(41)).unwrap();
        edits.change(&target, |draft| draft.name = "new text".into());
        edits.set_open(&target, false);
        let other = ("bot-b".into(), "routine-a".into());
        edits.ensure(other.clone(), Draft::default());
        assert!(edits.resolve(&receipt(ApiActionOutcome::Succeeded), 8));
        assert_eq!(edits.sessions[&target].draft.name, "new text");
        assert!(!edits.sessions[&target].open);
        assert!(edits.sessions[&other] == Session::default());
    }

    #[test]
    fn unknown_cannot_be_bypassed_by_editing_but_explicit_overwrite_is_possible() {
        let (mut edits, target, payload) = setup();
        edits.submit(&target, 7, payload.clone(), false, |_| Ok(41)).unwrap();
        edits.resolve(&receipt(ApiActionOutcome::Unknown), 7);
        edits.change(&target, |draft| draft.name = "edited".into());
        assert!(edits.submit(&target, 7, payload.clone(), false, |_| panic!("unknown dispatch")).is_err());
        edits.submit(&target, 7, payload, true, |_| Ok(43)).unwrap();
        assert_eq!(edits.sessions[&target].pending.as_ref().unwrap().request_id, 43);
    }

    #[test]
    fn rejected_and_not_sent_keep_draft_and_allow_retry() {
        for outcome in [ApiActionOutcome::Rejected, ApiActionOutcome::NotSent] {
            let (mut edits, target, payload) = setup();
            edits.submit(&target, 7, payload.clone(), false, |_| Ok(41)).unwrap();
            edits.resolve(&receipt(outcome), 7);
            assert_eq!(edits.sessions[&target].draft.name, "original");
            edits.submit(&target, 7, payload, false, |_| Ok(42)).unwrap();
        }
    }
}
