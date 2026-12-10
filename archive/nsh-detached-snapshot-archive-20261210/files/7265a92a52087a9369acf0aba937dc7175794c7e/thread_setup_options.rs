use codync_nshm::{BotSummary, Snapshot};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    owner_bot_id: Option<String>,
    folder: Option<String>,
    model: Option<ModelSelection>,
    approval: Option<ApprovalSelection>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSelection {
    pub id: Option<String>,
    pub options: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalSelection {
    pub permission: String,
    pub mode: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelChoice {
    pub id: Option<String>,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalChoice {
    pub id: String,
    pub label: String,
    pub permission: String,
    pub mode: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelOptionValue {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    pub default: Option<String>,
    pub values: Vec<ModelOptionValue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Model {
    id: String,
    label: String,
    options: Vec<ModelOption>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AgentMode {
    id: String,
    label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    models: Vec<Model>,
    current_model_id: Option<String>,
    default_model_options: bool,
    modes: Option<Vec<AgentMode>>,
}

impl Choices {
    pub fn select_bot(&mut self, bot_id: Option<String>) {
        if self.owner_bot_id != bot_id {
            self.owner_bot_id = bot_id;
            self.folder = None;
            self.model = None;
            self.approval = None;
        }
    }

    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    pub fn model(&self) -> Option<&ModelSelection> {
        self.model.as_ref()
    }

    pub fn approval(&self) -> Option<&ApprovalSelection> {
        self.approval.as_ref()
    }

    pub fn choose_folder(
        &mut self,
        bot_id: &str,
        folder: Option<String>,
    ) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        self.folder = folder;
        Ok(())
    }

    pub fn choose_model(
        &mut self,
        snapshot: &Snapshot,
        bot_id: &str,
        model_id: Option<String>,
    ) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        let catalog = Catalog::for_bot(snapshot, bot_id)?;
        if !catalog.offers_model(model_id.as_deref()) {
            return Err("该模型不在当前 Bot 的 Host 模型目录中，请重新加载目录。 ");
        }
        self.model = Some(ModelSelection {
            id: model_id,
            options: BTreeMap::new(),
        });
        Ok(())
    }

    pub fn choose_model_option(
        &mut self,
        snapshot: &Snapshot,
        bot_id: &str,
        option_id: &str,
        value_id: Option<&str>,
    ) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        let catalog = Catalog::for_bot(snapshot, bot_id)?;
        let bot = bot(snapshot, bot_id)?;
        let mut selected = self
            .model
            .clone()
            .unwrap_or_else(|| inherited_model(bot));
        if !catalog.contains_model(selected.id.as_deref()) {
            return Err("Bot 当前模型未出现在匹配目录中；请先选择一个已列出的模型。 ");
        }
        let options = catalog.options_for_model(selected.id.as_deref());
        let option = options
            .iter()
            .find(|option| option.id == option_id)
            .ok_or("该模型选项不在当前 Host 目录中，请重新加载目录。")?;
        if let Some(value_id) = value_id {
            if !option.values.iter().any(|value| value.id == value_id) {
                return Err("该模型选项值不在当前 Host 目录中，请重新加载目录。");
            }
            selected
                .options
                .insert(option_id.to_owned(), value_id.to_owned());
        } else {
            selected.options.remove(option_id);
        }
        catalog.validate_model_settings(&selected)?;
        self.model = Some(selected);
        Ok(())
    }

    pub fn clear_model(&mut self, bot_id: &str) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        self.model = None;
        Ok(())
    }

    pub fn choose_approval(
        &mut self,
        snapshot: &Snapshot,
        bot_id: &str,
        choice_id: &str,
    ) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        let catalog = Catalog::for_bot(snapshot, bot_id)?;
        let choice = catalog
            .approval_choices()
            .into_iter()
            .find(|choice| choice.id == choice_id)
            .ok_or("该审批方式不在当前 Agent 目录中，请重新加载目录。")?;
        self.approval = Some(ApprovalSelection {
            permission: choice.permission,
            mode: choice.mode,
        });
        Ok(())
    }

    pub fn clear_approval(&mut self, bot_id: &str) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        self.approval = None;
        Ok(())
    }

    pub fn available_folders<'a>(
        snapshot: &'a Snapshot,
        bot_id: &str,
    ) -> Result<Vec<&'a str>, &'static str> {
        let hello = hello(snapshot).ok_or("Host 线程能力尚未就绪。")?;
        if hello["projects"] != true {
            return Err("当前 Host 未提供线程工作目录选择能力。");
        }
        let bot = bot(snapshot, bot_id)?;
        let mut folders = Vec::new();
        if let Some(projects) = bot.config["projects"].as_array() {
            folders.extend(
                projects
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|path| !path.trim().is_empty()),
            );
        }
        if let Some(cwd) = bot.config["cwd"]
            .as_str()
            .filter(|path| !path.trim().is_empty())
            && !folders.contains(&cwd)
        {
            folders.push(cwd);
        }
        Ok(folders)
    }

    pub fn setup(&self, snapshot: &Snapshot, bot_id: &str) -> Result<Value, &'static str> {
        self.ensure_owner(bot_id)?;
        let mut setup = serde_json::Map::new();
        if let Some(folder) = self.folder.as_deref() {
            if !snapshot.online {
                return Err("Host 未连接；无法核对线程工作目录。");
            }
            if !Self::available_folders(snapshot, bot_id)?.contains(&folder) {
                return Err("该工作目录不属于当前 Bot，请重新选择。");
            }
            setup.insert("cwd".into(), json!(folder));
        }
        if self.model.is_some() || self.approval.is_some() {
            let catalog = Catalog::for_bot(snapshot, bot_id)?;
            if let Some(model) = &self.model {
                catalog.validate_model_settings(model)?;
                setup.insert(
                    "model".into(),
                    json!({"id":model.id,"options":model.options}),
                );
            }
            if let Some(approval) = &self.approval {
                catalog.validate_approval(approval)?;
                setup.insert(
                    "approval".into(),
                    json!({"permission":approval.permission,"mode":approval.mode}),
                );
            }
        }
        if setup.is_empty() {
            Ok(Value::Null)
        } else {
            Ok(Value::Object(setup))
        }
    }

    fn ensure_owner(&self, bot_id: &str) -> Result<(), &'static str> {
        if self.owner_bot_id.as_deref() != Some(bot_id) {
            Err("线程选项目标已变化，请重新选择 Bot。")
        } else {
            Ok(())
        }
    }
}

impl Catalog {
    pub fn for_bot(snapshot: &Snapshot, bot_id: &str) -> Result<Self, &'static str> {
        if !snapshot.online {
            return Err("Host 未连接；目前只能沿用 Bot 的模型与审批设置。");
        }
        let hello = hello(snapshot).ok_or("Host 线程能力尚未就绪。")?;
        if hello["startThread"] != true {
            return Err("当前 Host 未提供创建线程能力。");
        }
        if hello["threadModel"] != true {
            return Err("当前 Host 未声明线程模型设置能力；目前只能沿用 Bot 默认设置。");
        }
        let bot = bot(snapshot, bot_id)?;
        let backend = bot.backend.trim();
        if backend.is_empty() || backend == "custom" {
            return Err("该 Bot 没有可查询的 Agent 模型目录；目前只能沿用 Bot 默认设置。");
        }
        let login_profile = bot
            .config
            .get("loginProfile")
            .cloned()
            .unwrap_or(Value::Null);
        if !login_profile.is_null() && !login_profile.is_string() {
            return Err("Bot 登录配置不可识别；目前只能沿用 Bot 默认设置。");
        }
        let raw = snapshot
            .page_data
            .get("agentModels")
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .ok_or("没有与此 Bot 的 Agent 和登录配置匹配的模型目录；目前只能沿用 Bot 默认设置。")?;
        if raw["_backend"].as_str() != Some(backend)
            || raw.get("_loginProfile") != Some(&login_profile)
        {
            return Err("模型目录属于其他 Agent 或登录配置；目前只能沿用 Bot 默认设置。");
        }
        let models = raw["models"]
            .as_array()
            .ok_or("Host 模型目录格式不可识别；目前只能沿用 Bot 默认设置。")?
            .iter()
            .filter_map(parse_model)
            .collect();
        let modes = match raw.get("modes") {
            None | Some(Value::Null) => None,
            Some(Value::Array(modes)) => Some(modes.iter().filter_map(parse_mode).collect()),
            _ => return Err("Host Agent 模式目录格式不可识别；目前只能沿用 Bot 默认设置."),
        };
        let current_model_id = raw["currentModelId"].as_str().map(str::to_owned);
        Ok(Self {
            models,
            current_model_id,
            default_model_options: raw["defaultModelOptions"] == true,
            modes,
        })
    }

    pub fn refresh_request(snapshot: &Snapshot, bot_id: &str) -> Result<Value, &'static str> {
        if !snapshot.online {
            return Err("Host 未连接；连接后才能刷新模型与 Agent 模式目录。");
        }
        let hello = hello(snapshot).ok_or("Host 线程能力尚未就绪。")?;
        if hello["startThread"] != true {
            return Err("当前 Host 未提供创建线程能力。");
        }
        if hello["threadModel"] != true {
            return Err("当前 Host 未声明线程模型设置能力。");
        }
        let bot = bot(snapshot, bot_id)?;
        let backend = bot.backend.trim();
        if backend.is_empty() || backend == "custom" {
            return Err("该 Bot 没有可查询的 Agent 模型目录。");
        }
        let login_profile = bot
            .config
            .get("loginProfile")
            .cloned()
            .unwrap_or(Value::Null);
        if !login_profile.is_null() && !login_profile.is_string() {
            return Err("Bot 登录配置不可识别，无法请求匹配的模型目录。");
        }
        if let Some(selected) = snapshot
            .selected_bot
            .as_ref()
            .and_then(|id| snapshot.bots.iter().find(|bot| &bot.id == id))
            && (selected.backend != backend
                || login_profile(&selected.config)? != login_profile(&bot.config)?)
        {
            return Err("Runtime 的模型目录只接受当前主聊天 Bot 的 Agent/登录配置；未切换主聊天，暂不能为此 Bot 覆盖模型或审批设置。");
        }
        Ok(json!({
            "backend": backend,
            "loginProfile": login_profile,
            "refresh": true,
        }))
    }

    pub fn model_choices(&self) -> Vec<ModelChoice> {
        let default = self.default_model();
        let label = default
            .map(|model| model.label.clone())
            .or_else(|| {
                self.current_model_id
                    .as_deref()
                    .and_then(|id| self.model(id))
                    .map(|model| format!("默认 · {}", model.label))
            })
            .unwrap_or_else(|| "Agent 默认".into());
        let mut choices = vec![ModelChoice { id: None, label }];
        choices.extend(
            self.models
                .iter()
                .filter(|model| Some(model.id.as_str()) != default.map(|model| model.id.as_str()))
                .map(|model| ModelChoice {
                    id: Some(model.id.clone()),
                    label: model.label.clone(),
                }),
        );
        choices
    }

    pub fn model_label(&self, id: Option<&str>) -> String {
        match id {
            Some(id) if Some(id) != self.default_model().map(|model| model.id.as_str()) => {
                self.model(id)
                    .map(|model| model.label.clone())
                    .unwrap_or_else(|| "Bot 当前模型".into())
            }
            _ => self
                .default_model()
                .map(|model| model.label.clone())
                .or_else(|| {
                    self.current_model_id
                        .as_deref()
                        .and_then(|id| self.model(id))
                        .map(|model| format!("默认 · {}", model.label))
                })
                .unwrap_or_else(|| "Agent 默认".into()),
        }
    }

    pub fn inherited_model(snapshot: &Snapshot, bot_id: &str) -> Result<ModelSelection, &'static str> {
        bot(snapshot, bot_id).map(inherited_model)
    }

    pub fn model_name(&self, id: Option<&str>) -> Option<&str> {
        match id {
            Some(id) => self.model(id).map(|model| model.label.as_str()),
            None => self.default_model().map(|model| model.label.as_str()).or_else(|| {
                self.current_model_id
                    .as_deref()
                    .and_then(|id| self.model(id))
                    .map(|model| model.label.as_str())
            }),
        }
    }

    pub fn inherited_approval(
        snapshot: &Snapshot,
        bot_id: &str,
    ) -> Result<ApprovalSelection, &'static str> {
        bot(snapshot, bot_id).map(inherited_approval)
    }

    pub fn model_options(&self, id: Option<&str>) -> &[ModelOption] {
        let selected = match id {
            Some(id) => self.model(id),
            None => self.default_model().or_else(|| {
                self.current_model_id
                    .as_deref()
                    .and_then(|id| self.model(id))
            }),
        };
        if id.is_none_or(|id| Some(id) == self.default_model().map(|model| model.id.as_str()))
            && !self.default_model_options
        {
            return &[];
        }
        selected.map(|model| model.options.as_slice()).unwrap_or(&[])
    }

    pub fn approval_choices(&self) -> Vec<ApprovalChoice> {
        let mut choices = match self.modes.as_ref() {
            None => vec![
                ApprovalChoice {
                    id: "mode:auto".into(),
                    label: "Agent 模式 · Auto".into(),
                    permission: "ask".into(),
                    mode: Some("auto".into()),
                },
                ApprovalChoice {
                    id: "ask".into(),
                    label: "询问我".into(),
                    permission: "ask".into(),
                    mode: None,
                },
            ],
            Some(modes) if modes.is_empty() => vec![ApprovalChoice {
                id: "ask".into(),
                label: "询问我".into(),
                permission: "ask".into(),
                mode: None,
            }],
            Some(modes) => modes
                .iter()
                .map(|mode| ApprovalChoice {
                    id: format!("mode:{}", mode.id),
                    label: format!("Agent 模式 · {}", mode.label),
                    permission: "ask".into(),
                    mode: Some(mode.id.clone()),
                })
                .collect(),
        };
        choices.push(ApprovalChoice {
            id: "approve".into(),
            label: "自动批准工具请求".into(),
            permission: "auto".into(),
            mode: None,
        });
        choices
    }

    pub fn approval_label(&self, approval: &ApprovalSelection) -> String {
        self.approval_choices()
            .into_iter()
            .find(|choice| {
                choice.permission == approval.permission && choice.mode == approval.mode
            })
            .map(|choice| choice.label)
            .unwrap_or_else(|| "Bot 当前审批设置".into())
    }

    fn offers_model(&self, id: Option<&str>) -> bool {
        match id {
            None => true,
            Some(id) => Some(id) != self.default_model().map(|model| model.id.as_str())
                && self.model(id).is_some(),
        }
    }

    fn contains_model(&self, id: Option<&str>) -> bool {
        id.is_none_or(|id| self.model(id).is_some())
    }

    fn validate_model_settings(&self, selection: &ModelSelection) -> Result<(), &'static str> {
        if !self.contains_model(selection.id.as_deref()) {
            return Err("模型已不在当前 Bot 的 Host 目录中，请重新选择模型。");
        }
        let available = self.model_options(selection.id.as_deref());
        for (option_id, value_id) in &selection.options {
            let option = available
                .iter()
                .find(|option| option.id == *option_id)
                .ok_or("模型选项已不在当前 Host 目录中，请重新加载目录。")?;
            if !option.values.iter().any(|value| value.id == *value_id) {
                return Err("模型选项值已不在当前 Host 目录中，请重新加载目录。");
            }
        }
        Ok(())
    }

    fn validate_approval(&self, selection: &ApprovalSelection) -> Result<(), &'static str> {
        if self.approval_choices().iter().any(|choice| {
            choice.permission == selection.permission && choice.mode == selection.mode
        }) {
            Ok(())
        } else {
            Err("审批设置不在当前 Agent 的目录中，请重新选择。")
        }
    }

    fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.id == id)
    }

    fn default_model(&self) -> Option<&Model> {
        self.models
            .iter()
            .find(|model| model.label.to_ascii_lowercase().starts_with("default"))
    }
}

fn parse_model(raw: &Value) -> Option<Model> {
    let id = raw["id"].as_str().filter(|id| !id.is_empty())?.to_owned();
    let label = raw["name"].as_str().filter(|name| !name.is_empty())?.to_owned();
    let options = raw["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_option)
        .collect();
    Some(Model { id, label, options })
}

fn parse_option(raw: &Value) -> Option<ModelOption> {
    let id = raw["id"].as_str().filter(|id| !id.is_empty())?.to_owned();
    let label = raw["name"].as_str().filter(|name| !name.is_empty())?.to_owned();
    let values = raw["values"]
        .as_array()?
        .iter()
        .filter_map(|value| {
            Some(ModelOptionValue {
                id: value["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
                label: value["name"].as_str().filter(|name| !name.is_empty())?.to_owned(),
            })
        })
        .collect();
    Some(ModelOption {
        id,
        label,
        default: raw["default"].as_str().map(str::to_owned),
        values,
    })
}

fn parse_mode(raw: &Value) -> Option<AgentMode> {
    Some(AgentMode {
        id: raw["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
        label: raw["name"].as_str().filter(|name| !name.is_empty())?.to_owned(),
    })
}

fn inherited_model(bot: &BotSummary) -> ModelSelection {
    let options = bot.config["modelOptions"]
        .as_object()
        .into_iter()
        .flat_map(|options| options.iter())
        .filter_map(|(key, value)| value.as_str().map(|value| (key.clone(), value.to_owned())))
        .collect();
    ModelSelection {
        id: bot.config["model"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(str::to_owned),
        options,
    }
}

fn inherited_approval(bot: &BotSummary) -> ApprovalSelection {
    ApprovalSelection {
        permission: bot.config["permission"]
            .as_str()
            .unwrap_or("ask")
            .to_owned(),
        mode: bot.config["mode"].as_str().map(str::to_owned),
    }
}

fn login_profile(config: &Value) -> Result<Value, &'static str> {
    match config.get("loginProfile") {
        None | Some(Value::Null) | Some(Value::String("")) => Ok(Value::Null),
        Some(Value::String(profile)) => Ok(Value::String(profile.clone())),
        _ => Err("Bot 登录配置不可识别；目前只能沿用 Bot 默认设置。"),
    }
}

fn bot(snapshot: &Snapshot, bot_id: &str) -> Result<&BotSummary, &'static str> {
    snapshot
        .bots
        .iter()
        .find(|bot| bot.id == bot_id)
        .ok_or("所选 Bot 已不存在，请刷新后重试。")
}

fn hello(snapshot: &Snapshot) -> Option<Value> {
    snapshot
        .page_data
        .get("hello")
        .and_then(|raw| serde_json::from_str(raw).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snapshot() -> Snapshot {
        Snapshot {
            online: true,
            selected_bot: Some("bot-a".into()),
            page_data: [
                (
                    "hello".into(),
                    json!({"startThread": true, "threadModel": true, "projects": true}).to_string(),
                ),
                (
                    "agentModels".into(),
                    json!({
                        "_backend":"claude",
                        "_loginProfile":null,
                        "models":[
                            {"id":"default-claude","name":"Default Claude","options":[{"id":"effort","name":"Effort","default":"medium","values":[{"id":"low","name":"Low"},{"id":"medium","name":"Medium"},{"id":"high","name":"High"}]}]},
                            {"id":"sonnet","name":"Sonnet","options":[{"id":"effort","name":"Effort","default":"low","values":[{"id":"low","name":"Low"},{"id":"high","name":"High"}]}]},
                            {"id":"opus","name":"Opus"}
                        ],
                        "currentModelId":"sonnet",
                        "defaultModelOptions":true,
                        "modes":[{"id":"auto","name":"Auto"},{"id":"plan","name":"Plan"}]
                    })
                    .to_string(),
                ),
            ]
            .into(),
            bots: vec![BotSummary {
                id: "bot-a".into(),
                name: "A".into(),
                backend: "claude".into(),
                status: "idle".into(),
                activity: String::new(),
                unread: 0,
                config: json!({
                    "cwd":"/home/a",
                    "projects":["/work/one","/work/two"],
                    "loginProfile":null,
                    "model":"sonnet",
                    "modelOptions":{"effort":"low"},
                    "permission":"ask",
                    "mode":"plan"
                }),
            }],
            ..Snapshot::default()
        }
    }

    #[test]
    fn setup_preserves_inherited_settings_and_serializes_only_explicit_checked_overrides() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap(), Value::Null);
        choices
            .choose_folder("bot-a", Some("/work/two".into()))
            .unwrap();
        choices
            .choose_model(&snapshot, "bot-a", Some("opus".into()))
            .unwrap();
        choices
            .choose_approval(&snapshot, "bot-a", "approve")
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({
                "cwd":"/work/two",
                "model":{"id":"opus","options":{}},
                "approval":{"permission":"auto","mode":null}
            })
        );
        assert_eq!(snapshot.bots[0].config["permission"], "ask");
    }

    #[test]
    fn setup_rejects_stale_bot_catalog_model_options_modes_and_offline_overrides() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_model(&snapshot, "bot-a", Some("sonnet".into()))
            .unwrap();
        choices
            .choose_model_option(&snapshot, "bot-a", "effort", Some("high"))
            .unwrap();
        let mut changed = snapshot.clone();
        changed.page_data.insert(
            "agentModels".into(),
            json!({"_backend":"claude","_loginProfile":null,"models":[{"id":"sonnet","name":"Sonnet","options":[{"id":"effort","name":"Effort","values":[{"id":"low","name":"Low"}]}]}],"modes":[]}).to_string(),
        );
        assert!(choices.setup(&changed, "bot-a").is_err());
        let mut offline = snapshot;
        offline.online = false;
        assert!(choices.setup(&offline, "bot-a").is_err());
        assert!(choices.setup(&changed, "other-bot").is_err());
    }

    #[test]
    fn catalog_requires_the_target_bots_backend_and_exact_login_profile() {
        let mut snapshot = snapshot();
        snapshot.page_data.insert(
            "agentModels".into(),
            json!({"_backend":"codex","_loginProfile":"work","models":[{"id":"m","name":"M"}]}).to_string(),
        );
        assert!(Catalog::for_bot(&snapshot, "bot-a").is_err());
        assert!(Catalog::refresh_request(&snapshot, "bot-a").is_err());
        snapshot.selected_bot = None;
        let request = Catalog::refresh_request(&snapshot, "bot-a").unwrap();
        assert_eq!(request["backend"], "claude");
        assert_eq!(request["loginProfile"], Value::Null);
        assert_eq!(request["refresh"], true);
    }

    #[test]
    fn model_choices_and_options_are_only_catalog_values() {
        let snapshot = snapshot();
        let catalog = Catalog::for_bot(&snapshot, "bot-a").unwrap();
        assert_eq!(
            catalog.model_choices().iter().map(|choice| choice.id.clone()).collect::<Vec<_>>(),
            vec![None, Some("sonnet".into()), Some("opus".into())]
        );
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_model(&snapshot, "bot-a", Some("sonnet".into()))
            .unwrap();
        assert!(choices.choose_model(&snapshot, "bot-a", Some("custom-model".into())).is_err());
        assert!(choices.choose_model_option(&snapshot, "bot-a", "effort", Some("unknown")).is_err());
        choices
            .choose_model_option(&snapshot, "bot-a", "effort", Some("high"))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap()["model"],
            json!({"id":"sonnet","options":{"effort":"high"}})
        );
    }

    #[test]
    fn approval_permission_is_distinct_from_agent_mode_and_only_listed_modes_are_selectable() {
        let snapshot = snapshot();
        let catalog = Catalog::for_bot(&snapshot, "bot-a").unwrap();
        let choices = catalog.approval_choices();
        assert_eq!(choices[0].id, "mode:auto");
        assert_eq!(choices[0].permission, "ask");
        assert_eq!(choices[0].mode.as_deref(), Some("auto"));
        assert_eq!(choices[1].mode.as_deref(), Some("plan"));
        assert_eq!(choices[2].permission, "auto");
        assert_eq!(choices[2].mode, None);
        let mut selected = Choices::default();
        selected.select_bot(Some("bot-a".into()));
        selected
            .choose_approval(&snapshot, "bot-a", "mode:plan")
            .unwrap();
        assert_eq!(
            selected.setup(&snapshot, "bot-a").unwrap()["approval"],
            json!({"permission":"ask","mode":"plan"})
        );
        assert!(selected.choose_approval(&snapshot, "bot-a", "mode:unlisted").is_err());
    }

    #[test]
    fn selecting_another_bot_discards_every_override_and_missing_catalog_keeps_defaults() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_folder("bot-a", Some("/work/one".into()))
            .unwrap();
        choices
            .choose_model(&snapshot, "bot-a", Some("sonnet".into()))
            .unwrap();
        choices
            .choose_approval(&snapshot, "bot-a", "mode:plan")
            .unwrap();
        choices.select_bot(Some("bot-b".into()));
        assert_eq!(choices.folder(), None);
        assert_eq!(choices.model(), None);
        assert_eq!(choices.approval(), None);
        assert!(choices.setup(&snapshot, "bot-b").is_err());
        let mut no_catalog = snapshot;
        no_catalog.page_data.remove("agentModels");
        assert!(Catalog::for_bot(&no_catalog, "bot-a").is_err());
        let mut defaults = Choices::default();
        defaults.select_bot(Some("bot-a".into()));
        assert_eq!(defaults.setup(&no_catalog, "bot-a").unwrap(), Value::Null);
    }

    #[test]
    fn current_page_catalog_is_unavailable_for_a_different_selected_bot_context() {
        let mut snapshot = snapshot();
        snapshot.bots.push(BotSummary {
            id: "bot-b".into(),
            name: "B".into(),
            backend: "codex".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({"loginProfile":"work"}),
        });
        assert!(Catalog::for_bot(&snapshot, "bot-b").is_err());
        assert!(Catalog::refresh_request(&snapshot, "bot-b").is_err());
    }

    #[test]
    fn folder_selection_keeps_the_existing_bot_ownership_and_capability_checks() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_folder("bot-a", Some("/work/two".into()))
            .unwrap();
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap()["cwd"], "/work/two");
        assert!(choices.choose_folder("other-bot", Some("/tmp".into())).is_err());
        let mut unsupported = snapshot;
        unsupported
            .page_data
            .insert("hello".into(), json!({"startThread":true}).to_string());
        assert!(Choices::available_folders(&unsupported, "bot-a").is_err());
    }
}
