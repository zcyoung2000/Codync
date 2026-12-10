use serde_json::{Map, Value, json};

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
                "fallbacks" => extra
                    .get(key)
                    .and_then(Value::as_array)
                    .cloned()
                    .map_or_else(|| json!([]), |value| json!(value)),
                _ => extra[key].clone(),
            };
        }
    }
    if extra.get("modelOptions").is_some() || !model_options.is_empty() {
        payload["modelOptions"] = json!(Map::from_iter(model_options));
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
                "maxThreads":4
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
        assert!(payload.get("retainedHostField").is_none());
        assert!(payload.get("fallbacks").is_none());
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
}
