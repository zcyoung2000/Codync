use codync_nshm::{BotSummary, Snapshot};
use serde_json::{Value, json};
use std::collections::BTreeMap;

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
pub struct AgentSelection {
    pub backend: String,
    pub login_profile: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentChoice {
    pub backend: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginChoice {
    pub id: Option<String>,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceChoice {
    Here,
    Worktree,
}

impl PlaceChoice {
    pub fn id(self) -> &'static str {
        match self {
            Self::Here => "here",
            Self::Worktree => "worktree",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Here => "在 Bot 工作区中运行",
            Self::Worktree => "在独立 worktree 中运行",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "here" => Some(Self::Here),
            "worktree" => Some(Self::Worktree),
            _ => None,
        }
    }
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    owner_bot_id: Option<String>,
    folder: Option<String>,
    agent: Option<AgentSelection>,
    model: Option<ModelSelection>,
    approval: Option<ApprovalSelection>,
    place: Option<PlaceChoice>,
}

impl Choices {
    pub fn select_bot(&mut self, bot_id: Option<String>) {
        if self.owner_bot_id != bot_id {
            self.owner_bot_id = bot_id;
            self.folder = None;
            self.agent = None;
            self.model = None;
            self.approval = None;
            self.place = None;
        }
    }

    pub fn folder(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    pub fn model(&self) -> Option<&ModelSelection> {
        self.model.as_ref()
    }

    pub fn agent(&self) -> Option<&AgentSelection> {
        self.agent.as_ref()
    }

    pub fn effective_agent(
        &self,
        snapshot: &Snapshot,
        bot_id: &str,
    ) -> Result<AgentSelection, &'static str> {
        self.ensure_owner(bot_id)?;
        match &self.agent {
            Some(agent) => Ok(agent.clone()),
            None => {
                let bot = bot(snapshot, bot_id)?;
                Ok(AgentSelection {
                    backend: bot.backend.clone(),
                    login_profile: bot_login_profile(bot)?,
                })
            }
        }
    }

    pub fn available_agents(
        &self,
        snapshot: &Snapshot,
        bot_id: &str,
    ) -> Result<Vec<AgentChoice>, &'static str> {
        if !snapshot.online {
            return Err("Host 未连接；目前只能沿用 Bot 的 Agent 与登录配置。");
        }
        let hello = hello(snapshot).ok_or("Host Agent 目录尚未就绪。")?;
        if hello["startThread"] != true {
            return Err("当前 Host 未提供创建线程能力。");
        }
        let bot = bot(snapshot, bot_id)?;
        let bot_backend = bot.backend.as_str();
        let selected_backend = self.agent.as_ref().map(|agent| agent.backend.as_str());
        let can_switch_agent = hello["threadAgent"] == true;
        let backends = hello["backends"]
            .as_array()
            .ok_or("Host 未提供 Agent 列表；目前只能沿用 Bot 设置。")?;
        let mut choices = Vec::new();
        for backend in backends {
            let Some(id) = backend["id"].as_str().filter(|id| !id.trim().is_empty()) else {
                continue;
            };
            let selected_agent = id == bot_backend || Some(id) == selected_backend;
            if id != bot_backend && !can_switch_agent {
                continue;
            }
            let has_signed_in_profile = hello["threadLogins"] == true
                && backend["loginProfiles"]
                    .as_array()
                    .is_some_and(|profiles| profiles.iter().any(|profile| profile["signedIn"] == true));
            if !selected_agent
                && (backend["available"] != true
                    || (backend["signedIn"] == false && !has_signed_in_profile))
            {
                continue;
            }
            choices.push(AgentChoice {
                backend: id.to_owned(),
                name: backend["name"]
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or(id)
                    .to_owned(),
            });
        }
        if !choices.iter().any(|choice| choice.backend == bot_backend) {
            choices.push(AgentChoice {
                backend: bot_backend.to_owned(),
                name: bot_backend.to_owned(),
            });
        }
        Ok(choices)
    }

    pub fn available_logins(
        &self,
        snapshot: &Snapshot,
        bot_id: &str,
        backend_id: &str,
    ) -> Result<Vec<LoginChoice>, &'static str> {
        if !snapshot.online {
            return Err("Host 未连接；目前只能沿用 Bot 登录配置。");
        }
        let hello = hello(snapshot).ok_or("Host Agent 目录尚未就绪。")?;
        let bot = bot(snapshot, bot_id)?;
        let current_profile = bot_login_profile(bot)?;
        let backends = hello["backends"]
            .as_array()
            .ok_or("Host 未提供 Agent 登录目录。");
        let backends = backends?;
        let backend = backends
            .iter()
            .find(|backend| backend["id"].as_str() == Some(backend_id))
            .ok_or("所选 Agent 已不在 Host 目录中，请刷新后重试。")?;
        let is_current_agent = bot.backend == backend_id;
        let selected = self.agent.as_ref().filter(|agent| agent.backend == backend_id);
        let selected_profile = selected
            .map(|agent| agent.login_profile.as_deref())
            .unwrap_or_else(|| {
                if is_current_agent {
                    current_profile.as_deref()
                } else {
                    None
                }
            });
        if hello["threadLogins"] != true {
            if (backend_id == bot.backend && selected_profile != current_profile.as_deref())
                || (backend_id != bot.backend && selected_profile.is_some())
            {
                return Err("当前 Host 未声明新线程登录配置选择能力。");
            }
            return Ok(vec![LoginChoice {
                id: selected_profile.map(str::to_owned),
                label: selected_profile
                    .and_then(|id| {
                        backend["loginProfiles"]
                            .as_array()
                            .and_then(|profiles| profiles.iter().find(|profile| profile["id"] == id))
                            .and_then(|profile| profile["name"].as_str())
                    })
                    .unwrap_or("Agent 默认 / Bot 登录")
                    .to_owned(),
            }]);
        }
        let mut choices = Vec::new();
        if backend["signedIn"] != false
            || ((is_current_agent && current_profile.is_none())
                || selected.is_some_and(|agent| agent.login_profile.is_none()))
        {
            choices.push(LoginChoice {
                id: None,
                label: backend["defaultLoginProfile"]["name"]
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or("默认登录")
                    .to_owned(),
            });
        }
        for profile in backend["loginProfiles"].as_array().into_iter().flatten() {
            let Some(id) = profile["id"].as_str().filter(|id| !id.trim().is_empty()) else {
                continue;
            };
            let selected = selected_profile == Some(id);
            if profile["signedIn"] == true || selected {
                choices.push(LoginChoice {
                    id: Some(id.to_owned()),
                    label: profile["name"]
                        .as_str()
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or("登录配置")
                        .to_owned(),
                });
            }
        }
        if choices.is_empty() {
            return Err("Host 没有提供可用的登录配置；目前只能沿用 Bot 设置。");
        }
        Ok(choices)
    }

    pub fn choose_agent(
        &mut self,
        snapshot: &Snapshot,
        bot_id: &str,
        backend_id: &str,
        login_profile: Option<String>,
    ) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        let bot = bot(snapshot, bot_id)?;
        let bot_profile = bot_login_profile(bot)?;
        let hello = hello(snapshot).ok_or("Host Agent 目录尚未就绪。")?;
        if !snapshot.online || hello["startThread"] != true {
            return Err("Host 未连接或不支持创建线程；未更改新线程设置。");
        }
        if backend_id != bot.backend && hello["threadAgent"] != true {
            return Err("当前 Host 未声明新线程 Agent 选择能力。");
        }
        let backend = hello["backends"]
            .as_array()
            .and_then(|backends| {
                backends
                    .iter()
                    .find(|backend| backend["id"].as_str() == Some(backend_id))
            })
            .ok_or("所选 Agent 已不在 Host 目录中，请刷新后重试。")?;
        let is_current = backend_id == bot.backend && login_profile == bot_profile;
        if backend["available"] != true && !is_current {
            return Err("所选 Agent 当前不可用；未更改新线程设置。");
        }
        let login_changed = if backend_id == bot.backend {
            login_profile != bot_profile
        } else {
            login_profile.is_some()
        };
        if login_changed && hello["threadLogins"] != true {
            return Err("当前 Host 未声明新线程登录配置选择能力。");
        }
        if let Some(profile_id) = login_profile.as_deref() {
            let profile = backend["loginProfiles"]
                .as_array()
                .and_then(|profiles| profiles.iter().find(|profile| profile["id"] == profile_id))
                .ok_or("所选登录配置已不在 Host 目录中，请刷新后重试。")?;
            if profile["signedIn"] != true && !is_current {
                return Err("所选登录配置尚未登录；未更改新线程设置。");
            }
        } else {
            if backend["available"] != true && !is_current {
                return Err("所选 Agent 当前不可用；未更改新线程设置。");
            }
            if backend["signedIn"] != true && !is_current {
                return Err("该 Agent 的默认登录尚未就绪；未更改新线程设置。");
            }
        }
        let next = if is_current {
            None
        } else {
            Some(AgentSelection {
                backend: backend_id.to_owned(),
                login_profile,
            })
        };
        if self.agent != next {
            self.agent = next;
            self.model = None;
            self.approval = None;
        }
        Ok(())
    }

    pub fn clear_agent(&mut self, bot_id: &str) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        if self.agent.take().is_some() {
            self.model = None;
            self.approval = None;
        }
        Ok(())
    }

    pub fn approval(&self) -> Option<&ApprovalSelection> {
        self.approval.as_ref()
    }

    pub fn place(&self) -> Option<PlaceChoice> {
        self.place
    }

    pub fn can_choose_place(snapshot: &Snapshot, bot_id: &str, folder: Option<&str>) -> bool {
        Self::place_unavailable_reason(snapshot, bot_id, folder).is_none()
    }

    pub fn place_unavailable_reason(
        snapshot: &Snapshot,
        bot_id: &str,
        folder: Option<&str>,
    ) -> Option<&'static str> {
        if !snapshot.online {
            return Some("Host 未连接；无法核对线程工作区位置。");
        }
        let Some(hello) = hello(snapshot) else {
            return Some("Host 线程能力尚未就绪。");
        };
        if hello["threadPlace"] != true {
            return Some("Host 未声明线程工作区位置能力。");
        }
        let Some(bot) = snapshot.bots.iter().find(|bot| bot.id == bot_id) else {
            return Some("所选 Bot 已不存在，请刷新后重试。");
        };
        let Some(projects) = bot.config["projects"].as_array() else {
            return Some("Host 未提供该 Bot 的项目目录元数据。");
        };
        let folder = folder
            .or_else(|| projects.first().and_then(Value::as_str))
            .or_else(|| bot.config["cwd"].as_str());
        let Some(folder) = folder else {
            return Some("该 Bot 没有可核对的工作目录。");
        };
        let is_git_project = projects.iter().enumerate().any(|(index, project)| {
            project.as_str() == Some(folder) && bot.config["projectGitRepos"][index] == true
        });
        (!is_git_project).then_some("所选目录不是 Host 标记的 Git 项目；位置由 Bot 规则决定。")
    }

    pub fn choose_place(
        &mut self,
        snapshot: &Snapshot,
        bot_id: &str,
        folder: Option<&str>,
        place: Option<PlaceChoice>,
    ) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        if place.is_some()
            && let Some(reason) = Self::place_unavailable_reason(snapshot, bot_id, folder)
        {
            return Err(reason);
        }
        self.place = place;
        Ok(())
    }

    pub fn choose_folder(
        &mut self,
        bot_id: &str,
        folder: Option<String>,
    ) -> Result<(), &'static str> {
        self.ensure_owner(bot_id)?;
        if self.folder != folder {
            self.folder = folder;
            self.place = None;
        }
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
            return Err("该模型不在当前 Bot 的 Host 模型目录中，请重新加载目录。");
        }
        let inherited = inherited_model(bot(snapshot, bot_id)?);
        let same_as_current = self
            .model
            .as_ref()
            .filter(|selection| selection.id == model_id)
            .cloned();
        let same_as_inherited = (inherited.id == model_id
            || (model_id.is_none()
                && inherited.id.as_deref().is_some_and(|id| {
                    catalog
                        .default_model()
                        .is_some_and(|default| default.id.as_str() == id)
                })))
        .then_some(inherited);
        let selection = same_as_current
            .or(same_as_inherited)
            .unwrap_or(ModelSelection {
                id: model_id,
                options: BTreeMap::new(),
            });
        catalog.validate_model_settings(&selection)?;
        self.model = Some(selection);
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
        let mut selected = self.model.clone().unwrap_or_else(|| inherited_model(bot));
        if !catalog.contains_model(selected.id.as_deref()) {
            return Err("Bot 当前模型未出现在匹配目录中；请先选择一个已列出的模型。");
        }
        let option = catalog
            .model_options(selected.id.as_deref())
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
        let choice = Catalog::for_bot(snapshot, bot_id)?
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
        let bot = snapshot
            .bots
            .iter()
            .find(|bot| bot.id == bot_id)
            .ok_or("所选 Bot 已不存在，请刷新后重试。")?;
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
        if let Some(agent) = &self.agent {
            self.validate_agent(snapshot, bot_id, agent)?;
            setup.insert("backend".into(), json!(agent.backend));
            let hello = hello(snapshot).ok_or("Host Agent 目录尚未就绪。")?;
            if hello["threadLogins"] == true {
                setup.insert(
                    "loginProfile".into(),
                    json!(agent.login_profile.as_deref().unwrap_or_default()),
                );
            }
        }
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
        if let Some(place) = self.place {
            if let Some(reason) =
                Self::place_unavailable_reason(snapshot, bot_id, self.folder.as_deref())
            {
                return Err(reason);
            }
            setup.insert("place".into(), json!(place.id()));
        }
        if setup.is_empty() {
            Ok(Value::Null)
        } else {
            Ok(Value::Object(setup))
        }
    }

    fn validate_agent(
        &self,
        snapshot: &Snapshot,
        bot_id: &str,
        agent: &AgentSelection,
    ) -> Result<(), &'static str> {
        if !snapshot.online {
            return Err("Host 已断开；未创建新线程。");
        }
        let current_bot = bot(snapshot, bot_id)?;
        let hello = hello(snapshot).ok_or("Host Agent 目录尚未就绪。")?;
        if hello["startThread"] != true {
            return Err("当前 Host 未提供创建线程能力。");
        }
        if agent.backend != current_bot.backend && hello["threadAgent"] != true {
            return Err("当前 Host 未声明新线程 Agent 选择能力。");
        }
        let backend = hello["backends"]
            .as_array()
            .and_then(|backends| {
                backends
                    .iter()
                    .find(|backend| backend["id"].as_str() == Some(agent.backend.as_str()))
            })
            .ok_or("所选 Agent 已不在 Host 目录中，请重新选择。")?;
        let is_current = agent.backend == current_bot.backend
            && agent.login_profile.as_deref() == bot_login_profile(current_bot)?.as_deref();
        if backend["available"] != true && !is_current {
            return Err("所选 Agent 当前不可用；未创建新线程。");
        }
        let current_profile = bot_login_profile(current_bot)?;
        if agent.login_profile.as_deref() != current_profile.as_deref()
            && hello["threadLogins"] != true
        {
            return Err("当前 Host 未声明新线程登录配置选择能力。");
        }
        match agent.login_profile.as_deref() {
            Some(profile_id) => {
                let signed_in = backend["loginProfiles"]
                    .as_array()
                    .and_then(|profiles| {
                        profiles.iter().find(|profile| {
                            profile["id"].as_str() == Some(profile_id)
                        })
                    })
                    .is_some_and(|profile| profile["signedIn"] == true);
                if !signed_in {
                    return Err("所选登录配置当前未登录；未创建新线程。");
                }
            }
            None if backend["available"] != true || backend["signedIn"] != true => {
                return Err("该 Agent 的默认登录当前未就绪或不可用；未创建新线程。");
            }
            None => {}
        }
        Ok(())
    }

    fn ensure_owner(&self, bot_id: &str) -> Result<(), &'static str> {
        if self.owner_bot_id.as_deref() != Some(bot_id) {
            Err("线程设置目标已变化，请重新选择 Bot。")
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
        let backend = bot.backend.as_str();
        if backend.trim().is_empty() || backend == "custom" {
            return Err("该 Bot 没有可查询的 Agent 模型目录；目前只能沿用 Bot 默认设置。");
        }
        let login_profile = bot.config["loginProfile"].clone();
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
            _ => return Err("Host Agent 模式目录格式不可识别；目前只能沿用 Bot 默认设置。"),
        };
        Ok(Self {
            models,
            current_model_id: raw["currentModelId"].as_str().map(str::to_owned),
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
        let backend = bot.backend.as_str();
        if backend.trim().is_empty() || backend == "custom" {
            return Err("该 Bot 没有可查询的 Agent 模型目录。");
        }
        let login_profile = bot.config["loginProfile"].clone();
        if !login_profile.is_null() && !login_profile.is_string() {
            return Err("Bot 登录配置不可识别，无法请求匹配的模型目录。");
        }
        if let Some(selected) = snapshot
            .selected_bot
            .as_ref()
            .and_then(|id| snapshot.bots.iter().find(|bot| &bot.id == id))
            && (selected.backend != backend || selected.config["loginProfile"] != login_profile)
        {
            return Err(
                "Runtime 只接受当前主聊天 Bot 的 Agent/登录配置；未切换主聊天，暂不能为此 Bot选择覆盖项。",
            );
        }
        Ok(json!({
            "backend": backend,
            "loginProfile": login_profile,
            "refresh": true,
        }))
    }

    pub fn model_choices(&self) -> Vec<ModelChoice> {
        let default = self.default_model();
        let default_label = default
            .map(|model| model.label.clone())
            .or_else(|| {
                self.current_model_id
                    .as_deref()
                    .and_then(|id| self.model(id))
                    .map(|model| format!("默认 · {}", model.label))
            })
            .unwrap_or_else(|| "Agent 默认".into());
        let mut choices = vec![ModelChoice {
            id: None,
            label: default_label,
        }];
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
            Some(id) if Some(id) != self.default_model().map(|model| model.id.as_str()) => self
                .model(id)
                .map(|model| model.label.clone())
                .unwrap_or_else(|| "Bot 当前模型".into()),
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

    pub fn model_name(&self, id: Option<&str>) -> Option<&str> {
        match id {
            Some(id) => self.model(id).map(|model| model.label.as_str()),
            None => self
                .default_model()
                .map(|model| model.label.as_str())
                .or_else(|| {
                    self.current_model_id
                        .as_deref()
                        .and_then(|id| self.model(id))
                        .map(|model| model.label.as_str())
                }),
        }
    }

    pub fn inherited_model(
        snapshot: &Snapshot,
        bot_id: &str,
    ) -> Result<ModelSelection, &'static str> {
        bot(snapshot, bot_id).map(inherited_model)
    }

    pub fn inherited_approval(
        snapshot: &Snapshot,
        bot_id: &str,
    ) -> Result<ApprovalSelection, &'static str> {
        bot(snapshot, bot_id).map(inherited_approval)
    }

    pub fn model_options(&self, id: Option<&str>) -> &[ModelOption] {
        let model = match id {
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
        model.map(|model| model.options.as_slice()).unwrap_or(&[])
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
            .find(|choice| choice.permission == approval.permission && choice.mode == approval.mode)
            .map(|choice| choice.label)
            .unwrap_or_else(|| "Bot 当前审批设置".into())
    }

    fn offers_model(&self, id: Option<&str>) -> bool {
        match id {
            None => true,
            Some(id) => {
                Some(id) != self.default_model().map(|model| model.id.as_str())
                    && self.model(id).is_some()
            }
        }
    }

    fn contains_model(&self, id: Option<&str>) -> bool {
        id.is_none_or(|id| self.model(id).is_some())
    }

    fn validate_model_settings(&self, selection: &ModelSelection) -> Result<(), &'static str> {
        if !self.contains_model(selection.id.as_deref()) {
            return Err("模型已不在当前 Bot 的 Host 目录中，请重新选择模型。");
        }
        let options = self.model_options(selection.id.as_deref());
        for (option_id, value_id) in &selection.options {
            let option = options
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
    let label = raw["name"]
        .as_str()
        .filter(|name| !name.is_empty())?
        .to_owned();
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
    let label = raw["name"]
        .as_str()
        .filter(|name| !name.is_empty())?
        .to_owned();
    let values = raw["values"]
        .as_array()?
        .iter()
        .filter_map(|value| {
            Some(ModelOptionValue {
                id: value["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
                label: value["name"]
                    .as_str()
                    .filter(|name| !name.is_empty())?
                    .to_owned(),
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
        label: raw["name"]
            .as_str()
            .filter(|name| !name.is_empty())?
            .to_owned(),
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

fn bot<'a>(snapshot: &'a Snapshot, bot_id: &str) -> Result<&'a BotSummary, &'static str> {
    snapshot
        .bots
        .iter()
        .find(|bot| bot.id == bot_id)
        .ok_or("所选 Bot 已不存在，请刷新后重试。")
}

fn bot_login_profile(bot: &BotSummary) -> Result<Option<String>, &'static str> {
    match bot.config.get("loginProfile") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(profile)) if profile.is_empty() => Ok(None),
        Some(Value::String(profile)) => Ok(Some(profile.clone())),
        Some(_) => Err("Bot 登录配置不可识别；请刷新 Bot 状态后重试。"),
    }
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
                    json!({"startThread": true, "threadModel": true, "projects": true, "threadPlace": true})
                        .to_string(),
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
                    "projectGitRepos":[true,false],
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

    fn agent_snapshot() -> Snapshot {
        let mut snapshot = snapshot();
        snapshot.bots[0].config["loginProfile"] = json!("claude-work");
        snapshot.page_data.insert(
            "hello".into(),
            json!({
                "startThread":true,
                "threadModel":true,
                "threadAgent":true,
                "threadLogins":true,
                "backends":[
                    {"id":"claude","name":"Claude","available":true,"signedIn":true,"defaultLoginProfile":{"name":"Default Claude"},"loginProfiles":[{"id":"claude-work","name":"Claude Work","signedIn":true}]},
                    {"id":"codex","name":"Codex","available":true,"signedIn":true,"defaultLoginProfile":{"name":"Default Codex"},"loginProfiles":[{"id":"codex-work","name":"Codex Work","signedIn":true}]},
                    {"id":"profile-only","name":"Profile only","available":true,"signedIn":false,"loginProfiles":[{"id":"profile-ready","name":"Profile ready","signedIn":true}]},
                    {"id":"signed-out","name":"Signed out","available":true,"signedIn":false,"loginProfiles":[{"id":"not-ready","name":"Not ready","signedIn":false}]},
                    {"id":"missing","name":"Missing","available":false,"signedIn":false,"loginProfiles":[]}
                ]
            })
            .to_string(),
        );
        snapshot
    }

    #[test]
    fn setup_omits_unmodified_bot_defaults_and_sends_only_a_current_project() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap(), Value::Null);
        choices
            .choose_folder("bot-a", Some("/work/two".into()))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({"cwd":"/work/two"})
        );
    }

    #[test]
    fn agent_and_login_overrides_are_exact_host_setup_fields_and_do_not_select_a_bot() {
        let snapshot = agent_snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));

        choices
            .choose_agent(&snapshot, "bot-a", "codex", Some("codex-work".into()))
            .unwrap();

        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({"backend":"codex","loginProfile":"codex-work"})
        );
        assert_eq!(snapshot.selected_bot.as_deref(), Some("bot-a"));
        assert_eq!(snapshot.bots[0].config["loginProfile"], "claude-work");

        let mut profile_choice = Choices::default();
        profile_choice.select_bot(Some("bot-a".into()));
        assert!(profile_choice
            .available_agents(&snapshot, "bot-a")
            .unwrap()
            .iter()
            .any(|agent| agent.backend == "profile-only"));
        assert_eq!(
            profile_choice
                .available_logins(&snapshot, "bot-a", "profile-only")
                .unwrap()
                .iter()
                .map(|choice| choice.id.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("profile-ready")]
        );
        profile_choice
            .choose_agent(
                &snapshot,
                "bot-a",
                "profile-only",
                Some("profile-ready".into()),
            )
            .unwrap();
        assert_eq!(profile_choice.setup(&snapshot, "bot-a").unwrap()["backend"], "profile-only");
    }

    #[test]
    fn selecting_an_agent_default_is_explicit_and_unmodified_bot_login_remains_inherited() {
        let snapshot = agent_snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));

        choices
            .choose_agent(&snapshot, "bot-a", "codex", None)
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({"backend":"codex","loginProfile":""})
        );
        choices
            .choose_agent(&snapshot, "bot-a", "claude", Some("claude-work".into()))
            .unwrap();
        assert!(choices.agent().is_none());
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap(), Value::Null);
    }

    #[test]
    fn agent_and_login_overrides_require_host_capabilities_and_fresh_available_choices() {
        let snapshot = agent_snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        assert!(choices
            .choose_agent(&snapshot, "bot-a", "signed-out", None)
            .is_err());
        assert!(choices
            .choose_agent(&snapshot, "bot-a", "missing", None)
            .is_err());
        assert!(choices
            .choose_agent(&snapshot, "bot-a", "codex", Some("unknown".into()))
            .is_err());

        let mut no_agent_capability = snapshot.clone();
        let mut hello: Value = serde_json::from_str(no_agent_capability.page_data.get("hello").unwrap()).unwrap();
        hello["threadAgent"] = Value::Bool(false);
        no_agent_capability.page_data.insert("hello".into(), hello.to_string());
        assert!(choices
            .choose_agent(&no_agent_capability, "bot-a", "codex", None)
            .is_err());
        assert!(choices
            .available_agents(&no_agent_capability, "bot-a")
            .unwrap()
            .iter()
            .all(|agent| agent.backend == "claude"));

        let mut no_login_capability = snapshot.clone();
        let mut hello: Value = serde_json::from_str(no_login_capability.page_data.get("hello").unwrap()).unwrap();
        hello["threadLogins"] = Value::Bool(false);
        no_login_capability.page_data.insert("hello".into(), hello.to_string());
        assert!(choices
            .choose_agent(&no_login_capability, "bot-a", "claude", None)
            .is_err());
        assert!(choices
            .choose_agent(&no_login_capability, "bot-a", "codex", Some("codex-work".into()))
            .is_err());
        assert!(choices
            .choose_agent(&no_login_capability, "bot-a", "codex", None)
            .is_ok());
        assert_eq!(
            choices.setup(&no_login_capability, "bot-a").unwrap(),
            json!({"backend":"codex"})
        );

        let mut stale = snapshot.clone();
        stale.page_data.insert(
            "hello".into(),
            json!({"startThread":true,"threadAgent":true,"threadLogins":true,"backends":[]}).to_string(),
        );
        assert!(choices.setup(&stale, "bot-a").is_err());
    }

    #[test]
    fn start_thread_revalidates_selected_agent_and_login_against_the_latest_snapshot() {
        let snapshot = agent_snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_agent(&snapshot, "bot-a", "codex", Some("codex-work".into()))
            .unwrap();

        let mut signed_out = snapshot.clone();
        let mut hello: Value = serde_json::from_str(signed_out.page_data.get("hello").unwrap()).unwrap();
        hello["backends"][1]["loginProfiles"][0]["signedIn"] = Value::Bool(false);
        signed_out.page_data.insert("hello".into(), hello.to_string());
        assert!(choices.setup(&signed_out, "bot-a").is_err());

        let mut unavailable = snapshot;
        let mut hello: Value = serde_json::from_str(unavailable.page_data.get("hello").unwrap()).unwrap();
        hello["backends"][1]["available"] = Value::Bool(false);
        unavailable.page_data.insert("hello".into(), hello.to_string());
        assert!(choices.setup(&unavailable, "bot-a").is_err());
    }

    #[test]
    fn changing_creation_bot_clears_agent_override_without_changing_selected_bot() {
        let mut snapshot = agent_snapshot();
        snapshot.bots.push(BotSummary {
            id: "bot-b".into(),
            name: "B".into(),
            backend: "codex".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({"loginProfile":"codex-work"}),
        });
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_agent(&snapshot, "bot-a", "codex", Some("codex-work".into()))
            .unwrap();
        assert!(choices.agent().is_some());

        choices.select_bot(Some("bot-b".into()));

        assert!(choices.agent().is_none());
        assert_eq!(choices.setup(&snapshot, "bot-b").unwrap(), Value::Null);
        assert_eq!(snapshot.selected_bot.as_deref(), Some("bot-a"));
    }

    #[test]
    fn setup_rejects_offline_stale_and_foreign_folder_choices() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_folder("bot-a", Some("/work/one".into()))
            .unwrap();
        let mut offline = snapshot.clone();
        offline.online = false;
        assert!(choices.setup(&offline, "bot-a").is_err());
        assert!(choices.setup(&snapshot, "other-bot").is_err());
        assert!(
            choices
                .choose_folder("other-bot", Some("/tmp".into()))
                .is_err()
        );
        assert_eq!(
            Choices::place_unavailable_reason(&snapshot, "bot-a", Some("/work/two")),
            Some("所选目录不是 Host 标记的 Git 项目；位置由 Bot 规则决定。")
        );
        let mut changed = snapshot.clone();
        changed.bots[0].config["projects"] = json!(["/work/other"]);
        assert!(choices.setup(&changed, "bot-a").is_err());
    }

    #[test]
    fn selecting_another_bot_discards_prior_folder_and_missing_capability_refuses_override() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_folder("bot-a", Some("/work/one".into()))
            .unwrap();
        choices.select_bot(Some("bot-b".into()));
        assert_eq!(choices.folder(), None);
        let mut unsupported = snapshot;
        unsupported
            .page_data
            .insert("hello".into(), json!({"startThread":true}).to_string());
        assert!(Choices::available_folders(&unsupported, "bot-a").is_err());
    }

    #[test]
    fn thread_place_is_opt_in_capability_checked_and_bound_to_the_form_bot() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap(), Value::Null);
        choices
            .choose_place(&snapshot, "bot-a", None, Some(PlaceChoice::Worktree))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({"place":"worktree"})
        );
        assert!(
            choices
                .choose_place(
                    &snapshot,
                    "bot-a",
                    Some("/work/two"),
                    Some(PlaceChoice::Here),
                )
                .is_err()
        );
        assert_eq!(choices.place(), Some(PlaceChoice::Worktree));
        assert!(choices.setup(&snapshot, "bot-b").is_err());

        let mut unsupported = snapshot;
        unsupported
            .page_data
            .insert("hello".into(), json!({"startThread":true}).to_string());
        assert!(choices.setup(&unsupported, "bot-a").is_err());
        assert!(
            choices
                .choose_place(&unsupported, "bot-a", None, Some(PlaceChoice::Here))
                .is_err()
        );
        assert_eq!(choices.place(), Some(PlaceChoice::Worktree));
        choices
            .choose_place(&unsupported, "bot-a", None, None)
            .unwrap();
        assert_eq!(choices.setup(&unsupported, "bot-a").unwrap(), Value::Null);
    }

    #[test]
    fn selecting_another_bot_clears_the_thread_place_override() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_place(&snapshot, "bot-a", None, Some(PlaceChoice::Here))
            .unwrap();
        choices.select_bot(Some("bot-b".into()));
        assert_eq!(choices.place(), None);
        assert_eq!(choices.setup(&snapshot, "bot-b").unwrap(), Value::Null);
    }

    #[test]
    fn changing_the_work_folder_discards_its_worktree_place_override() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_place(&snapshot, "bot-a", None, Some(PlaceChoice::Worktree))
            .unwrap();

        choices
            .choose_folder("bot-a", Some("/work/two".into()))
            .unwrap();

        assert_eq!(choices.place(), None);
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({"cwd":"/work/two"})
        );
    }

    #[test]
    fn changing_creation_bot_clears_folder_model_and_approval_overrides() {
        let mut snapshot = snapshot();
        snapshot.bots.push(BotSummary {
            id: "bot-b".into(),
            name: "B".into(),
            backend: "claude".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({
                "cwd":"/home/b",
                "projects":["/work/b"],
                "loginProfile":null,
                "model":"opus",
                "modelOptions":{},
                "permission":"ask",
                "mode":"auto"
            }),
        });
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_folder("bot-a", Some("/work/one".into()))
            .unwrap();
        choices
            .choose_model(&snapshot, "bot-a", Some("opus".into()))
            .unwrap();
        choices
            .choose_approval(&snapshot, "bot-a", "approve")
            .unwrap();

        choices.select_bot(Some("bot-b".into()));

        assert_eq!(choices.folder(), None);
        assert_eq!(choices.model(), None);
        assert_eq!(choices.approval(), None);
        assert_eq!(choices.setup(&snapshot, "bot-b").unwrap(), Value::Null);
        assert_eq!(snapshot.selected_bot.as_deref(), Some("bot-a"));
    }

    #[test]
    fn clearing_overrides_remains_available_when_the_matching_catalog_goes_stale() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_model(&snapshot, "bot-a", Some("opus".into()))
            .unwrap();
        choices
            .choose_approval(&snapshot, "bot-a", "approve")
            .unwrap();

        let mut stale = snapshot.clone();
        stale.page_data.remove("agentModels");
        choices.clear_model("bot-a").unwrap();
        assert!(choices.setup(&stale, "bot-a").is_err());
        choices.clear_approval("bot-a").unwrap();

        assert_eq!(choices.setup(&stale, "bot-a").unwrap(), Value::Null);
    }

    #[test]
    fn explicit_model_and_approval_overrides_are_owner_bound_and_do_not_edit_bot_defaults() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap(), Value::Null);
        choices
            .choose_model(&snapshot, "bot-a", Some("opus".into()))
            .unwrap();
        choices
            .choose_approval(&snapshot, "bot-a", "approve")
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap(),
            json!({
                "model":{"id":"opus","options":{}},
                "approval":{"permission":"auto","mode":null}
            })
        );
        assert_eq!(snapshot.bots[0].config["model"], "sonnet");
        assert_eq!(snapshot.bots[0].config["permission"], "ask");
        assert!(choices.setup(&snapshot, "other-bot").is_err());
    }

    #[test]
    fn model_and_option_choices_are_limited_to_the_matching_agent_catalog() {
        let snapshot = snapshot();
        let catalog = Catalog::for_bot(&snapshot, "bot-a").unwrap();
        assert_eq!(
            catalog
                .model_choices()
                .iter()
                .map(|choice| choice.id.clone())
                .collect::<Vec<_>>(),
            vec![None, Some("sonnet".into()), Some("opus".into())]
        );
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_model(&snapshot, "bot-a", Some("sonnet".into()))
            .unwrap();
        assert!(
            choices
                .choose_model(&snapshot, "bot-a", Some("not-listed".into()))
                .is_err()
        );
        assert!(
            choices
                .choose_model_option(&snapshot, "bot-a", "effort", Some("not-listed"))
                .is_err()
        );
        choices
            .choose_model_option(&snapshot, "bot-a", "effort", Some("high"))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap()["model"],
            json!({"id":"sonnet","options":{"effort":"high"}})
        );
    }

    #[test]
    fn choosing_the_current_model_preserves_its_options_until_the_user_changes_them() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));

        choices
            .choose_model(&snapshot, "bot-a", Some("sonnet".into()))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap()["model"],
            json!({"id":"sonnet","options":{"effort":"low"}})
        );

        choices
            .choose_model_option(&snapshot, "bot-a", "effort", Some("high"))
            .unwrap();
        choices
            .choose_model(&snapshot, "bot-a", Some("sonnet".into()))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap()["model"],
            json!({"id":"sonnet","options":{"effort":"high"}})
        );

        choices
            .choose_model(&snapshot, "bot-a", Some("opus".into()))
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap()["model"],
            json!({"id":"opus","options":{}})
        );
    }

    #[test]
    fn choosing_agent_default_preserves_options_when_bot_already_uses_that_default() {
        let mut snapshot = snapshot();
        snapshot.bots[0].config["model"] = json!("default-claude");
        snapshot.bots[0].config["modelOptions"] = json!({"effort":"medium"});
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));

        choices.choose_model(&snapshot, "bot-a", None).unwrap();

        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap()["model"],
            json!({"id":null,"options":{"effort":"medium"}})
        );
    }

    #[test]
    fn approval_agent_mode_is_not_the_tool_permission_and_unlisted_modes_are_refused() {
        let snapshot = snapshot();
        let catalog = Catalog::for_bot(&snapshot, "bot-a").unwrap();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_approval(&snapshot, "bot-a", "mode:auto")
            .unwrap();
        assert_eq!(
            choices.setup(&snapshot, "bot-a").unwrap()["approval"],
            json!({"permission":"ask","mode":"auto"})
        );
        assert!(
            choices
                .choose_approval(&snapshot, "bot-a", "mode:unlisted")
                .is_err()
        );
        assert_eq!(
            catalog.approval_choices().last().unwrap().permission,
            "auto"
        );
        choices.clear_approval("bot-a").unwrap();
        assert_eq!(choices.setup(&snapshot, "bot-a").unwrap(), Value::Null);
    }

    #[test]
    fn refresh_uses_target_identity_without_switching_and_rejects_a_different_selected_agent() {
        let mut snapshot = snapshot();
        snapshot.bots.push(BotSummary {
            id: "bot-b".into(),
            name: "B".into(),
            backend: "claude".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({"loginProfile":null}),
        });
        let request = Catalog::refresh_request(&snapshot, "bot-b").unwrap();
        assert_eq!(
            request,
            json!({"backend":"claude","loginProfile":null,"refresh":true})
        );
        assert_eq!(snapshot.selected_bot.as_deref(), Some("bot-a"));
        snapshot.bots[1].backend = "codex".into();
        snapshot.bots[1].config["loginProfile"] = json!("work");
        assert!(Catalog::refresh_request(&snapshot, "bot-b").is_err());
        assert_eq!(snapshot.selected_bot.as_deref(), Some("bot-a"));
    }

    #[test]
    fn foreign_or_missing_catalog_cannot_validate_a_saved_override() {
        let snapshot = snapshot();
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        choices
            .choose_model(&snapshot, "bot-a", Some("opus".into()))
            .unwrap();
        let mut foreign = snapshot.clone();
        foreign.page_data.insert(
            "agentModels".into(),
            json!({"_backend":"codex","_loginProfile":"work","models":[{"id":"opus","name":"Opus"}]}).to_string(),
        );
        assert!(choices.setup(&foreign, "bot-a").is_err());
        let mut missing = snapshot;
        missing.page_data.remove("agentModels");
        assert!(choices.setup(&missing, "bot-a").is_err());
    }

    #[test]
    fn model_override_requires_the_host_capability_and_catalog_refresh_refuses_an_incompatible_target()
     {
        let mut snapshot = snapshot();
        snapshot.page_data.insert(
            "hello".into(),
            json!({"startThread":true,"projects":true}).to_string(),
        );
        assert!(Catalog::for_bot(&snapshot, "bot-a").is_err());
        assert!(Catalog::refresh_request(&snapshot, "bot-a").is_err());
        let mut choices = Choices::default();
        choices.select_bot(Some("bot-a".into()));
        assert!(
            choices
                .choose_model(&snapshot, "bot-a", Some("opus".into()))
                .is_err()
        );
    }
}
