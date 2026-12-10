//! Portable Bot settings, matching Electron's lib/bot-template.ts exclusions.
//! No conversation, login identity, runtime state or credentials belong in a template.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub ticket: u64,
    pub source: String,
    pub settings: Value,
    base: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub open: bool,
    pub json_text: String,
    pub preview: Option<Preview>,
    generation: u64,
    loading: Option<(u64, Value)>,
}

pub fn can_apply(draft: &Value, blocked: bool) -> Result<(), &'static str> {
    if blocked {
        return Err("Bot 保存仍在进行或创建结果未确认；请先处理原请求，当前草稿已保留。");
    }
    if !draft.is_object() || draft.get("id").is_some() || draft["kind"] == "group" {
        return Err("模板只应用到新建普通 Bot；请先取消当前编辑或群聊表单。");
    }
    Ok(())
}

impl Selection {
    pub fn changed(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.loading = None;
        self.preview = None;
    }

    pub fn cancel(&mut self) {
        self.changed();
        self.json_text.clear();
        self.open = false;
    }

    pub fn begin_load(&mut self, draft: &Value, blocked: bool) -> Result<u64, &'static str> {
        can_apply(draft, blocked)?;
        self.changed();
        self.open = true;
        let ticket = self.generation;
        self.loading = Some((ticket, draft.clone()));
        Ok(ticket)
    }

    pub fn loaded(
        &mut self,
        ticket: u64,
        draft: &Value,
        blocked: bool,
        settings: &Value,
        source: String,
    ) -> Result<(), String> {
        can_apply(draft, blocked)?;
        let (_, base) = self
            .loading
            .as_ref()
            .filter(|(id, base)| *id == ticket && ticket == self.generation && base == draft)
            .ok_or("模板预览已过期；当前草稿没有改变，请重新选择模板。")?;
        let settings = decode(&encode(settings)?)?;
        self.preview = Some(Preview {
            ticket,
            source,
            settings,
            base: base.clone(),
        });
        self.loading = None;
        Ok(())
    }

    pub fn stage(
        &mut self,
        draft: &Value,
        blocked: bool,
        settings: &Value,
        source: String,
    ) -> Result<(), String> {
        let ticket = self.begin_load(draft, blocked)?;
        self.loaded(ticket, draft, blocked, settings, source)
    }

    pub fn choose_bot(
        &mut self,
        snapshot: &codync_nshm::Snapshot,
        id: &str,
        draft: &Value,
        blocked: bool,
    ) -> Result<(), String> {
        let bot = snapshot
            .bots
            .iter()
            .find(|bot| bot.id == id && eligible(bot))
            .ok_or("此模板来源 Bot 已移除或不再是普通 Bot；草稿已保留。")?;
        self.stage(
            draft,
            blocked,
            &bot.config,
            format!("本机 Bot：{}", bot.name),
        )
    }

    pub fn stage_json(&mut self, draft: &Value, blocked: bool) -> Result<(), String> {
        let ticket = self.begin_load(draft, blocked)?;
        let settings = decode(&self.json_text)?;
        self.loaded(ticket, draft, blocked, &settings, "粘贴的 JSON 配置".into())
    }

    pub fn apply(&mut self, ticket: u64, draft: &Value, blocked: bool) -> Result<Value, String> {
        can_apply(draft, blocked)?;
        let preview = self
            .preview
            .as_ref()
            .filter(|preview| {
                preview.ticket == ticket && ticket == self.generation && &preview.base == draft
            })
            .ok_or("模板预览已过期；当前草稿没有改变，请重新预览。")?;
        let mut next = preview.settings.clone();
        next["name"] = draft.get("name").cloned().unwrap_or_else(|| json!(""));
        self.cancel();
        Ok(next)
    }
}

pub fn eligible(bot: &codync_nshm::BotSummary) -> bool {
    !bot.id.is_empty()
        && bot.config.is_object()
        && bot.config["kind"] != "group"
        && bot.config["plain"] != true
        && bot.config["deleted"] != true
}

pub fn agent_notice(snapshot: &codync_nshm::Snapshot, backend: &str) -> String {
    let hello = snapshot
        .page_data
        .get("hello")
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
    let available = hello
        .as_ref()
        .and_then(|hello| hello["backends"].as_array())
        .and_then(|backends| backends.iter().find(|agent| agent["id"] == backend))
        .and_then(|agent| agent["available"].as_bool());
    match available {
        Some(true) => {
            format!("Agent {backend}：Host 已报告可用；模型、模式和工具是否可用仍需核对。")
        }
        Some(false) => {
            format!("Agent {backend}：Host 报告尚不可用；模板值保留，请在创建前选择可用 Agent。")
        }
        None => format!("Agent {backend}：当前没有可用性资料；不自动替换 Agent、模型或权限。"),
    }
}

const MAX_BYTES: u64 = 1024 * 1024;
const FIELDS: &[&str] = &[
    "name",
    "description",
    "avatarColor",
    "avatarShape",
    "backend",
    "command",
    "cwd",
    "permission",
    "mode",
    "model",
    "modelOptions",
    "fastMode",
    "section",
    "notify",
    "connectors",
    "skills",
    "computer",
    "manageTeam",
    "sharedMemory",
    "harnessMemory",
    "compaction",
    "maxThreads",
    "threadWorktrees",
    "slowNearLimit",
    "projects",
    "worktreeMode",
    "sharedFolders",
];

pub fn encode(config: &Value) -> Result<String, String> {
    if !config.is_object() || config["kind"] == "group" {
        return Err("请选择普通 Bot；群聊成员属于当前 Host，不能写入可移植 Bot 模板。".into());
    }
    let mut settings: BTreeMap<String, Value> = FIELDS
        .iter()
        .filter_map(|key| {
            let value = config.get(*key)?;
            (!value.is_null() || *key == "maxThreads").then(|| ((*key).to_owned(), value.clone()))
        })
        .collect();
    if config["managedWorkspace"] == true {
        settings.insert("cwd".into(), json!(""));
    }
    serde_json::to_string_pretty(&settings)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

pub fn decode(text: &str) -> Result<Value, String> {
    if text.len() as u64 > MAX_BYTES {
        return Err("模板文件不能超过 1 MiB。".into());
    }
    let config: Value =
        serde_json::from_str(text).map_err(|error| format!("模板 JSON 无效：{error}"))?;
    for key in ["name", "backend"] {
        if config[key]
            .as_str()
            .is_none_or(|text| text.trim().is_empty())
        {
            return Err(format!("模板需要非空的 {key} 字符串。"));
        }
    }
    if let Some(options) = config.get("modelOptions").filter(|value| !value.is_null())
        && options
            .as_object()
            .is_none_or(|options| options.values().any(|value| !value.is_string()))
    {
        return Err("modelOptions 必须是字符串值的 JSON 对象。".into());
    }
    for key in ["projects", "skills", "connectors"] {
        if let Some(values) = config.get(key).filter(|value| !value.is_null())
            && values
                .as_array()
                .is_none_or(|values| values.iter().any(|value| !value.is_string()))
        {
            return Err(format!("{key} 必须是字符串数组。"));
        }
    }
    let filtered: Value =
        serde_json::from_str(&encode(&config)?).map_err(|error| error.to_string())?;
    let mut draft = super::chat_ui::fresh_bot();
    draft.as_object_mut().expect("fresh Bot object").extend(
        filtered
            .as_object()
            .expect("encoded settings object")
            .clone(),
    );
    Ok(draft)
}

pub fn read(path: &Path) -> Result<Value, String> {
    let metadata = std::fs::metadata(path).map_err(|error| format!("无法读取模板：{error}"))?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("请选择不超过 1 MiB 的 JSON 模板文件。".into());
    }
    let text = std::fs::read_to_string(path).map_err(|error| format!("无法读取模板：{error}"))?;
    decode(&text)
}

pub fn write(path: &Path, config: &Value) -> Result<(), String> {
    let text = encode(config)?;
    std::fs::write(path, text).map_err(|error| format!("无法保存模板：{error}"))
}

#[cfg(test)]
#[path = "bot_template_selection_tests.rs"]
mod selection_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_round_trip_excludes_identity_and_runtime_fields() {
        let source = json!({"id":"conversation", "name":"QA", "backend":"pi", "model":"provider/model", "modelOptions":{"thought_level":"high"}, "cwd":"/managed/chat", "managedWorkspace":true, "maxThreads":null, "section":"Work", "loginProfile":"local-login", "fallbacks":[{}], "threadAgent":{}, "offeredToNetwork":true, "reachableByAssistants":true, "pinned":true, "hidden":true, "token":"never-export", "lastMessage":"private transcript", "status":"working"});
        let text = encode(&source).unwrap();
        let draft = decode(&text).unwrap();
        assert_eq!(draft["name"], "QA");
        assert_eq!(draft["modelOptions"]["thought_level"], "high");
        assert_eq!(draft["cwd"], "");
        assert!(draft.get("maxThreads").is_some_and(Value::is_null));
        for key in [
            "id",
            "loginProfile",
            "fallbacks",
            "threadAgent",
            "offeredToNetwork",
            "reachableByAssistants",
            "pinned",
            "hidden",
            "token",
            "lastMessage",
            "status",
        ] {
            assert!(draft.get(key).is_none(), "{key}");
        }
        let imported = decode(r#"{"name":"Official","backend":"codex","cwd":"/project","model":null,"permission":"ask","projects":["/project"]}"#).unwrap();
        assert_eq!(imported["projects"][0], "/project");
        assert!(imported.get("model").is_none());
    }

    #[test]
    fn files_round_trip_and_invalid_inputs_fail_without_creating_a_bot() {
        let path =
            std::env::temp_dir().join(format!("codync-template-{}.json", std::process::id()));
        write(&path, &json!({"name":"File QA", "backend":"pi"})).unwrap();
        assert_eq!(read(&path).unwrap()["name"], "File QA");
        std::fs::remove_file(path).unwrap();
        for invalid in [
            "[]",
            "{}",
            "not json",
            r#"{"name":"QA","backend":"pi","kind":"group"}"#,
            r#"{"name":"QA","backend":"pi","modelOptions":[]}"#,
            r#"{"name":"QA","backend":"pi","projects":[false]}"#,
        ] {
            assert!(decode(invalid).is_err(), "{invalid}");
        }
        assert!(decode(&" ".repeat(MAX_BYTES as usize + 1)).is_err());
    }
}
