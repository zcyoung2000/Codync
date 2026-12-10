use codync_nshm::{ApiActionOutcome, ApiActionReceipt};
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct BotSettingsDraft {
    pub id: String,
    pub name: String,
    pub description: String,
    pub backend: String,
    pub model: String,
    pub cwd: String,
    pub projects: String,
    pub permission: String,
    pub extra: Value,
    pub model_options: String,
}

pub const WORKTREE_MODE_OPTIONS: [&str; 3] = ["off", "sideBySide", "always"];

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSubmission {
    pub action_id: u64,
    pub session_generation: u64,
    pub draft: BotSettingsDraft,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsEditSession {
    pub generation: u64,
    pub saving: bool,
    pub submission: Option<SettingsSubmission>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsReceiptResolution {
    pub submitted_permission: String,
    pub draft_unchanged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotFormReceiptResolution {
    pub unknown_create: bool,
    pub draft_unchanged: bool,
    pub notice: String,
}

impl SettingsEditSession {
    pub fn begin_session(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.saving = false;
        self.submission = None;
    }

    pub fn begin_submission(&mut self, action_id: u64, draft: BotSettingsDraft) {
        self.saving = true;
        self.submission = Some(SettingsSubmission {
            action_id,
            session_generation: self.generation,
            draft,
        });
    }

    pub fn cancel(&mut self) {
        self.begin_session();
    }

    pub fn resolve_receipt(
        &mut self,
        current_bot_id: &str,
        current_draft: &BotSettingsDraft,
        receipt: &ApiActionReceipt,
    ) -> Option<SettingsReceiptResolution> {
        let submission = self.submission.as_ref()?;
        let draft_unchanged = settings_receipt_resolution(
            Some(submission),
            self.generation,
            current_bot_id,
            current_draft,
            receipt,
        )?;
        let resolution = SettingsReceiptResolution {
            submitted_permission: submission.draft.permission.clone(),
            draft_unchanged,
        };
        self.submission = None;
        self.saving = false;
        Some(resolution)
    }
}

pub fn discard_draft(already_submitting: bool) -> Option<BotSettingsDraft> {
    if already_submitting {
        return None;
    }
    Some(BotSettingsDraft {
        id: String::new(),
        name: String::new(),
        description: String::new(),
        backend: String::new(),
        model: String::new(),
        cwd: String::new(),
        projects: String::new(),
        permission: "ask".into(),
        extra: json!({}),
        model_options: "{}".into(),
    })
}

pub fn update_payload(draft: BotSettingsDraft) -> Result<Value, &'static str> {
    let name = draft.name.trim();
    if name.is_empty() {
        return Err("Bot 名称不能为空；设置未保存。");
    }
    let Ok(Value::Object(model_options)) = serde_json::from_str::<Value>(&draft.model_options)
    else {
        return Err("模型选项必须是有效的 JSON 对象；设置未保存。");
    };
    let fallbacks_override = match advanced_text_value(&draft.extra, "fallbacks") {
        Some(raw) => Some(parse_fallbacks_json(&raw)?),
        None => draft
            .extra
            .get("fallbacks")
            .map(validate_fallbacks_value)
            .transpose()?,
    };
    let max_threads_override = match advanced_text_value(&draft.extra, "maxThreads") {
        Some(raw) => Some(parse_max_threads(&raw)?),
        None => draft
            .extra
            .get("maxThreads")
            .map(validate_max_threads_value)
            .transpose()?,
    };
    let extra = draft.extra;
    let projects = draft
        .projects
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut payload = json!({
        "id": draft.id,
        "name": name,
        "description": draft.description,
        "backend": draft.backend,
        "model": if draft.model.trim().is_empty() { Value::Null } else { json!(draft.model.trim()) },
        "cwd": draft.cwd,
        "projects": projects,
        "permission": draft.permission,
    });
    for key in [
        "command",
        "loginProfile",
        "mode",
        "avatarColor",
        "avatarShape",
        "section",
        "skills",
        "connectors",
        "fastMode",
        "pinned",
        "hidden",
        "notify",
        "computer",
        "manageTeam",
        "sharedMemory",
        "harnessMemory",
        "fallbacks",
        "maxThreads",
        "threadWorktrees",
        "slowNearLimit",
        "worktreeMode",
    ] {
        if extra.get(key).is_some() {
            payload[key] = match key {
                "command" | "loginProfile" | "mode" | "section" => nullable_text(&extra[key]),
                "avatarColor" => extra.get(key).cloned().unwrap_or_else(|| json!("blue")),
                "avatarShape" => extra.get(key).cloned().unwrap_or_else(|| json!("blob")),
                "skills" | "connectors" => json!(string_array(&extra[key])),
                "fastMode" | "pinned" | "hidden" | "computer" | "manageTeam" | "sharedMemory"
                | "harnessMemory" => {
                    json!(extra[key].as_bool().unwrap_or(false))
                }
                "fallbacks" => extra[key].clone(),
                _ => extra[key].clone(),
            };
        }
    }
    if extra.get("modelOptions").is_some() || !model_options.is_empty() {
        payload["modelOptions"] = json!(Map::from_iter(model_options));
    }
    if let Some(fallbacks) = fallbacks_override {
        payload["fallbacks"] = fallbacks;
    }
    if let Some(max_threads) = max_threads_override {
        payload["maxThreads"] = max_threads;
    }
    Ok(payload)
}

pub fn prepare_update(
    draft: BotSettingsDraft,
    already_submitting: bool,
) -> Result<Option<Value>, &'static str> {
    if already_submitting {
        return Ok(None);
    }
    update_payload(draft).map(Some)
}

pub fn resolve_bot_form_receipt(
    pending_id: Option<u64>,
    submitted_draft: Option<&Value>,
    current_draft: &Value,
    receipt: &ApiActionReceipt,
) -> Option<BotFormReceiptResolution> {
    if pending_id != Some(receipt.id) || !matches!(receipt.label.as_str(), "创建 Bot" | "保存群聊")
    {
        return None;
    }
    let draft_unchanged = submitted_draft.is_some_and(|submitted| submitted == current_draft);
    let mut notice = receipt.message.clone();
    if !draft_unchanged {
        notice.push_str("；当前草稿包含尚未保存的更改。");
    }
    Some(BotFormReceiptResolution {
        unknown_create: receipt.label == "创建 Bot" && receipt.outcome == ApiActionOutcome::Unknown,
        draft_unchanged,
        notice,
    })
}

pub fn settings_receipt_resolution(
    submission: Option<&SettingsSubmission>,
    current_session_generation: u64,
    current_bot_id: &str,
    current_draft: &BotSettingsDraft,
    receipt: &ApiActionReceipt,
) -> Option<bool> {
    let submission = submission?;
    if receipt.label != "保存 Bot 设置"
        || submission.action_id != receipt.id
        || submission.session_generation != current_session_generation
        || submission.draft.id != current_bot_id
        || receipt.target_bot_id.as_deref() != Some(current_bot_id)
    {
        return None;
    }
    Some(submission.draft == *current_draft)
}

pub fn process_settings_receipt(
    session: &mut SettingsEditSession,
    current_draft: &BotSettingsDraft,
    receipt: &ApiActionReceipt,
    permission_saved: bool,
) -> Option<String> {
    let resolution = session.resolve_receipt(&current_draft.id, current_draft, receipt)?;
    Some(if resolution.draft_unchanged {
        if receipt.outcome == ApiActionOutcome::Succeeded
            && resolution.submitted_permission == "auto"
            && !permission_saved
        {
            "Host 未回传自动批准设置；当前权限变更未确认，草稿仍保留。".into()
        } else {
            receipt.message.clone()
        }
    } else {
        format!("{}；当前草稿包含尚未保存的更改。", receipt.message)
    })
}

fn nullable_text(value: &Value) -> Value {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map_or(Value::Null, |text| json!(text))
}

fn string_array(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_fallbacks_json(raw: &str) -> Result<Value, &'static str> {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return Err("Fallbacks 必须是最多包含 3 项的有效 JSON 数组；设置未保存。");
    };
    validate_fallbacks_value(&value)
}

fn validate_fallbacks_value(value: &Value) -> Result<Value, &'static str> {
    if !value.as_array().is_some_and(|items| items.len() <= 3) {
        return Err("Fallbacks 必须是最多包含 3 项的有效 JSON 数组；设置未保存。");
    }
    Ok(value.clone())
}

fn parse_max_threads(raw: &str) -> Result<Value, &'static str> {
    if raw.trim().is_empty() {
        return Ok(Value::Null);
    }
    let Ok(value) = serde_json::from_str::<Value>(raw.trim()) else {
        return Err("maxThreads 必须是 1 到 6 的整数或留空；设置未保存。");
    };
    validate_max_threads_value(&value)
}

fn validate_max_threads_value(value: &Value) -> Result<Value, &'static str> {
    if value.is_null() || value.as_u64().is_some_and(|threads| (1..=6).contains(&threads)) {
        Ok(value.clone())
    } else {
        Err("maxThreads 必须是 1 到 6 的整数或留空；设置未保存。")
    }
}

pub fn worktree_mode_menu_label(extra: &Value) -> String {
    match extra.get("worktreeMode") {
        Some(Value::String(mode)) => format!("工作树模式：{mode} ▾"),
        Some(mode) => format!("工作树模式：{} ▾", mode),
        None => "工作树模式：未设置 ▾".into(),
    }
}

pub fn set_worktree_mode(extra: &mut Value, mode: &str) {
    if !WORKTREE_MODE_OPTIONS.contains(&mode) {
        return;
    }
    if let Some(extra) = extra.as_object_mut() {
        extra.insert("worktreeMode".into(), json!(mode));
    }
}

const ADVANCED_TEXT_DRAFT_KEY: &str = "__nshSettingsEditorDraft";

fn advanced_text_key(key: &str) -> Option<&'static str> {
    match key {
        "fallbacks" => Some("fallbacksJson"),
        "maxThreads" => Some("maxThreadsText"),
        _ => None,
    }
}

pub(crate) fn advanced_text_value(extra: &Value, key: &str) -> Option<String> {
    extra
        .get(ADVANCED_TEXT_DRAFT_KEY)?
        .get(advanced_text_key(key)?)?
        .as_str()
        .map(str::to_owned)
}

pub(crate) fn update_advanced_text(extra: &mut Value, key: &str, raw: &str) {
    let Some(draft_key) = advanced_text_key(key) else {
        return;
    };
    let parsed = match key {
        "fallbacks" => parse_fallbacks_json(raw),
        "maxThreads" => parse_max_threads(raw),
        _ => return,
    };
    let Some(object) = extra.as_object_mut() else {
        return;
    };
    let mut text_drafts = object
        .get(ADVANCED_TEXT_DRAFT_KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    match parsed {
        Ok(value) => {
            object.insert(key.to_owned(), value);
            text_drafts.remove(draft_key);
        }
        Err(_) => {
            text_drafts.insert(draft_key.to_owned(), json!(raw));
        }
    }
    if text_drafts.is_empty() {
        object.remove(ADVANCED_TEXT_DRAFT_KEY);
    } else {
        object.insert(
            ADVANCED_TEXT_DRAFT_KEY.to_owned(),
            Value::Object(text_drafts),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> BotSettingsDraft {
        BotSettingsDraft {
            id: "bot-a".into(),
            name: "  QA Bot  ".into(),
            description: "Standing rules".into(),
            backend: "custom".into(),
            model: String::new(),
            cwd: "/isolated/workspace".into(),
            projects: "/isolated/project-a, /isolated/project-b".into(),
            permission: "ask".into(),
            extra: json!({
                "mode":"auto",
                "pinned":true,
                "notify":false,
                "retainedHostField":"unchanged",
                "maxThreads":4,
                "fallbacks":[{"backend":"pi","command":"pi","loginProfile":"local","model":"one","modelOptions":{"futureOption":true},"future":{"enabled":true}}],
                "threadWorktrees":false,
                "slowNearLimit":true,
                "worktreeMode":"sideBySide"
            }),
            model_options: "{}".into(),
        }
    }

    #[test]
    fn settings_save_validates_and_builds_the_official_partial_update_shape() {
        let payload = update_payload(draft()).unwrap();
        assert_eq!(payload["id"], "bot-a");
        assert_eq!(payload["name"], "QA Bot");
        assert_eq!(payload["description"], "Standing rules");
        assert_eq!(payload["model"], Value::Null);
        assert_eq!(
            payload["projects"],
            json!(["/isolated/project-a", "/isolated/project-b"])
        );
        assert_eq!(payload["permission"], "ask");
        assert_eq!(payload["mode"], "auto");
        assert_eq!(payload["pinned"], true);
        assert_eq!(payload["notify"], false);
        assert_eq!(payload["maxThreads"], 4);
        assert_eq!(
            payload["fallbacks"],
            json!([{"backend":"pi","command":"pi","loginProfile":"local","model":"one","modelOptions":{"futureOption":true},"future":{"enabled":true}}])
        );
        assert_eq!(payload["threadWorktrees"], false);
        assert_eq!(payload["slowNearLimit"], true);
        assert_eq!(payload["worktreeMode"], "sideBySide");
        assert!(payload.get("retainedHostField").is_none());
        assert!(payload.get("mode").is_some());
    }

    #[test]
    fn settings_save_omits_absent_optional_and_unknown_fields() {
        let mut saved = draft();
        saved.extra.as_object_mut().unwrap().remove("maxThreads");
        let payload = update_payload(saved).unwrap();
        for key in [
            "command",
            "loginProfile",
            "fallbacks",
            "maxThreads",
            "threadWorktrees",
            "slowNearLimit",
            "worktreeMode",
            "unknownFutureSetting",
        ] {
            assert!(payload.get(key).is_none(), "unexpected update field {key}");
        }
    }

    #[test]
    fn settings_save_gate_prevents_duplicate_submissions() {
        assert!(prepare_update(draft(), false).unwrap().is_some());
        assert_eq!(prepare_update(draft(), true).unwrap(), None);
    }

    #[test]
    fn host_permission_and_agent_mode_remain_independent_fields() {
        let mut changed_permission = draft();
        changed_permission.permission = "auto".into();
        let payload = update_payload(changed_permission).unwrap();
        assert_eq!(payload["permission"], "auto");
        assert_eq!(payload["mode"], "auto");
    }

    #[test]
    fn settings_save_rejects_empty_names_and_non_object_model_options() {
        let mut empty_name = draft();
        empty_name.name = " \n ".into();
        assert_eq!(
            update_payload(empty_name),
            Err("Bot 名称不能为空；设置未保存。")
        );

        let mut invalid_options = draft();
        invalid_options.model_options = "[]".into();
        assert_eq!(
            update_payload(invalid_options),
            Err("模型选项必须是有效的 JSON 对象；设置未保存。")
        );
    }

    #[test]
    fn settings_cancel_discards_only_idle_local_draft() {
        assert!(discard_draft(true).is_none());
        let discarded = discard_draft(false).unwrap();
        assert!(discarded.id.is_empty());
        assert!(discarded.name.is_empty());
        assert!(discarded.description.is_empty());
        assert!(discarded.backend.is_empty());
        assert!(discarded.model.is_empty());
        assert!(discarded.cwd.is_empty());
        assert!(discarded.projects.is_empty());
        assert_eq!(discarded.permission, "ask");
        assert_eq!(discarded.extra, json!({}));
        assert_eq!(discarded.model_options, "{}");
    }

    #[test]
    fn structured_advanced_edits_override_only_their_known_fields() {
        let mut changed = draft();
        update_advanced_text(
            &mut changed.extra,
            "fallbacks",
            r#"[{"backend":"custom","model":"next","nested":{"keep":true}}]"#,
        );
        update_advanced_text(&mut changed.extra, "maxThreads", "6");
        assert!(changed.extra.get(ADVANCED_TEXT_DRAFT_KEY).is_none());
        let payload = update_payload(changed).unwrap();
        assert_eq!(
            payload["fallbacks"],
            json!([{"backend":"custom","model":"next","nested":{"keep":true}}])
        );
        assert_eq!(payload["maxThreads"], 6);
        assert_eq!(payload["notify"], false);
        assert_eq!(payload["threadWorktrees"], false);
        assert_eq!(payload["slowNearLimit"], true);
        assert_eq!(payload["worktreeMode"], "sideBySide");
        assert!(payload.get("retainedHostField").is_none());
    }

    #[test]
    fn structured_advanced_edits_reject_wrong_json_shapes_and_thread_counts() {
        let mut invalid_fallbacks = draft();
        update_advanced_text(
            &mut invalid_fallbacks.extra,
            "fallbacks",
            r#"{"model":"not-an-array"}"#,
        );
        assert_eq!(
            advanced_text_value(&invalid_fallbacks.extra, "fallbacks").as_deref(),
            Some(r#"{"model":"not-an-array"}"#)
        );
        assert_eq!(
            update_payload(invalid_fallbacks),
            Err("Fallbacks 必须是最多包含 3 项的有效 JSON 数组；设置未保存。")
        );

        let mut too_many_fallbacks = draft();
        update_advanced_text(
            &mut too_many_fallbacks.extra,
            "fallbacks",
            r#"[{"backend":"a","model":"1"},{"backend":"b","model":"2"},{"backend":"c","model":"3"},{"backend":"d","model":"4"}]"#,
        );
        assert_eq!(
            prepare_update(too_many_fallbacks, false),
            Err("Fallbacks 必须是最多包含 3 项的有效 JSON 数组；设置未保存。")
        );

        let mut invalid_threads = draft();
        update_advanced_text(&mut invalid_threads.extra, "maxThreads", "2.5");
        assert_eq!(
            update_payload(invalid_threads),
            Err("maxThreads 必须是 1 到 6 的整数或留空；设置未保存。")
        );

        for invalid in ["0", "7", "-1"] {
            let mut invalid_threads = draft();
            update_advanced_text(&mut invalid_threads.extra, "maxThreads", invalid);
            assert_eq!(
                prepare_update(invalid_threads, false),
                Err("maxThreads 必须是 1 到 6 的整数或留空；设置未保存。")
            );
        }

        let mut invalid_loaded_threads = draft();
        invalid_loaded_threads.extra["maxThreads"] = json!(7);
        assert_eq!(
            prepare_update(invalid_loaded_threads, false),
            Err("maxThreads 必须是 1 到 6 的整数或留空；设置未保存。")
        );

        let mut too_many_loaded_fallbacks = draft();
        too_many_loaded_fallbacks.extra["fallbacks"] = json!([
            {"backend":"a","model":"1"},
            {"backend":"b","model":"2"},
            {"backend":"c","model":"3"},
            {"backend":"d","model":"4"}
        ]);
        assert_eq!(
            prepare_update(too_many_loaded_fallbacks, false),
            Err("Fallbacks 必须是最多包含 3 项的有效 JSON 数组；设置未保存。")
        );

        let mut clear_threads = draft();
        update_advanced_text(&mut clear_threads.extra, "maxThreads", "");
        assert_eq!(
            update_payload(clear_threads).unwrap()["maxThreads"],
            Value::Null
        );

        let mut minimum_threads = draft();
        update_advanced_text(&mut minimum_threads.extra, "maxThreads", "1");
        assert_eq!(update_payload(minimum_threads).unwrap()["maxThreads"], 1);

        let mut three_fallbacks = draft();
        three_fallbacks.extra["fallbacks"] = json!([
            {"backend":"a","model":"1"},
            {"backend":"b","model":"2"},
            {"backend":"c","model":"3"}
        ]);
        assert_eq!(
            update_payload(three_fallbacks).unwrap()["fallbacks"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn worktree_mode_menu_limits_new_values_and_preserves_unedited_host_values() {
        assert_eq!(WORKTREE_MODE_OPTIONS, ["off", "sideBySide", "always"]);
        let mut settings = draft();
        settings.extra["worktreeMode"] = json!("hostFutureMode");
        assert_eq!(
            worktree_mode_menu_label(&settings.extra),
            "工作树模式：hostFutureMode ▾"
        );
        let original = settings.extra.clone();
        set_worktree_mode(&mut settings.extra, "unsupported");
        assert_eq!(settings.extra, original);
        assert_eq!(update_payload(settings.clone()).unwrap()["worktreeMode"], "hostFutureMode");

        set_worktree_mode(&mut settings.extra, "always");
        assert_eq!(settings.extra["worktreeMode"], "always");
        assert_eq!(update_payload(settings).unwrap()["worktreeMode"], "always");
    }

    #[test]
    fn unrelated_or_late_receipts_cannot_resolve_a_newer_submission() {
        let receipt = ApiActionReceipt {
            id: 8,
            label: "创建 Bot".into(),
            target_bot_id: None,
            outcome: ApiActionOutcome::Succeeded,
            message: "创建成功".into(),
        };
        assert!(
            resolve_bot_form_receipt(Some(7), Some(&json!({})), &json!({}), &receipt).is_none()
        );
        assert!(resolve_bot_form_receipt(None, Some(&json!({})), &json!({}), &receipt).is_none());
        let unrelated = ApiActionReceipt {
            label: "删除 Bot".into(),
            ..receipt.clone()
        };
        assert!(
            resolve_bot_form_receipt(Some(8), Some(&json!({})), &json!({}), &unrelated).is_none()
        );
    }

    #[test]
    fn settings_receipt_is_bound_to_bot_session_and_submitted_draft() {
        let submitted_draft = draft();
        let receipt = ApiActionReceipt {
            id: 81,
            label: "保存 Bot 设置".into(),
            target_bot_id: Some(submitted_draft.id.clone()),
            outcome: ApiActionOutcome::Succeeded,
            message: "保存 Bot 设置成功".into(),
        };

        let mut reopened = SettingsEditSession::default();
        reopened.begin_session();
        reopened.begin_submission(81, submitted_draft.clone());
        reopened.begin_session();
        assert!(!reopened.saving);
        assert!(reopened.submission.is_none());
        let mut current_draft = submitted_draft.clone();
        current_draft.name = "current session draft".into();
        reopened.begin_submission(82, current_draft.clone());
        let current_session = reopened.clone();
        assert_eq!(
            reopened.resolve_receipt(&current_draft.id, &current_draft, &receipt),
            None,
            "a late receipt cannot affect a reopened same-Bot edit session"
        );
        assert_eq!(reopened, current_session);

        let mut active = SettingsEditSession::default();
        active.begin_session();
        active.begin_submission(81, submitted_draft.clone());
        let mut wrong_target_receipt = receipt.clone();
        wrong_target_receipt.target_bot_id = Some("another-bot".into());
        assert_eq!(
            active.resolve_receipt(&submitted_draft.id, &submitted_draft, &wrong_target_receipt,),
            None
        );
        assert!(active.saving);
        let mut edited_draft = submitted_draft.clone();
        edited_draft.name = "new unsaved name".into();
        let resolution = active
            .resolve_receipt(&edited_draft.id, &edited_draft, &receipt)
            .unwrap();
        assert_eq!(resolution.submitted_permission, submitted_draft.permission);
        assert!(!resolution.draft_unchanged);
        assert!(!active.saving);
        assert!(active.submission.is_none());
    }

    #[test]
    fn settings_receipt_callback_protects_reopened_session_and_reports_unsaved_draft() {
        let old_draft = draft();
        let old_receipt = ApiActionReceipt {
            id: 81,
            label: "保存 Bot 设置".into(),
            target_bot_id: Some(old_draft.id.clone()),
            outcome: ApiActionOutcome::Succeeded,
            message: "旧提交成功".into(),
        };
        let mut current_draft = old_draft.clone();
        current_draft.name = "new editing session".into();
        let mut session = SettingsEditSession::default();
        session.begin_session();
        session.begin_submission(81, old_draft);
        session.begin_session();
        session.begin_submission(82, current_draft.clone());
        let session_before_late_receipt = session.clone();

        assert_eq!(
            process_settings_receipt(&mut session, &current_draft, &old_receipt, true),
            None,
            "the callback must not unlock or change a reopened same-Bot edit"
        );
        assert_eq!(session, session_before_late_receipt);

        let mut submitted = current_draft.clone();
        submitted.name = "submitted value".into();
        session.begin_submission(83, submitted);
        let mut changed_after_submit = current_draft;
        changed_after_submit.name = "new unsaved value".into();
        let matching_receipt = ApiActionReceipt {
            id: 83,
            label: "保存 Bot 设置".into(),
            target_bot_id: Some(changed_after_submit.id.clone()),
            outcome: ApiActionOutcome::Rejected,
            message: "服务端拒绝保存".into(),
        };
        assert_eq!(
            process_settings_receipt(
                &mut session,
                &changed_after_submit,
                &matching_receipt,
                false,
            ),
            Some("服务端拒绝保存；当前草稿包含尚未保存的更改。".into())
        );
        assert!(!session.saving);
        assert!(session.submission.is_none());
    }

    #[test]
    fn matching_form_receipts_preserve_unknown_create_and_report_unsaved_edits() {
        let submitted = json!({"name":"submitted"});
        let changed = json!({"name":"edited while saving"});
        let create_unknown = ApiActionReceipt {
            id: 10,
            label: "创建 Bot".into(),
            target_bot_id: None,
            outcome: ApiActionOutcome::Unknown,
            message: "结果未知；请先核对 Bot 列表。".into(),
        };
        let resolution =
            resolve_bot_form_receipt(Some(10), Some(&submitted), &changed, &create_unknown)
                .unwrap();
        assert!(resolution.unknown_create);
        assert!(!resolution.draft_unchanged);
        assert!(resolution.notice.contains("请先核对 Bot 列表"));
        assert!(resolution.notice.contains("尚未保存的更改"));

        let update_succeeded = ApiActionReceipt {
            id: 11,
            label: "保存群聊".into(),
            target_bot_id: Some("group-1".into()),
            outcome: ApiActionOutcome::Succeeded,
            message: "保存群聊成功".into(),
        };
        let update_resolution =
            resolve_bot_form_receipt(Some(11), Some(&submitted), &changed, &update_succeeded)
                .unwrap();
        assert!(!update_resolution.unknown_create);
        assert!(update_resolution.notice.contains("尚未保存的更改"));
    }
}
