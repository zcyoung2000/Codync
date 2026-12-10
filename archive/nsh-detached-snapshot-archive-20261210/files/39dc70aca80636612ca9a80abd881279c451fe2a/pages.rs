use crate::{
    CloudComputerRow, account_phase_label, action_button, cloud_computer_card, cloud_status_row,
    confirm_cloud_toggle, confirm_host_bind, disabled_action_button, disabled_control,
    guarded_action_button, paired_device_card, status_text, submit_remote,
};
use codync_nshm::remote::{
    lifecycle::HostBind,
    runtime::{AccountPhase, RemoteOperation, RemoteSnapshot},
};
use codync_nshm::{BotSummary, Runtime};
use nsh_base::theme;
use nsh_core::prelude::*;
use serde_json::{Value, json};

#[derive(Clone, PartialEq)]
pub(crate) struct SshProfile {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) host: String,
    pub(crate) user: String,
    pub(crate) port: u16,
    pub(crate) remote_port: u16,
}

#[derive(Clone, PartialEq)]
pub(crate) struct SshTunnelState {
    pub(crate) profile_id: String,
    pub(crate) local_port: u16,
    pub(crate) status: String,
    pub(crate) pid: Option<u32>,
}

static SSH_TUNNELS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::BTreeMap<String, std::process::Child>>,
> = std::sync::OnceLock::new();

fn ssh_tunnel_map()
-> &'static std::sync::Mutex<std::collections::BTreeMap<String, std::process::Child>> {
    SSH_TUNNELS.get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
}

pub(crate) fn allocate_local_port() -> Option<u16> {
    std::net::TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|addr| addr.port())
}

pub(crate) fn start_ssh_tunnel(profile: &SshProfile) -> Result<SshTunnelState, String> {
    if profile.host.trim().is_empty() {
        return Err("SSH 主机名不能为空".to_owned());
    }
    let local_port = allocate_local_port().ok_or_else(|| "无法分配本地转发端口".to_owned())?;
    let target = if profile.user.trim().is_empty() {
        profile.host.trim().to_owned()
    } else {
        format!("{}@{}", profile.user.trim(), profile.host.trim())
    };
    let forward = format!("127.0.0.1:{local_port}:127.0.0.1:{}", profile.remote_port);
    let mut cmd = std::process::Command::new("ssh");
    cmd.args([
        "-N",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=8",
        "-p",
        &profile.port.to_string(),
        "-L",
        &forward,
        &target,
    ]);
    let child = cmd
        .spawn()
        .map_err(|err| format!("启动 ssh 进程失败：{err}"))?;
    let pid = child.id();
    if let Ok(mut map) = ssh_tunnel_map().lock() {
        if let Some(mut old) = map.remove(&profile.id) {
            let _ = old.kill();
            let _ = old.wait();
        }
        map.insert(profile.id.clone(), child);
    }
    Ok(SshTunnelState {
        profile_id: profile.id.clone(),
        local_port,
        status: format!(
            "隧道运行中（127.0.0.1:{local_port} -> :{}）",
            profile.remote_port
        ),
        pid: Some(pid),
    })
}

pub(crate) fn stop_ssh_tunnel(profile_id: &str) {
    if let Ok(mut map) = ssh_tunnel_map().lock()
        && let Some(mut child) = map.remove(profile_id)
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

pub(crate) fn check_ssh_tunnel_health(local_port: u16) -> String {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], local_port));
    match std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(600)) {
        Ok(_) => format!("本机转发端口 127.0.0.1:{local_port} 可达"),
        Err(err) => format!("端口 127.0.0.1:{local_port} 未就绪：{err}"),
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct SshConfigHost {
    pub(crate) alias: String,
    pub(crate) hostname: Option<String>,
    pub(crate) user: Option<String>,
}

fn codync_home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("CODYNC_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".codync")))
}

fn ssh_profiles_path() -> Option<std::path::PathBuf> {
    Some(codync_home_dir()?.join("nsh-ssh-profiles.json"))
}

pub(crate) fn load_ssh_profiles() -> Vec<SshProfile> {
    let Some(path) = ssh_profiles_path() else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|v| {
            Some(SshProfile {
                id: v["id"].as_str()?.to_owned(),
                name: v["name"].as_str().unwrap_or("SSH 电脑").to_owned(),
                host: v["host"].as_str()?.to_owned(),
                user: v["user"].as_str().unwrap_or("").to_owned(),
                port: v["port"].as_u64().unwrap_or(22) as u16,
                remote_port: v["remotePort"].as_u64().unwrap_or(19222) as u16,
            })
        })
        .collect()
}

pub(crate) fn save_ssh_profiles(profiles: &[SshProfile]) {
    let Some(path) = ssh_profiles_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let arr = Value::Array(
        profiles
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "host": p.host,
                    "user": p.user,
                    "port": p.port,
                    "remotePort": p.remote_port,
                })
            })
            .collect(),
    );
    if let Ok(text) = serde_json::to_string_pretty(&arr) {
        let _ = std::fs::write(path, text);
    }
}

pub(crate) fn parse_ssh_config_hosts() -> Vec<SshConfigHost> {
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
        return Vec::new();
    };
    let config_path = home.join(".ssh").join("config");
    let Ok(raw) = std::fs::read_to_string(config_path) else {
        return Vec::new();
    };
    let mut hosts: Vec<SshConfigHost> = Vec::new();
    let mut current_start = 0usize;
    let mut current_end = 0usize;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let key = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let rest = parts.next().unwrap_or("").trim();
        match key.as_str() {
            "host" => {
                current_start = hosts.len();
                for alias in rest.split_whitespace() {
                    if !alias.contains('*')
                        && !alias.contains('?')
                        && !alias.starts_with('!')
                        && !alias.starts_with('-')
                    {
                        hosts.push(SshConfigHost {
                            alias: alias.to_owned(),
                            hostname: None,
                            user: None,
                        });
                    }
                }
                current_end = hosts.len();
            }
            "match" => {
                current_start = hosts.len();
                current_end = hosts.len();
            }
            "hostname" => {
                if let Some(val) = rest.split_whitespace().next() {
                    for h in &mut hosts[current_start..current_end] {
                        if h.hostname.is_none() {
                            h.hostname = Some(val.to_owned());
                        }
                    }
                }
            }
            "user" => {
                if let Some(val) = rest.split_whitespace().next() {
                    for h in &mut hosts[current_start..current_end] {
                        if h.user.is_none() {
                            h.user = Some(val.to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let mut seen = std::collections::HashSet::new();
    hosts
        .into_iter()
        .filter(|h| h.user.as_deref() != Some("git") && seen.insert(h.alias.clone()))
        .collect()
}

#[derive(Clone, PartialEq)]
pub(crate) struct LocalPrefs {
    pub(crate) text_size: u32,
    pub(crate) appearance: String,
    pub(crate) language: String,
    pub(crate) usage_icon_style: String,
    pub(crate) bots_by_computer: bool,
    pub(crate) notify_replies: bool,
    pub(crate) collapsed_roster_sections: std::collections::BTreeSet<String>,
    pub(crate) bot_roster: crate::bot_roster::Preferences,
    pub(crate) uncertain_routine_webhook_rotations:
        std::collections::BTreeSet<(String, String)>,
    pub(crate) uncertain_routine_creates: std::collections::BTreeSet<String>,
    pub(crate) uncertain_routine_retries: std::collections::BTreeSet<(String, String)>,
}

impl Default for LocalPrefs {
    fn default() -> Self {
        Self {
            text_size: 13,
            appearance: "system".to_owned(),
            language: "zh-CN".to_owned(),
            usage_icon_style: "character".to_owned(),
            bots_by_computer: true,
            notify_replies: true,
            collapsed_roster_sections: Default::default(),
            bot_roster: Default::default(),
            uncertain_routine_webhook_rotations: Default::default(),
            uncertain_routine_creates: Default::default(),
            uncertain_routine_retries: Default::default(),
        }
    }
}

fn prefs_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("CODYNC_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".codync"))
        })?;
    Some(base.join("nsh-prefs.json"))
}

pub(crate) fn load_prefs() -> LocalPrefs {
    let Some(path) = prefs_path() else {
        return LocalPrefs::default();
    };
    load_prefs_from(&path)
}

pub(crate) fn load_prefs_from(path: &std::path::Path) -> LocalPrefs {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return LocalPrefs::default();
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return LocalPrefs::default();
    };
    let def = LocalPrefs::default();
    LocalPrefs {
        text_size: val["textSize"]
            .as_u64()
            .map(|v| v.clamp(11, 18) as u32)
            .unwrap_or(def.text_size),
        appearance: val["appearance"]
            .as_str()
            .unwrap_or(&def.appearance)
            .to_owned(),
        language: val["language"].as_str().unwrap_or(&def.language).to_owned(),
        usage_icon_style: val["usageIconStyle"]
            .as_str()
            .unwrap_or(&def.usage_icon_style)
            .to_owned(),
        bots_by_computer: val["botsByComputer"]
            .as_bool()
            .unwrap_or(def.bots_by_computer),
        notify_replies: val["notifyReplies"].as_bool().unwrap_or(def.notify_replies),
        collapsed_roster_sections: val["collapsedRosterSections"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect(),
        bot_roster: crate::bot_roster::Preferences::from_json(&val),
        uncertain_routine_webhook_rotations: val["uncertainRoutineWebhookRotations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| {
                Some((
                    value["botId"].as_str()?.to_owned(),
                    value["routineId"].as_str()?.to_owned(),
                ))
            })
            .filter(|(bot_id, routine_id)| !bot_id.is_empty() && !routine_id.is_empty())
            .collect(),
        uncertain_routine_creates: val["uncertainRoutineCreates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|bot_id| !bot_id.is_empty())
            .map(str::to_owned)
            .collect(),
        uncertain_routine_retries: val["uncertainRoutineRetries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| {
                Some((
                    value["botId"].as_str()?.to_owned(),
                    value["runId"].as_str()?.to_owned(),
                ))
            })
            .filter(|(bot_id, run_id)| !bot_id.is_empty() && !run_id.is_empty())
            .collect(),
    }
}

pub(crate) fn save_prefs(prefs: &LocalPrefs) {
    let _ = try_save_prefs(prefs);
}

pub(crate) fn try_save_prefs(prefs: &LocalPrefs) -> Result<(), String> {
    let path = prefs_path().ok_or("缺少本机偏好保存目录；列表显示未改变。")?;
    save_prefs_to(prefs, &path)
}

pub(crate) fn save_prefs_to(prefs: &LocalPrefs, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("无法保存本机显示偏好：{error}"))?;
    }
    let mut body = json!({
        "textSize": prefs.text_size,
        "appearance": prefs.appearance,
        "language": prefs.language,
        "usageIconStyle": prefs.usage_icon_style,
        "botsByComputer": prefs.bots_by_computer,
        "notifyReplies": prefs.notify_replies,
        "collapsedRosterSections": prefs.collapsed_roster_sections,
    });
    prefs.bot_roster.write_json(&mut body);
    body["uncertainRoutineWebhookRotations"] = Value::Array(
        prefs
            .uncertain_routine_webhook_rotations
            .iter()
            .map(|(bot_id, routine_id)| json!({"botId": bot_id, "routineId": routine_id}))
            .collect(),
    );
    body["uncertainRoutineCreates"] = Value::Array(
        prefs
            .uncertain_routine_creates
            .iter()
            .map(|bot_id| json!(bot_id))
            .collect(),
    );
    body["uncertainRoutineRetries"] = Value::Array(
        prefs
            .uncertain_routine_retries
            .iter()
            .map(|(bot_id, run_id)| json!({"botId": bot_id, "runId": run_id}))
            .collect(),
    );
    let text = serde_json::to_string_pretty(&body).map_err(|error| error.to_string())?;
    static NEXT_PREFS_WRITE: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(1);
    let file_name = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("prefs.json");
    let temporary_path = path.with_file_name(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        NEXT_PREFS_WRITE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let write_result = (|| {
        use std::io::Write;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut temporary = options.open(&temporary_path)?;
        temporary.write_all(text.as_bytes())?;
        temporary.sync_all()?;
        std::fs::rename(&temporary_path, path)
    })();
    if write_result.is_err() {
        let _ = std::fs::remove_file(&temporary_path);
    }
    write_result
        .map_err(|error| format!("无法保存本机显示偏好；列表显示未改变：{error}"))
}

pub(crate) struct SettingsPageProps {
    pub(crate) settings_tab: Signal<String>,
    pub(crate) prefs_state: Signal<LocalPrefs>,
    pub(crate) host_online: bool,
    pub(crate) page_data: std::collections::BTreeMap<String, String>,
    pub(crate) remote: RemoteSnapshot,
    pub(crate) runtime: Runtime,
    pub(crate) on_open_account: Box<dyn Fn() + 'static>,
}

pub(crate) fn settings_page(props: SettingsPageProps) -> impl IntoElement {
    let SettingsPageProps {
        settings_tab,
        prefs_state,
        host_online,
        page_data,
        remote,
        runtime,
        on_open_account,
    } = props;
    let active = settings_tab.get();
    let sidebar_item = |id: &'static str, title: &'static str, page_key: Option<&'static str>| {
        let is_selected = active == id;
        let rt = runtime.clone();
        view()
            .flex_row()
            .items_center()
            .px_3()
            .py_2()
            .rounded(px(8.0))
            .bg(if is_selected {
                rgb(0xe9e8e5)
            } else {
                rgb(0xf8f8f6)
            })
            .on_press(move || {
                settings_tab.set(id.to_owned());
                if let Some(key) = page_key {
                    rt.load_page(key, json!({}));
                }
            })
            .label(format!("设置:{title}"))
            .child(text(title).text_sm().font_weight(if is_selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            }))
    };

    let heading = match active.as_str() {
        "access" => "Computer access",
        "voice" => "Voice chat",
        "updates" => "Updates",
        _ => "General",
    };

    let body = match active.as_str() {
        "access" => {
            let raw = page_data
                .get("access")
                .map(String::as_str)
                .unwrap_or_default()
                .to_owned();
            let rt = runtime.clone();
            view()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text("控制本机或远程 Bot 访问桌面、文件与工具的权限规则。")
                                .text_sm()
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(guarded_action_button(
                            "刷新权限状态",
                            "刷新 Computer access 状态",
                            host_online,
                            "Host 未连接；连接后可读取权限规则。",
                            move || rt.load_page("access", json!({})),
                        )),
                )
                .child(
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_2()
                        .child(text("本机访问规则").font_weight(FontWeight::SEMIBOLD))
                        .child(
                            text(if !host_online {
                                "本机 Host 未连接；连接后可读取 accessRequests 与权限策略。"
                                    .to_owned()
                            } else if raw.trim().is_empty() {
                                "点击「刷新权限状态」从官方 Host 读取最新访问规则与待审批请求。"
                                    .to_owned()
                            } else {
                                format!("Host 返回：{raw}")
                            })
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(disabled_action_button(
                    "新增访问规则（尚未迁移）",
                    "新增访问规则暂不可用",
                    "官方 RuleSheet / AccessRuleSheet 弹窗编辑流程尚未迁移到 NSH。",
                ))
                .into_element()
        }
        "voice" => {
            let raw = page_data
                .get("voice")
                .map(String::as_str)
                .unwrap_or_default()
                .to_owned();
            let rt = runtime.clone();
            view()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text("语音通话、听写快捷键与音频引擎配置。")
                                .text_sm()
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(guarded_action_button(
                            "刷新语音状态",
                            "刷新 Voice chat 状态",
                            host_online,
                            "Host 未连接；连接后可读取语音配置。",
                            move || rt.load_page("voice", json!({})),
                        )),
                )
                .child(
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_2()
                        .child(text("语音引擎与密钥").font_weight(FontWeight::SEMIBOLD))
                        .child(
                            text(if !host_online {
                                "语音密钥由本机 Host 保存，当前 Host 未运行。".to_owned()
                            } else if raw.trim().is_empty() {
                                "点击「刷新语音状态」读取当前 Host 的语音引擎配置。".to_owned()
                            } else {
                                format!("Host 返回：{raw}")
                            })
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                        ),
                )
                .child(disabled_action_button(
                    "语音快捷键与音频测试（尚未迁移）",
                    "原生语音与音频测试暂不可用",
                    "macOS 原生语音引擎与音频设备切换尚未迁移到 NSH。",
                ))
                .into_element()
        }
        "updates" => {
            let raw = page_data
                .get("updates")
                .map(String::as_str)
                .unwrap_or_default()
                .to_owned();
            let rt = runtime.clone();
            view()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text("检查 Codync Host 与 NSH 客户端版本状态。")
                                .text_sm()
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(guarded_action_button(
                            "检查 Host 更新",
                            "检查 Host 更新状态",
                            host_online,
                            "Host 未连接；连接后可查询更新状态。",
                            move || rt.load_page("updates", json!({})),
                        )),
                )
                .child(
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_2()
                        .child(cloud_status_row(
                            "NSH 客户端版本",
                            format!("{}（开发预览）", env!("CARGO_PKG_VERSION")),
                        ))
                        .child(cloud_status_row(
                            "Host 更新状态",
                            if !host_online {
                                "Host 未连接".to_owned()
                            } else if raw.trim().is_empty() {
                                "尚未查询".to_owned()
                            } else {
                                raw
                            },
                        )),
                )
                .into_element()
        }
        _ => {
            let phase = account_phase_label(remote.account_phase);
            let email = remote
                .user
                .as_ref()
                .and_then(|user| user.email_addresses.first())
                .map(|addr| addr.email_address.clone())
                .unwrap_or_else(|| "未登录".to_owned());
            view()
                .gap_3()
                .child(
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_2()
                        .child(text("账户").font_weight(FontWeight::SEMIBOLD))
                        .child(cloud_status_row("登录状态", phase.to_owned()))
                        .child(cloud_status_row("当前账户", email))
                        .child(action_button(
                            "打开账户详情",
                            "前往账户页面",
                            move || {
                                on_open_account();
                            },
                        )),
                )
                .child({
                    let current = prefs_state.get();
                    let next_theme = match current.appearance.as_str() {
                        "system" => "light",
                        "light" => "dark",
                        _ => "system",
                    };
                    let theme_label = match current.appearance.as_str() {
                        "light" => "浅色（Light）",
                        "dark" => "深色（Dark）",
                        _ => "跟随系统（System）",
                    };
                    let next_lang = if current.language == "zh-CN" {
                        "en"
                    } else {
                        "zh-CN"
                    };
                    let lang_label = if current.language == "zh-CN" {
                        "简体中文"
                    } else {
                        "English"
                    };
                    let next_usage_style = if current.usage_icon_style == "character" {
                        "original"
                    } else {
                        "character"
                    };
                    let current_size = current.text_size;
                    let next_notify = !current.notify_replies;
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_3()
                        .child(text("外观与偏好（本地持久化）").font_weight(FontWeight::SEMIBOLD))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(cloud_status_row("外观主题", theme_label.into()))
                                .child(action_button(
                                    "切换主题",
                                    "切换外观主题",
                                    move || {
                                        let mut next = prefs_state.get_untracked();
                                        next.appearance = next_theme.to_owned();
                                        save_prefs(&next);
                                        prefs_state.set(next);
                                    },
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(cloud_status_row("应用语言", lang_label.into()))
                                .child(action_button(
                                    "切换语言",
                                    "切换应用语言",
                                    move || {
                                        let mut next = prefs_state.get_untracked();
                                        next.language = next_lang.to_owned();
                                        save_prefs(&next);
                                        prefs_state.set(next);
                                    },
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(cloud_status_row("对话字号", format!("{current_size} px")))
                                .child(
                                    view()
                                        .flex_row()
                                        .gap_1()
                                        .child(action_button(
                                            "A-",
                                            "减小对话字号",
                                            move || {
                                                let mut next = prefs_state.get_untracked();
                                                next.text_size =
                                                    next.text_size.saturating_sub(1).max(11);
                                                save_prefs(&next);
                                                prefs_state.set(next);
                                            },
                                        ))
                                        .child(action_button(
                                            "A+",
                                            "增大对话字号",
                                            move || {
                                                let mut next = prefs_state.get_untracked();
                                                next.text_size = (next.text_size + 1).min(18);
                                                save_prefs(&next);
                                                prefs_state.set(next);
                                            },
                                        )),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(cloud_status_row(
                                    "Usage 图标样式",
                                    current.usage_icon_style.clone(),
                                ))
                                .child(action_button(
                                    "切换图标样式",
                                    "切换 Usage 图标样式",
                                    move || {
                                        let mut next = prefs_state.get_untracked();
                                        next.usage_icon_style = next_usage_style.to_owned();
                                        save_prefs(&next);
                                        prefs_state.set(next);
                                    },
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(cloud_status_row(
                                    "按电脑分组 Bots",
                                    "未接通多电脑 Bot 列表".into(),
                                ))
                                .child(disabled_action_button(
                                    "尚不可用",
                                    "多电脑 Bot 分组尚未接通",
                                    "当前侧栏只有本机 Host 来源；不会伪造电脑分组。",
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(cloud_status_row(
                                    "回复通知",
                                    status_text(Some(current.notify_replies)),
                                ))
                                .child(action_button(
                                    if current.notify_replies {
                                        "关闭通知"
                                    } else {
                                        "开启通知"
                                    },
                                    "切换回复通知偏好",
                                    move || {
                                        let mut next = prefs_state.get_untracked();
                                        next.notify_replies = next_notify;
                                        save_prefs(&next);
                                        prefs_state.set(next);
                                    },
                                )),
                        )
                })
                .into_element()
        }
    };

    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_row()
        .child(
            view()
                .w(px(216.0))
                .flex_shrink_0()
                .flex_col()
                .gap_1()
                .p_4()
                .border_r_1()
                .border_color(rgb(0xe9e7e2))
                .bg(rgb(0xf8f8f6))
                .child(
                    text("Personal")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().muted_foreground)
                        .px_3()
                        .py_1(),
                )
                .child(sidebar_item("general", "General", None))
                .child(sidebar_item("voice", "Voice chat", Some("voice")))
                .child(
                    text("This Mac")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().muted_foreground)
                        .px_3()
                        .pt_3()
                        .pb_1(),
                )
                .child(sidebar_item("access", "Computer access", Some("access")))
                .child(sidebar_item("updates", "Updates", Some("updates"))),
        )
        .child(
            scroll().flex_1().p_6().child(
                view()
                    .max_w(px(820.0))
                    .gap_4()
                    .child(
                        text(heading)
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(body),
            ),
        )
}

pub(crate) struct ComputersPageProps {
    pub(crate) state: RemoteSnapshot,
    pub(crate) host_online: bool,
    pub(crate) host_owned: bool,
    pub(crate) host_bind: Option<HostBind>,
    pub(crate) local_runtime: Runtime,
    pub(crate) notice: Signal<String>,
    pub(crate) ssh_profiles: Signal<Vec<SshProfile>>,
    pub(crate) ssh_tunnels: Signal<std::collections::BTreeMap<String, SshTunnelState>>,
    pub(crate) ssh_name: Signal<String>,
    pub(crate) ssh_host: Signal<String>,
    pub(crate) ssh_user: Signal<String>,
    pub(crate) ssh_port: Signal<String>,
    pub(crate) ssh_config_hosts: Signal<Vec<SshConfigHost>>,
    pub(crate) on_open_pairing: Box<dyn Fn() + 'static>,
}

pub(crate) fn computers_page(props: ComputersPageProps) -> impl IntoElement {
    let ComputersPageProps {
        state,
        host_online,
        host_owned,
        host_bind,
        local_runtime,
        notice,
        ssh_profiles,
        ssh_tunnels,
        ssh_name,
        ssh_host,
        ssh_user,
        ssh_port,
        ssh_config_hosts,
        on_open_pairing,
    } = props;
    let remote = local_runtime.remote().clone();
    let cloud = state.cloud.clone();
    let direct_access = match host_bind {
        Some(HostBind::Loopback) if host_owned => {
            let runtime = local_runtime.clone();
            action_button(
                "启用手机直连",
                "确认后将 Host 绑定到所有 IPv4 网络接口",
                move || {
                    confirm_host_bind(runtime.clone(), notice, HostBind::PhoneAllInterfaces);
                },
            )
            .into_element()
        }
        Some(HostBind::PhoneAllInterfaces) if host_owned => {
            let runtime = local_runtime.clone();
            action_button(
                "关闭手机直连",
                "将 Host 恢复为仅本机访问",
                move || {
                    confirm_host_bind(runtime.clone(), notice, HostBind::Loopback);
                },
            )
            .into_element()
        }
        Some(HostBind::Loopback) => disabled_control("Host 仅监听本机").into_element(),
        Some(HostBind::PhoneAllInterfaces) => {
            disabled_control("Host 允许网络接口直连").into_element()
        }
        None => disabled_control("Host 由外部进程管理，NSH 不会重启或修改它").into_element(),
    };
    let cloud_toggle = if host_online {
        if let Some(status) = cloud.as_ref() {
            let enabled = status.enabled;
            let rt = remote.clone();
            action_button(
                if enabled {
                    "关闭 Cloud Relay"
                } else {
                    "启用 Cloud Relay"
                },
                "更改本机 Host 的 Cloud Relay 启用状态",
                move || confirm_cloud_toggle(rt.clone(), notice, !enabled),
            )
            .into_element()
        } else {
            disabled_control("Cloud 状态尚未读取").into_element()
        }
    } else {
        disabled_control("Host 未连接").into_element()
    };

    let devices = state.devices.clone();
    let device_runtime = remote.clone();
    let device_rows = each(
        move || devices.clone(),
        |device: &Value| device["key"].as_str().unwrap_or_default().to_owned(),
        move |device, _index| {
            paired_device_card(device.get_untracked(), device_runtime.clone(), notice)
        },
    );

    let computer_rows = state
        .computers
        .as_ref()
        .and_then(|value| value["computers"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| {
            Some(CloudComputerRow {
                id: value["computerId"].as_str()?.to_owned(),
                name: value["name"]
                    .as_str()
                    .unwrap_or("Codync computer")
                    .to_owned(),
                platform: value["platform"].as_str().unwrap_or("unknown").to_owned(),
                sign_key: value["signKey"].as_str()?.to_owned(),
                online: value["online"].as_bool().unwrap_or(false),
            })
        })
        .collect::<Vec<_>>();
    let connected_id = state.connected_computer.clone();
    let row_runtime = remote.clone();
    let other_rows = each(
        move || computer_rows.clone(),
        |computer: &CloudComputerRow| computer.id.clone(),
        move |computer, _index| {
            let row = computer.get_untracked();
            let is_connected = connected_id.as_deref() == Some(row.id.as_str());
            cloud_computer_card(row, row_runtime.clone(), notice, is_connected)
        },
    );

    let notice_text = notice.get();
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(900.0))
            .gap_5()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Computers & devices")
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(action_button(
                        "刷新电脑与设备",
                        "刷新本机与账户电脑",
                        {
                            let rt = remote.clone();
                            move || {
                                submit_remote(rt.clone(), notice, RemoteOperation::RefreshLocal);
                                submit_remote(
                                    rt.clone(),
                                    notice,
                                    RemoteOperation::RefreshComputers,
                                );
                            }
                        },
                    )),
            )
            .child(
                view()
                    .p_5()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .gap_3()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(text("This Mac（本机 Host）").font_weight(FontWeight::SEMIBOLD))
                            .child(
                                text(if host_online {
                                    "在线"
                                } else {
                                    "Host 未连接"
                                })
                                .text_xs()
                                .text_color(if host_online {
                                    rgb(0x34764b)
                                } else {
                                    rgb(0x8a5c32)
                                }),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .child(direct_access)
                            .child(action_button(
                                "管理手机配对与二维码",
                                "打开手机配对页面",
                                on_open_pairing,
                            )),
                    )
                    .child(
                        text("已授权设备")
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(if state.devices.is_empty() {
                        text("当前没有已授权设备，或尚未从本机 Host 读取。")
                            .text_sm()
                            .text_color(move || theme().muted_foreground)
                            .into_element()
                    } else {
                        view().gap_2().child(device_rows).into_element()
                    }),
            )
            .child({
                let saved_profiles = ssh_profiles.get();
                let discovered_hosts = ssh_config_hosts.get();
                view()
                    .p_5()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .gap_3()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(text("Over SSH").font_weight(FontWeight::SEMIBOLD))
                            .child(action_button(
                                "扫描 ~/.ssh/config",
                                "读取本地 ~/.ssh/config 主机",
                                move || {
                                    ssh_config_hosts.set(parse_ssh_config_hosts());
                                },
                            )),
                    )
                    .child(
                        view()
                            .gap_2()
                            .child(
                                nsh_base::input()
                                    .value(ssh_name)
                                    .on_change(move |v: &str| ssh_name.set(v.to_owned()))
                                    .placeholder("显示名称（如 GPU Server）")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.0))
                                    .border_1()
                                    .border_color(rgb(0xe1dfda)),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .gap_2()
                                    .child(
                                        nsh_base::input()
                                            .value(ssh_host)
                                            .on_change(move |v: &str| ssh_host.set(v.to_owned()))
                                            .placeholder("Host / IP / Alias")
                                            .px_3()
                                            .py_2()
                                            .rounded(px(9.0))
                                            .border_1()
                                            .border_color(rgb(0xe1dfda)),
                                    )
                                    .child(
                                        nsh_base::input()
                                            .value(ssh_user)
                                            .on_change(move |v: &str| ssh_user.set(v.to_owned()))
                                            .placeholder("用户名（可选）")
                                            .px_3()
                                            .py_2()
                                            .rounded(px(9.0))
                                            .border_1()
                                            .border_color(rgb(0xe1dfda)),
                                    )
                                    .child(
                                        nsh_base::input()
                                            .value(ssh_port)
                                            .on_change(move |v: &str| ssh_port.set(v.to_owned()))
                                            .placeholder("端口 22")
                                            .px_3()
                                            .py_2()
                                            .rounded(px(9.0))
                                            .border_1()
                                            .border_color(rgb(0xe1dfda)),
                                    ),
                            )
                            .child(action_button(
                                "保存 SSH 配置",
                                "保存 SSH Profile 到本地",
                                move || {
                                    let host = ssh_host.get_untracked().trim().to_owned();
                                    if host.is_empty() {
                                        return;
                                    }
                                    let name_raw = ssh_name.get_untracked().trim().to_owned();
                                    let name = if name_raw.is_empty() {
                                        host.clone()
                                    } else {
                                        name_raw
                                    };
                                    let user = ssh_user.get_untracked().trim().to_owned();
                                    let port = ssh_port
                                        .get_untracked()
                                        .trim()
                                        .parse::<u16>()
                                        .unwrap_or(22);
                                    let mut list = ssh_profiles.get_untracked();
                                    let id = format!("ssh-{}", list.len() + 1);
                                    list.push(SshProfile {
                                        id,
                                        name,
                                        host,
                                        user,
                                        port,
                                        remote_port: 19222,
                                    });
                                    save_ssh_profiles(&list);
                                    ssh_profiles.set(list);
                                    ssh_name.set(String::new());
                                    ssh_host.set(String::new());
                                    ssh_user.set(String::new());
                                    ssh_port.set("22".to_owned());
                                },
                            )),
                    )
                    .child(if discovered_hosts.is_empty() {
                        view().into_element()
                    } else {
                        view()
                            .gap_1()
                            .child(
                                text(format!("从 ~/.ssh/config 发现（{}）", discovered_hosts.len()))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .children(discovered_hosts.into_iter().take(8).map(|item| {
                                let alias = item.alias.clone();
                                let host_fill = item.hostname.clone().unwrap_or_else(|| alias.clone());
                                let user_fill = item.user.clone().unwrap_or_default();
                                let label_txt = if user_fill.is_empty() {
                                    format!("{alias} ({host_fill})")
                                } else {
                                    format!("{alias} ({user_fill}@{host_fill})")
                                };
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .p_2()
                                    .rounded(px(8.0))
                                    .bg(rgb(0xf5f4f1))
                                    .child(text(label_txt).text_xs())
                                    .child(action_button("填入", "填入此 SSH 主机", move || {
                                        ssh_name.set(alias.clone());
                                        ssh_host.set(host_fill.clone());
                                        ssh_user.set(user_fill.clone());
                                    }))
                            }))
                            .into_element()
                    })
                    .child(if saved_profiles.is_empty() {
                        text("尚未保存任何 SSH 电脑配置。")
                            .text_xs()
                            .text_color(move || theme().muted_foreground)
                            .into_element()
                    } else {
                        let tunnels_map = ssh_tunnels.get();
                        view()
                            .gap_2()
                            .children(saved_profiles.into_iter().map(|p| {
                                let pid = p.id.clone();
                                let pid_connect = p.id.clone();
                                let pid_stop = p.id.clone();
                                let pid_health = p.id.clone();
                                let p_connect = p.clone();
                                let tunnel = tunnels_map.get(&p.id).cloned();
                                let title = if p.user.is_empty() {
                                    format!("{} · {}:{}", p.name, p.host, p.port)
                                } else {
                                    format!("{} · {}@{}:{}", p.name, p.user, p.host, p.port)
                                };
                                let tunnel_status = tunnel
                                    .as_ref()
                                    .map(|t| t.status.clone())
                                    .unwrap_or_else(|| "未连接".to_owned());
                                let is_running =
                                    tunnel.as_ref().is_some_and(|t| t.pid.is_some());
                                let port_for_health = tunnel.as_ref().map(|t| t.local_port);
                                view()
                                    .p_3()
                                    .rounded(px(9.0))
                                    .bg(rgb(0xf5f4f1))
                                    .gap_2()
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                view()
                                                    .gap_1()
                                                    .child(
                                                        text(title)
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM),
                                                    )
                                                    .child(
                                                        text(tunnel_status)
                                                            .text_xs()
                                                            .text_color(move || {
                                                                theme().muted_foreground
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .gap_1()
                                                    .child(if is_running {
                                                        action_button(
                                                            "断开隧道",
                                                            "停止 SSH 端口转发",
                                                            move || {
                                                                stop_ssh_tunnel(&pid_stop);
                                                                let mut map =
                                                                    ssh_tunnels.get_untracked();
                                                                map.remove(&pid_stop);
                                                                ssh_tunnels.set(map);
                                                            },
                                                        )
                                                        .into_element()
                                                    } else {
                                                        action_button(
                                                            "建立隧道",
                                                            "启动 ssh -N -L 端口转发",
                                                            move || {
                                                                let mut map =
                                                                    ssh_tunnels.get_untracked();
                                                                match start_ssh_tunnel(&p_connect) {
                                                                    Ok(st) => {
                                                                        map.insert(
                                                                            pid_connect.clone(),
                                                                            st,
                                                                        );
                                                                    }
                                                                    Err(err) => {
                                                                        map.insert(
                                                                            pid_connect.clone(),
                                                                            SshTunnelState {
                                                                                profile_id:
                                                                                    pid_connect
                                                                                        .clone(),
                                                                                local_port: 0,
                                                                                status: err,
                                                                                pid: None,
                                                                            },
                                                                        );
                                                                    }
                                                                }
                                                                ssh_tunnels.set(map);
                                                            },
                                                        )
                                                        .into_element()
                                                    })
                                                    .child(if let Some(lp) = port_for_health {
                                                        action_button(
                                                            "健康检查",
                                                            "检查本地转发端口连通性",
                                                            move || {
                                                                let msg =
                                                                    check_ssh_tunnel_health(lp);
                                                                let mut map =
                                                                    ssh_tunnels.get_untracked();
                                                                if let Some(entry) =
                                                                    map.get_mut(&pid_health)
                                                                {
                                                                    entry.status = msg;
                                                                }
                                                                ssh_tunnels.set(map);
                                                            },
                                                        )
                                                        .into_element()
                                                    } else {
                                                        view().into_element()
                                                    })
                                                    .child(action_button(
                                                        "删除",
                                                        "删除 SSH 配置",
                                                        move || {
                                                            stop_ssh_tunnel(&pid);
                                                            let mut list =
                                                                ssh_profiles.get_untracked();
                                                            list.retain(|item| item.id != pid);
                                                            save_ssh_profiles(&list);
                                                            ssh_profiles.set(list);
                                                        },
                                                    )),
                                            ),
                                    )
                            }))
                            .into_element()
                    })
                    .child(
                        text("支持 ~/.ssh/config 扫描、Profile 持久化、ssh -N -L 本地端口转发及转发端口健康检查。")
                            .text_xs()
                            .text_color(move || theme().muted_foreground),
                    )
            })
            .child(
                view()
                    .p_5()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .gap_2()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(text("Codync Cloud").font_weight(FontWeight::SEMIBOLD))
                            .child(cloud_toggle),
                    )
                    .child(cloud_status_row(
                        "Cloud Relay",
                        status_text(cloud.as_ref().map(|item| item.enabled)),
                    ))
                    .child(cloud_status_row(
                        "Host 连接 Cloud",
                        status_text(cloud.as_ref().map(|item| item.connected)),
                    )),
            )
            .child(
                view()
                    .p_5()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .gap_2()
                    .child(
                        text("Other computers in your account").font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(if state.account_phase != AccountPhase::SignedIn {
                        text("登录后可查看同一 Codync 账户下的其他电脑。")
                            .text_sm()
                            .text_color(move || theme().muted_foreground)
                            .into_element()
                    } else if state
                        .computers
                        .as_ref()
                        .and_then(|value| value["computers"].as_array())
                        .is_none_or(|items| items.is_empty())
                    {
                        text("当前账户下暂无其他电脑。")
                            .text_sm()
                            .text_color(move || theme().muted_foreground)
                            .into_element()
                    } else {
                        view().gap_2().child(other_rows).into_element()
                    }),
            )
            .child(if notice_text.is_empty() {
                view().into_element()
            } else {
                text(notice_text)
                    .text_sm()
                    .text_color(rgb(0x8a5c32))
                    .into_element()
            }),
    )
}

pub(crate) fn network_page(
    host_online: bool,
    raw_network: String,
    create_name: Signal<String>,
    join_invite: Signal<String>,
    runtime: Runtime,
) -> impl IntoElement {
    let parsed = serde_json::from_str::<Value>(&raw_network).ok();
    let networks = parsed
        .as_ref()
        .and_then(|value| value["networks"].as_array().cloned())
        .unwrap_or_default();
    let rt = runtime.clone();
    let rt_create = runtime.clone();
    let rt_join = runtime.clone();
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(900.0))
            .gap_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Network")
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(guarded_action_button(
                        "刷新网络",
                        "刷新 Network 状态",
                        host_online,
                        "Host 未连接；连接后可查询 codync-network。",
                        move || rt.load_page("network", json!({})),
                    )),
            )
            .child(
                text("Connect your computers so bots on one can message bots on another.")
                    .text_sm()
                    .text_color(move || theme().muted_foreground),
            )
            .child(
                view()
                    .p_4()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .gap_3()
                    .child(text("创建或加入网络").text_sm().font_weight(FontWeight::SEMIBOLD))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                nsh_base::input()
                                    .value(create_name)
                                    .on_change(move |value: &str| create_name.set(value.to_owned()))
                                    .placeholder("新网络名称（可选）")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.0))
                                    .border_1()
                                    .border_color(rgb(0xe1dfda)),
                            )
                            .child(guarded_action_button(
                                "创建网络",
                                "创建 codync-network",
                                host_online,
                                "Host 未连接；连接后可创建网络。",
                                move || {
                                    let name = create_name.get_untracked();
                                    let name_val = if name.trim().is_empty() {
                                        Value::Null
                                    } else {
                                        json!(name.trim())
                                    };
                                    rt_create.api_action(
                                        "networkCreate",
                                        json!({"network": name_val, "name": Value::Null}),
                                        "创建网络",
                                    );
                                    rt_create.load_page("network", json!({}));
                                },
                            )),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                nsh_base::input()
                                    .value(join_invite)
                                    .on_change(move |value: &str| join_invite.set(value.to_owned()))
                                    .placeholder("粘贴网络邀请码…")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.0))
                                    .border_1()
                                    .border_color(rgb(0xe1dfda)),
                            )
                            .child(guarded_action_button(
                                "加入网络",
                                "通过邀请码加入网络",
                                host_online,
                                "Host 未连接；连接后可加入网络。",
                                move || {
                                    let invite = join_invite.get_untracked();
                                    if invite.trim().is_empty() {
                                        return;
                                    }
                                    rt_join.api_action(
                                        "networkJoin",
                                        json!({"invite": invite.trim(), "network": Value::Null, "name": Value::Null}),
                                        "加入网络",
                                    );
                                    rt_join.load_page("network", json!({}));
                                },
                            )),
                    ),
            )
            .child(if !host_online {
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .child(
                        text("本机 Host 未连接；连接后可读取此电脑加入的网络与访问规则。")
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                    )
                    .into_element()
            } else if networks.is_empty() {
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .child(
                        text("当前未加入任何网络，或尚未点击「刷新网络」加载数据。")
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                    )
                    .into_element()
            } else {
                view()
                    .gap_3()
                    .children(networks.into_iter().map(|net| {
                        let name = net["name"].as_str().unwrap_or("未命名网络").to_owned();
                        let id = net["id"].as_str().unwrap_or_default().to_owned();
                        let members = net["computers"].as_array().map_or(0, Vec::len);
                        let rt_invite = runtime.clone();
                        let rt_leave = runtime.clone();
                        let id_invite = id.clone();
                        let id_leave = id.clone();
                        view()
                            .p_4()
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(rgb(0xe7e5df))
                            .bg(rgb(0xffffff))
                            .gap_2()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(text(name).font_weight(FontWeight::SEMIBOLD))
                                    .child(
                                        view()
                                            .flex_row()
                                            .gap_2()
                                            .child(action_button("生成邀请", "生成网络邀请码", move || {
                                                rt_invite.api_action(
                                                    "networkInvite",
                                                    json!({"network": id_invite}),
                                                    "生成网络邀请码",
                                                );
                                            }))
                                            .child(action_button("离开网络", "离开此网络", move || {
                                                rt_leave.api_action(
                                                    "networkLeave",
                                                    json!({"network": id_leave}),
                                                    "离开网络",
                                                );
                                                rt_leave.load_page("network", json!({}));
                                            })),
                                    ),
                            )
                            .child(
                                text(format!("ID: {id} · {members} 台成员电脑"))
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground),
                            )
                    }))
                    .into_element()
            }),
    )
}

pub(crate) struct DetailsPanelProps {
    pub(crate) bot: Option<BotSummary>,
    pub(crate) host_online: bool,
    pub(crate) tab: Signal<String>,
    pub(crate) library_view: Box<dyn Fn() -> AnyElement + 'static>,
    pub(crate) memory_state: Signal<crate::memory_model::State>,
    pub(crate) memory_dispatch: crate::memory_ui::Dispatch,
    pub(crate) memory_controls: crate::memory_settings::Controls,
    pub(crate) memory_raw: String,
    pub(crate) memory_file_raw: String,
    pub(crate) runtime: Runtime,
    pub(crate) on_close: Box<dyn Fn() + 'static>,
    pub(crate) on_open_bot_settings: Box<dyn Fn() + 'static>,
    pub(crate) on_open_thread: Box<dyn Fn(String, String) + 'static>,
    pub(crate) task_actions: Box<dyn Fn(String, String) -> AnyElement + 'static>,
}

pub(crate) fn details_panel(props: DetailsPanelProps) -> impl IntoElement {
    let DetailsPanelProps {
        bot,
        host_online,
        tab,
        library_view,
        memory_state,
        memory_dispatch,
        memory_controls,
        memory_raw,
        memory_file_raw,
        runtime,
        on_close,
        on_open_bot_settings,
        on_open_thread,
        task_actions,
    } = props;
    let active = tab.get();
    let tab_btn = |id: &'static str, title: &'static str, load_key: Option<&'static str>| {
        let is_selected = active == id;
        let rt = runtime.clone();
        view()
            .px_2()
            .py_1()
            .rounded(px(7.0))
            .bg(if is_selected {
                rgb(0xe9e8e5)
            } else {
                rgb(0xf8f8f6)
            })
            .on_press(move || {
                tab.set(id.to_owned());
                if let Some(key) = load_key {
                    rt.load_page(key, json!({}));
                }
            })
            .label(format!("详情标签:{title}"))
            .child(text(title).text_xs().font_weight(if is_selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            }))
    };

    let body = if let Some(bot) = bot {
        match active.as_str() {
            "computer" => view()
                .gap_2()
                .child(cloud_status_row(
                    "工作目录",
                    bot.config["cwd"].as_str().unwrap_or("未设置").to_owned(),
                ))
                .child(cloud_status_row(
                    "桌面操作权限",
                    status_text(bot.config["computer"].as_bool()),
                ))
                .child(cloud_status_row(
                    "权限策略",
                    bot.config["permission"]
                        .as_str()
                        .unwrap_or("ask")
                        .to_owned(),
                ))
                .into_element(),
            "library" => library_view(),
            "memory" => crate::memory_ui::panel(
                memory_state,
                memory_dispatch.clone(),
                memory_controls.clone(),
            )
            .into_element(),
            "memory-legacy" => {
                let bot_id = bot.id.clone();
                let shared_on = bot.config["sharedMemory"].as_bool().unwrap_or(false);
                let harness_opt = bot.config["harnessMemory"].as_bool();
                let rt_shared = runtime.clone();
                let rt_harness = runtime.clone();
                let rt_mem_refresh = runtime.clone();
                let bot_id_h = bot.id.clone();
                let mem_parsed = serde_json::from_str::<Value>(&memory_raw).ok();
                let bot_entries = mem_parsed
                    .as_ref()
                    .and_then(|v| v["bot"]["entries"].as_array().cloned())
                    .unwrap_or_default();
                let your_entries = mem_parsed
                    .as_ref()
                    .and_then(|v| v["yours"]["entries"].as_array().cloned())
                    .unwrap_or_default();
                let bot_files = mem_parsed
                    .as_ref()
                    .and_then(|v| v["files"]["bot"]["files"].as_array().cloned())
                    .unwrap_or_default();
                let shared_files = mem_parsed
                    .as_ref()
                    .and_then(|v| v["files"]["yours"]["files"].as_array().cloned())
                    .unwrap_or_default();
                let legacy_files = mem_parsed
                    .as_ref()
                    .and_then(|v| v["files"].as_array().cloned())
                    .unwrap_or_default();
                let file_detail_parsed = serde_json::from_str::<Value>(&memory_file_raw).ok();
                let file_detail_content = file_detail_parsed
                    .as_ref()
                    .and_then(|v| v["content"].as_str())
                    .map(str::to_owned);
                let file_detail_path = file_detail_parsed
                    .as_ref()
                    .and_then(|v| v["path"].as_str())
                    .unwrap_or("")
                    .to_owned();
                view()
                    .gap_3()
                    .child(guarded_action_button(
                        "刷新 Memory",
                        "从 Host 加载 Bot Memory",
                        host_online,
                        "Host 未连接；连接后可读取 Memory。",
                        move || rt_mem_refresh.load_page("memory", json!({})),
                    ))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(cloud_status_row("共享记忆", status_text(Some(shared_on))))
                            .child(guarded_action_button(
                                if shared_on { "关闭" } else { "开启" },
                                "切换共享记忆",
                                host_online,
                                "Host 未连接；连接后可修改记忆设置。",
                                move || {
                                    rt_shared.api_action(
                                        "updateBot",
                                        json!({"id": bot_id, "sharedMemory": !shared_on}),
                                        "更新共享记忆",
                                    );
                                },
                            )),
                    )
                    .child(if let Some(harness_on) = harness_opt {
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(cloud_status_row(
                                "Harness 记忆",
                                status_text(Some(harness_on)),
                            ))
                            .child(guarded_action_button(
                                if harness_on { "关闭" } else { "开启" },
                                "切换 Harness 记忆",
                                host_online,
                                "Host 未连接；连接后可修改记忆设置。",
                                move || {
                                    rt_harness.api_action(
                                        "updateBot",
                                        json!({"id": bot_id_h, "harnessMemory": !harness_on}),
                                        "更新 Harness 记忆",
                                    );
                                },
                            ))
                            .into_element()
                    } else {
                        cloud_status_row("Harness 记忆", "跟随系统共享".to_owned()).into_element()
                    })
                    .child(
                        view()
                            .gap_1()
                            .child(
                                text(format!("本 Bot 记忆条目（{}）", bot_entries.len()))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(if bot_entries.is_empty() {
                                text("暂无本 Bot 记忆条目或尚未点击「刷新 Memory」。")
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground)
                                    .into_element()
                            } else {
                                view()
                                    .gap_1()
                                    .children(bot_entries.into_iter().take(15).map(|entry| {
                                        let txt =
                                            entry["text"].as_str().unwrap_or_default().to_owned();
                                        view()
                                            .p_2()
                                            .rounded(px(8.0))
                                            .bg(rgb(0xf2f1ec))
                                            .child(text(txt).text_xs())
                                    }))
                                    .into_element()
                            }),
                    )
                    .child(if your_entries.is_empty() {
                        view().into_element()
                    } else {
                        view()
                            .gap_1()
                            .child(
                                text(format!("跨 Bot 共享记忆（{}）", your_entries.len()))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .children(your_entries.into_iter().take(10).map(|entry| {
                                let txt = entry["text"].as_str().unwrap_or_default().to_owned();
                                view()
                                    .p_2()
                                    .rounded(px(8.0))
                                    .bg(rgb(0xf2f1ec))
                                    .child(text(txt).text_xs())
                            }))
                            .into_element()
                    })
                    .child({
                        let mut file_cards = Vec::new();
                        for (file, shared) in bot_files
                            .into_iter()
                            .map(|f| (f, false))
                            .chain(shared_files.into_iter().map(|f| (f, true)))
                            .chain(legacy_files.into_iter().map(|f| (f, false)))
                            .take(12)
                        {
                            let name = file["name"].as_str().unwrap_or("memory.md").to_owned();
                            let file_req = name.clone();
                            let rt_file = runtime.clone();
                            file_cards.push(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .p_2()
                                    .rounded(px(8.0))
                                    .bg(rgb(0xf2f1ec))
                                    .child(
                                        text(if shared {
                                            format!("{name}（共享）")
                                        } else {
                                            name.clone()
                                        })
                                        .text_xs(),
                                    )
                                    .child(action_button(
                                        "查看",
                                        "读取记忆文件正文",
                                        move || {
                                            rt_file.load_page(
                                                "memoryFile",
                                                json!({"file": file_req, "shared": shared}),
                                            );
                                        },
                                    )),
                            );
                        }
                        if file_cards.is_empty() {
                            view().into_element()
                        } else {
                            view()
                                .gap_1()
                                .child(
                                    text(format!("记忆文件（{}）", file_cards.len()))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .children(file_cards)
                                .into_element()
                        }
                    })
                    .child(if let Some(content) = file_detail_content {
                        view()
                            .p_3()
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(rgb(0xe1dfda))
                            .bg(rgb(0xffffff))
                            .gap_1()
                            .child(
                                text(if file_detail_path.is_empty() {
                                    "记忆文件正文".to_owned()
                                } else {
                                    file_detail_path
                                })
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(text(content).text_xs())
                            .into_element()
                    } else {
                        view().into_element()
                    })
                    .into_element()
            }
            "settings" => view()
                .gap_2()
                .child(cloud_status_row(
                    "Backend",
                    bot.config["backend"]
                        .as_str()
                        .unwrap_or("claude")
                        .to_owned(),
                ))
                .child(cloud_status_row(
                    "Model",
                    bot.config["model"].as_str().unwrap_or("默认").to_owned(),
                ))
                .child(cloud_status_row(
                    "权限策略",
                    bot.config["permission"]
                        .as_str()
                        .unwrap_or("ask")
                        .to_owned(),
                ))
                .child(action_button(
                    "打开完整 Bot 设置",
                    "打开 Bot 设置页面",
                    on_open_bot_settings,
                ))
                .into_element(),
            _ => {
                let work = bot.config["work"].as_array().cloned().unwrap_or_default();
                let bot_id = bot.id.clone();
                view()
                    .gap_3()
                    .child(cloud_status_row("Bot", bot.name))
                    .child(cloud_status_row("ID", bot.id))
                    .child(cloud_status_row("工作线程数", work.len().to_string()))
                    .child(
                        view()
                            .gap_2()
                            .child(text("WorkTimeline").text_xs().font_weight(FontWeight::SEMIBOLD))
                            .child(if work.is_empty() {
                                text("当前没有活动或近期工作线程。")
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground)
                                    .into_element()
                            } else {
                                view()
                                    .gap_2()
                                    .children(work.into_iter().take(12).map(|task| {
                                        let task_id = task["id"].as_str().unwrap_or_default().to_owned();
                                        let thread_id = task["thread"]
                                            .as_str()
                                            .unwrap_or(&task_id)
                                            .to_owned();
                                        let title = task["title"]
                                            .as_str()
                                            .or_else(|| task["goal"].as_str())
                                            .or_else(|| task["instruction"].as_str())
                                            .unwrap_or("工作任务")
                                            .to_owned();
                                        let status = task["status"].as_str().unwrap_or("done").to_owned();
                                        let can_retry = matches!(status.as_str(), "error" | "stopped" | "failed");
                                        let rt_retry = runtime.clone();
                                        let b_retry = bot_id.clone();
                                        let t_retry = task_id.clone();
                                        let t_open = task_id.clone();
                                        let th_open = thread_id.clone();
                                        let has_thread = task["thread"].as_str().is_some();
                                        let open_cb = &on_open_thread;
                                        let _ = open_cb;
                                        view()
                                            .p_2()
                                            .rounded(px(9.0))
                                            .bg(rgb(0xf2f1ec))
                                            .gap_1()
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(text(title).text_xs().font_weight(FontWeight::MEDIUM))
                                                    .child(
                                                        text(status)
                                                            .text_xs()
                                                            .text_color(move || theme().muted_foreground),
                                                    ),
                                            )
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .gap_1()
                                                    .child(if can_retry {
                                                        guarded_action_button(
                                                            "重试",
                                                            "重试工作任务",
                                                            host_online,
                                                            "Host 未连接；连接后可重试任务。",
                                                            move || {
                                                                rt_retry.api_action(
                                                                    "retryWork",
                                                                    json!({"botId": b_retry, "taskId": t_retry}),
                                                                    "重试工作任务",
                                                                );
                                                            },
                                                        )
                                                        .into_element()
                                                    } else {
                                                        view().into_element()
                                                    })
                                                    .child(task_actions(bot_id.clone(), task_id.clone()))
                                                    .child(if has_thread {
                                                        text(format!("线程:{t_open}/{th_open}"))
                                                            .text_xs()
                                                            .text_color(move || theme().muted_foreground)
                                                            .into_element()
                                                    } else {
                                                        view().into_element()
                                                    }),
                                            )
                                    }))
                                    .into_element()
                            }),
                    )
                    .child(disabled_action_button(
                        "Terminal / Browser 分屏标签（尚未迁移）",
                        "分屏终端与浏览器暂不可用",
                        "DetailsPanel 多窗格 TerminalTab / BrowserTab 尚未迁移。",
                    ))
                    .into_element()
            }
        }
    } else {
        text("请先选择一个 Bot 查看详情。")
            .text_sm()
            .text_color(move || theme().muted_foreground)
            .into_element()
    };

    view()
        .w(px(340.0))
        .flex_shrink_0()
        .flex_col()
        .border_l_1()
        .border_color(rgb(0xe9e7e2))
        .bg(rgb(0xfaf9f6))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(rgb(0xe9e7e2))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_1()
                        .child(tab_btn("details", "Details", None))
                        .child(tab_btn("computer", "Computer", None))
                        .child(tab_btn("library", "Library", None))
                        .child(tab_btn("memory", "Memory", None))
                        .child(tab_btn("settings", "Settings", None)),
                )
                .child(action_button("×", "关闭详情面板", move || {
                    on_close()
                })),
        )
        .child(scroll().flex_1().p_4().child(body))
}

pub(crate) fn account_popover(
    state: RemoteSnapshot,
    notice: Signal<String>,
    on_close: Box<dyn Fn() + 'static>,
    on_open_account: Box<dyn Fn() + 'static>,
) -> impl IntoElement {
    let signed_in = state.account_phase == AccountPhase::SignedIn;
    let configured = state.account_phase != AccountPhase::Unconfigured;
    let email = state
        .user
        .as_ref()
        .and_then(|user| user.email_addresses.first())
        .map(|addr| addr.email_address.clone())
        .unwrap_or_else(|| "已登录账户".to_owned());
    let close_for_manage = on_close;
    let open_account = on_open_account;
    view()
        .w(px(236.0))
        .p_3()
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(0xe1dfda))
        .bg(rgb(0xffffff))
        .gap_2()
        .child(
            text(if signed_in {
                email
            } else if configured {
                "Not signed in".to_owned()
            } else {
                "账户未初始化".to_owned()
            })
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(if signed_in {
            view()
                .gap_1()
                .child(action_button(
                    "管理账户",
                    "前往账户页面",
                    move || {
                        close_for_manage();
                        open_account();
                    },
                ))
                .into_element()
        } else if configured {
            let rt = notice;
            view()
                .gap_1()
                .child(action_button(
                    "前往账户页登录",
                    "打开账户页面",
                    move || {
                        close_for_manage();
                        open_account();
                    },
                ))
                .child(
                    text("支持 Apple / Google / GitHub 登录")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                )
                .style_when(move || !rt.get().is_empty(), |s| s)
                .into_element()
        } else {
            view()
                .gap_1()
                .child(action_button(
                    "查看账户状态",
                    "打开账户页面",
                    move || {
                        close_for_manage();
                        open_account();
                    },
                ))
                .into_element()
        })
}

pub(crate) fn usage_page(
    host_online: bool,
    raw_usage: String,
    runtime: Runtime,
) -> impl IntoElement {
    let parsed = serde_json::from_str::<Value>(&raw_usage).ok();
    let providers = parsed
        .as_ref()
        .and_then(|value| value["providers"].as_array().cloned())
        .unwrap_or_default();
    let services = parsed
        .as_ref()
        .and_then(|value| value["services"].as_array().cloned())
        .unwrap_or_default();
    let rt = runtime.clone();
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(860.0))
            .gap_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Usage")
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(guarded_action_button(
                        "刷新用量",
                        "刷新 Provider 用量",
                        host_online,
                        "Host 未连接；连接后可读取 Provider 用量。",
                        move || rt.load_page("usage", json!({})),
                    )),
            )
            .child(if !host_online {
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .child(
                        text("本机 Host 未连接；连接后可读取各 Agent Provider 的实时用量与重置时间。")
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                    )
                    .into_element()
            } else if providers.is_empty() {
                view()
                    .p_5()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .child(
                        text("No usage information yet.")
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                    )
                    .into_element()
            } else {
                view()
                    .gap_3()
                    .children(providers.into_iter().map(|provider| {
                        let name = provider["name"]
                            .as_str()
                            .or_else(|| provider["id"].as_str())
                            .unwrap_or("Provider")
                            .to_owned();
                        let windows = provider["windows"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                        let login_profiles = provider["loginProfiles"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                        let default_failed = provider["failedAt"].as_i64().is_some();
                        let render_window = |win: Value| {
                            let title = win["label"]
                                .as_str()
                                .or_else(|| win["id"].as_str())
                                .unwrap_or("配额窗口")
                                .to_owned();
                            let pct_value = win["percent"]
                                .as_f64()
                                .or_else(|| win["usedPercent"].as_f64());
                            let custom_text = win["text"].as_str().unwrap_or("").trim().to_owned();
                            let reset_text = win["resetsText"]
                                .as_str()
                                .map(str::to_owned)
                                .or_else(|| win["resetsAt"].as_str().map(str::to_owned))
                                .or_else(|| {
                                    win["resetsAt"]
                                        .as_i64()
                                        .map(|ts| format!("timestamp:{ts}"))
                                })
                                .unwrap_or_default();
                            let detail = if !custom_text.is_empty() {
                                custom_text
                            } else {
                                let pct = pct_value
                                    .map(|v| format!("{:.0}%", v.round()))
                                    .unwrap_or_else(|| "—".to_owned());
                                if reset_text.is_empty() {
                                    pct
                                } else {
                                    format!("{pct} · 重置：{reset_text}")
                                }
                            };
                            let bar_width = pct_value
                                .map(|v| (v.clamp(0.0, 100.0) / 100.0 * 320.0) as f32)
                                .unwrap_or(0.0);
                            view()
                                .gap_1()
                                .child(cloud_status_row(title, detail))
                                .child(if custom_text_present(&win) {
                                    view().into_element()
                                } else {
                                    view()
                                        .w(px(320.0))
                                        .h(px(6.0))
                                        .rounded(px(999.0))
                                        .bg(rgb(0xefede8))
                                        .child(
                                            view()
                                                .h(px(6.0))
                                                .w(px(bar_width))
                                                .rounded(px(999.0))
                                                .bg(rgb(0x2f6feb)),
                                        )
                                        .into_element()
                                })
                        };
                        view()
                            .p_4()
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(rgb(0xe7e5df))
                            .bg(rgb(0xffffff))
                            .gap_2()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(text(name).font_weight(FontWeight::SEMIBOLD))
                                    .child(if default_failed {
                                        text("Out of date")
                                            .text_xs()
                                            .text_color(rgb(0x8a5c32))
                                            .into_element()
                                    } else {
                                        view().into_element()
                                    }),
                            )
                            .children(windows.into_iter().map(render_window))
                            .children(login_profiles.into_iter().map(|profile| {
                                let profile_name = profile["name"]
                                    .as_str()
                                    .unwrap_or("Default login profile")
                                    .to_owned();
                                let profile_failed = profile["failedAt"].as_i64().is_some();
                                let profile_windows = profile["windows"]
                                    .as_array()
                                    .cloned()
                                    .unwrap_or_default();
                                view()
                                    .pt_2()
                                    .gap_1()
                                    .border_t_1()
                                    .border_color(rgb(0xefede8))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                text(profile_name)
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground),
                                            )
                                            .child(if profile_failed {
                                                text("Out of date")
                                                    .text_xs()
                                                    .text_color(rgb(0x8a5c32))
                                                    .into_element()
                                            } else {
                                                view().into_element()
                                            }),
                                    )
                                    .children(profile_windows.into_iter().map(render_window))
                            }))
                    }))
                    .child(if services.is_empty() {
                        view().into_element()
                    } else {
                        let service_ids: Vec<String> = services
                            .iter()
                            .filter_map(|s| s["id"].as_str().map(str::to_owned))
                            .collect();
                        view()
                            .p_4()
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(rgb(0xe7e5df))
                            .bg(rgb(0xffffff))
                            .gap_2()
                            .child(
                                text("显示配置与排序（Services）")
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .children(services.into_iter().enumerate().map(|(idx, svc)| {
                                let id = svc["id"].as_str().unwrap_or_default().to_owned();
                                let name = svc["name"].as_str().unwrap_or(&id).to_owned();
                                let shown = svc["shown"].as_bool().unwrap_or(true);
                                let rt = runtime.clone();
                                let rt_up = runtime.clone();
                                let rt_down = runtime.clone();
                                let mut up_ids = service_ids.clone();
                                if idx > 0 && idx < up_ids.len() {
                                    up_ids.swap(idx, idx - 1);
                                }
                                let mut down_ids = service_ids.clone();
                                if idx + 1 < down_ids.len() {
                                    down_ids.swap(idx, idx + 1);
                                }
                                let can_up = idx > 0;
                                let can_down = idx + 1 < service_ids.len();
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(text(name).text_sm())
                                    .child(
                                        view()
                                            .flex_row()
                                            .gap_1()
                                            .child(guarded_action_button(
                                                "↑",
                                                "上移 Provider 排序",
                                                can_up,
                                                "已在最前",
                                                move || {
                                                    rt_up.api_action(
                                                        "setUsageOrder",
                                                        json!({"ids": up_ids}),
                                                        "调整用量排序",
                                                    );
                                                    rt_up.load_page("usage", json!({}));
                                                },
                                            ))
                                            .child(guarded_action_button(
                                                "↓",
                                                "下移 Provider 排序",
                                                can_down,
                                                "已在最后",
                                                move || {
                                                    rt_down.api_action(
                                                        "setUsageOrder",
                                                        json!({"ids": down_ids}),
                                                        "调整用量排序",
                                                    );
                                                    rt_down.load_page("usage", json!({}));
                                                },
                                            ))
                                            .child(action_button(
                                                if shown { "隐藏" } else { "显示" },
                                                "切换 Provider 用量显示",
                                                move || {
                                                    rt.api_action(
                                                        "setUsageShown",
                                                        json!({"id": id, "shown": !shown}),
                                                        "更新用量显示",
                                                    );
                                                    rt.load_page("usage", json!({}));
                                                },
                                            )),
                                    )
                            }))
                            .into_element()
                    })
                    .into_element()
            }),
    )
}

fn custom_text_present(win: &Value) -> bool {
    win["text"]
        .as_str()
        .is_some_and(|text| !text.trim().is_empty())
}

pub(crate) struct ExtensionsPageProps {
    pub(crate) tab: Signal<String>,
    pub(crate) search: Signal<String>,
    pub(crate) skill_name: Signal<String>,
    pub(crate) skill_desc: Signal<String>,
    pub(crate) skill_prompt: Signal<String>,
    pub(crate) conn_name: Signal<String>,
    pub(crate) conn_cmd: Signal<String>,
    pub(crate) conn_url: Signal<String>,
    pub(crate) login_site: Signal<String>,
    pub(crate) login_user: Signal<String>,
    pub(crate) login_pass: Signal<String>,
    pub(crate) host_online: bool,
    pub(crate) raw_market: String,
    pub(crate) raw_skills: String,
    pub(crate) raw_logins: String,
    pub(crate) raw_hello: String,
    pub(crate) runtime: Runtime,
}

pub(crate) fn extensions_page(props: ExtensionsPageProps) -> impl IntoElement {
    let ExtensionsPageProps {
        tab,
        search,
        skill_name,
        skill_desc,
        skill_prompt,
        conn_name,
        conn_cmd,
        conn_url,
        login_site,
        login_user,
        login_pass,
        host_online,
        raw_market,
        raw_skills,
        raw_logins,
        raw_hello,
        runtime,
    } = props;
    let active = tab.get();
    let tab_btn = |id: &'static str, title: &'static str, load_page_key: Option<&'static str>| {
        let is_selected = active == id;
        let rt = runtime.clone();
        view()
            .px_3()
            .py_2()
            .rounded(px(9.0))
            .bg(if is_selected {
                rgb(0xe9e8e5)
            } else {
                rgb(0xf8f8f6)
            })
            .on_press(move || {
                tab.set(id.to_owned());
                if let Some(key) = load_page_key {
                    rt.load_page(key, json!({}));
                }
            })
            .label(format!("扩展标签:{title}"))
            .child(text(title).text_sm().font_weight(if is_selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            }))
    };

    let query = search.get().trim().to_lowercase();
    let market_parsed = serde_json::from_str::<Value>(&raw_market).ok();
    let connectors = market_parsed
        .as_ref()
        .and_then(|value| {
            value["items"]
                .as_array()
                .or_else(|| value["connectors"].as_array())
                .or_else(|| value.as_array())
                .cloned()
        })
        .unwrap_or_default();
    let skills_parsed = serde_json::from_str::<Value>(&raw_skills).ok();
    let skills = skills_parsed
        .as_ref()
        .and_then(|value| {
            value["items"]
                .as_array()
                .or_else(|| value["skills"].as_array())
                .or_else(|| value.as_array())
                .cloned()
        })
        .unwrap_or_default();

    let body = match active.as_str() {
        "connectors" => {
            let filtered = connectors
                .into_iter()
                .filter(|item| {
                    query.is_empty()
                        || item["name"]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&query)
                })
                .collect::<Vec<_>>();
            let rt_add_conn = runtime.clone();
            let custom_conn_card = view()
                .p_4()
                .rounded(px(14.0))
                .border_1()
                .border_color(rgb(0xe7e5df))
                .bg(rgb(0xffffff))
                .gap_2()
                .child(text("添加自定义 Connector").text_sm().font_weight(FontWeight::SEMIBOLD))
                .child(
                    nsh_base::input()
                        .value(conn_name)
                        .on_change(move |value: &str| conn_name.set(value.to_owned()))
                        .placeholder("Connector 名称")
                        .px_3()
                        .py_2()
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(0xe1dfda)),
                )
                .child(
                    nsh_base::input()
                        .value(conn_cmd)
                        .on_change(move |value: &str| conn_cmd.set(value.to_owned()))
                        .placeholder("命令（如 npx -y @modelcontextprotocol/server-filesystem ...，与 URL 二选一）")
                        .px_3()
                        .py_2()
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(0xe1dfda)),
                )
                .child(
                    nsh_base::input()
                        .value(conn_url)
                        .on_change(move |value: &str| conn_url.set(value.to_owned()))
                        .placeholder("或远程 HTTPS MCP URL")
                        .px_3()
                        .py_2()
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(0xe1dfda)),
                )
                .child(guarded_action_button(
                    "添加自定义 Connector",
                    "安装自定义 Connector",
                    host_online,
                    "Host 未连接；连接后可添加自定义 Connector。",
                    move || {
                        let name = conn_name.get_untracked();
                        let cmd = conn_cmd.get_untracked();
                        let url = conn_url.get_untracked();
                        if name.trim().is_empty() || (cmd.trim().is_empty() && url.trim().is_empty())
                        {
                            return;
                        }
                        rt_add_conn.api_action(
                            "installConnector",
                            json!({
                                "name": name.trim(),
                                "command": if cmd.trim().is_empty() { Value::Null } else { json!(cmd.trim()) },
                                "url": if url.trim().is_empty() { Value::Null } else { json!(url.trim()) },
                                "env": {},
                                "headers": {},
                            }),
                            "添加自定义 Connector",
                        );
                        conn_name.set(String::new());
                        conn_cmd.set(String::new());
                        conn_url.set(String::new());
                        rt_add_conn.load_page("marketplace", json!({}));
                    },
                ));
            let list_body = if !host_online {
                text("本机 Host 未连接；连接后可浏览并安装 Connectors。")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element()
            } else if filtered.is_empty() {
                text("暂无匹配的 Connectors，请点击右上角「刷新扩展目录」。")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element()
            } else {
                view()
                    .gap_2()
                    .children(filtered.into_iter().map(|item| {
                        let id = item["id"].as_str().unwrap_or_default().to_owned();
                        let name = item["name"].as_str().unwrap_or("Connector").to_owned();
                        let registry_name = item["registryName"]
                            .as_str()
                            .unwrap_or(&name)
                            .to_owned();
                        let desc = item["description"]
                            .as_str()
                            .unwrap_or("MCP / Hosted Connector")
                            .to_owned();
                        let installed = item["installed"].as_bool().unwrap_or(false);
                        let option = item["options"]
                            .as_array()
                            .and_then(|opts| opts.first())
                            .and_then(|opt| opt["id"].as_str())
                            .unwrap_or("default")
                            .to_owned();
                        let rt = runtime.clone();
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .p_4()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(rgb(0xe7e5df))
                            .bg(rgb(0xffffff))
                            .child(
                                view()
                                    .gap_1()
                                    .child(text(name.clone()).font_weight(FontWeight::SEMIBOLD))
                                    .child(
                                        text(desc)
                                            .text_xs()
                                            .text_color(move || theme().muted_foreground),
                                    ),
                            )
                            .child(if installed {
                                action_button("移除", "移除 Connector", move || {
                                    rt.api_action("removeConnector", json!({"id": id}), "移除 Connector");
                                    rt.load_page("marketplace", json!({}));
                                })
                                .into_element()
                            } else {
                                action_button("安装", "安装 Connector", move || {
                                    rt.api_action(
                                        "installConnector",
                                        json!({"registryName": registry_name, "option": option, "inputs": {}}),
                                        "安装 Connector",
                                    );
                                    rt.load_page("marketplace", json!({}));
                                })
                                .into_element()
                            })
                    }))
                    .into_element()
            };
            view()
                .gap_3()
                .child(custom_conn_card)
                .child(list_body)
                .into_element()
        }
        "skills" => {
            let filtered = skills
                .into_iter()
                .filter(|item| {
                    query.is_empty()
                        || item["name"]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&query)
                })
                .collect::<Vec<_>>();
            let rt_add_skill = runtime.clone();
            let custom_skill_card = view()
                .p_4()
                .rounded(px(14.0))
                .border_1()
                .border_color(rgb(0xe7e5df))
                .bg(rgb(0xffffff))
                .gap_2()
                .child(
                    text("编写自定义 Skill")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    nsh_base::input()
                        .value(skill_name)
                        .on_change(move |value: &str| skill_name.set(value.to_owned()))
                        .placeholder("Skill 名称")
                        .px_3()
                        .py_2()
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(0xe1dfda)),
                )
                .child(
                    nsh_base::input()
                        .value(skill_desc)
                        .on_change(move |value: &str| skill_desc.set(value.to_owned()))
                        .placeholder("简短说明")
                        .px_3()
                        .py_2()
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(0xe1dfda)),
                )
                .child(
                    nsh_base::input()
                        .value(skill_prompt)
                        .on_change(move |value: &str| skill_prompt.set(value.to_owned()))
                        .placeholder("Skill 指令内容（SKILL.md 正文）")
                        .px_3()
                        .py_2()
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(0xe1dfda)),
                )
                .child(guarded_action_button(
                    "保存自定义 Skill",
                    "创建并安装自定义 Skill",
                    host_online,
                    "Host 未连接；连接后可创建自定义 Skill。",
                    move || {
                        let name = skill_name.get_untracked();
                        let desc = skill_desc.get_untracked();
                        let instructions = skill_prompt.get_untracked();
                        if name.trim().is_empty() || instructions.trim().is_empty() {
                            return;
                        }
                        rt_add_skill.api_action(
                            "installSkill",
                            json!({
                                "name": name.trim(),
                                "description": desc.trim(),
                                "instructions": instructions.trim(),
                            }),
                            "创建自定义 Skill",
                        );
                        skill_name.set(String::new());
                        skill_desc.set(String::new());
                        skill_prompt.set(String::new());
                        rt_add_skill.load_page("skills", json!({}));
                    },
                ));
            let list_body = if !host_online {
                text("本机 Host 未连接；连接后可读取与安装 Skills。")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element()
            } else if filtered.is_empty() {
                text("暂无匹配的 Skills，请点击右上角「刷新扩展目录」。")
                    .text_sm()
                    .text_color(move || theme().muted_foreground)
                    .into_element()
            } else {
                view()
                    .gap_2()
                    .children(filtered.into_iter().map(|item| {
                        let name = item["name"].as_str().unwrap_or("Skill").to_owned();
                        let desc = item["description"].as_str().unwrap_or("").to_owned();
                        let source = item["source"]
                            .as_str()
                            .or_else(|| item["id"].as_str())
                            .unwrap_or(&name)
                            .to_owned();
                        let rt = runtime.clone();
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .p_4()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(rgb(0xe7e5df))
                            .bg(rgb(0xffffff))
                            .child(
                                view()
                                    .gap_1()
                                    .child(text(name).font_weight(FontWeight::SEMIBOLD))
                                    .child(
                                        text(desc)
                                            .text_xs()
                                            .text_color(move || theme().muted_foreground),
                                    ),
                            )
                            .child(action_button("安装 Skill", "安装 Skill", move || {
                                rt.api_action(
                                    "installSkill",
                                    json!({"source": source}),
                                    "安装 Skill",
                                );
                                rt.load_page("skills", json!({}));
                            }))
                    }))
                    .into_element()
            };
            view()
                .gap_3()
                .child(custom_skill_card)
                .child(list_body)
                .into_element()
        }
        _ => {
            let rt_login = runtime.clone();
            let rt_logins_refresh = runtime.clone();
            let rt_hello_refresh = runtime.clone();
            let logins_parsed = serde_json::from_str::<Value>(&raw_logins).ok();
            let saved_logins = logins_parsed
                .as_ref()
                .and_then(|v| v["items"].as_array().cloned())
                .unwrap_or_default();
            let hello_parsed = serde_json::from_str::<Value>(&raw_hello).ok();
            let backends = hello_parsed
                .as_ref()
                .and_then(|v| v["backends"].as_array().cloned())
                .unwrap_or_default()
                .into_iter()
                .filter(|b| {
                    query.is_empty()
                        || b["name"]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&query)
                })
                .collect::<Vec<_>>();
            view()
                .gap_3()
                .child(
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_2()
                        .child(
                            text("保存网站/应用登录凭证（Credential Logins）")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            nsh_base::input()
                                .value(login_site)
                                .on_change(move |value: &str| login_site.set(value.to_owned()))
                                .placeholder("站点或应用名称（如 github.com）")
                                .px_3()
                                .py_2()
                                .rounded(px(9.0))
                                .border_1()
                                .border_color(rgb(0xe1dfda)),
                        )
                        .child(
                            nsh_base::input()
                                .value(login_user)
                                .on_change(move |value: &str| login_user.set(value.to_owned()))
                                .placeholder("用户名 / 邮箱")
                                .px_3()
                                .py_2()
                                .rounded(px(9.0))
                                .border_1()
                                .border_color(rgb(0xe1dfda)),
                        )
                        .child(
                            nsh_base::input()
                                .value(login_pass)
                                .on_change(move |value: &str| login_pass.set(value.to_owned()))
                                .placeholder("密码或访问令牌")
                                .px_3()
                                .py_2()
                                .rounded(px(9.0))
                                .border_1()
                                .border_color(rgb(0xe1dfda)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap_2()
                                .child(guarded_action_button(
                                    "保存登录凭证",
                                    "保存登录凭证到 Host 钥匙串",
                                    host_online,
                                    "Host 未连接；连接后可保存登录凭证。",
                                    move || {
                                        let site = login_site.get_untracked();
                                        let username = login_user.get_untracked();
                                        let password = login_pass.get_untracked();
                                        if site.trim().is_empty() || username.trim().is_empty() {
                                            return;
                                        }
                                        rt_login.api_action(
                                            "credentialSaveLogin",
                                            json!({
                                                "site": site.trim(),
                                                "username": username.trim(),
                                                "password": password,
                                            }),
                                            "保存登录凭证",
                                        );
                                        login_site.set(String::new());
                                        login_user.set(String::new());
                                        login_pass.set(String::new());
                                        rt_login.load_page("logins", json!({}));
                                    },
                                ))
                                .child(guarded_action_button(
                                    "刷新已保存凭证",
                                    "刷新 Credential Logins 列表",
                                    host_online,
                                    "Host 未连接；连接后可读取已保存凭证。",
                                    move || rt_logins_refresh.load_page("logins", json!({})),
                                )),
                        )
                        .child(if saved_logins.is_empty() {
                            text("暂无已保存凭证或尚未点击「刷新已保存凭证」。")
                                .text_xs()
                                .text_color(move || theme().muted_foreground)
                                .into_element()
                        } else {
                            view()
                                .gap_2()
                                .children(saved_logins.into_iter().map(|item| {
                                    let id = item["id"].as_str().unwrap_or_default().to_owned();
                                    let site = item["site"].as_str().unwrap_or("站点").to_owned();
                                    let user = item["username"].as_str().unwrap_or("").to_owned();
                                    let rt_del = runtime.clone();
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .p_3()
                                        .rounded(px(9.0))
                                        .bg(rgb(0xf5f4f1))
                                        .child(
                                            text(format!("{site} · {user}"))
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM),
                                        )
                                        .child(action_button(
                                            "删除",
                                            "删除已保存凭证",
                                            move || {
                                                rt_del.api_action(
                                                    "credentialRemoveLogin",
                                                    json!({"id": id}),
                                                    "删除登录凭证",
                                                );
                                                rt_del.load_page("logins", json!({}));
                                            },
                                        ))
                                }))
                                .into_element()
                        }),
                )
                .child(
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_3()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text("Agents & Login Profiles")
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(guarded_action_button(
                                    "刷新 Agents 状态",
                                    "从 Host 读取 backends 与 loginProfiles",
                                    host_online,
                                    "Host 未连接；连接后可读取 Agents 与 LoginProfiles。",
                                    move || rt_hello_refresh.load_page("hello", json!({})),
                                )),
                        )
                        .child(if backends.is_empty() {
                            text(
                                "暂无 Agent Backend 列表，请连接 Host 后点击「刷新 Agents 状态」。",
                            )
                            .text_xs()
                            .text_color(move || theme().muted_foreground)
                            .into_element()
                        } else {
                            view()
                                .gap_2()
                                .children(backends.into_iter().map(|b| {
                                    let bid = b["id"].as_str().unwrap_or_default().to_owned();
                                    let bname = b["name"].as_str().unwrap_or(&bid).to_owned();
                                    let avail = b["available"].as_bool().unwrap_or(false);
                                    let installed = b["installed"].as_bool().unwrap_or(false);
                                    let signed_in = b["signedIn"].as_bool();
                                    let profiles =
                                        b["loginProfiles"].as_array().cloned().unwrap_or_default();
                                    let rt_auth = runtime.clone();
                                    let bid_auth = bid.clone();
                                    let status_line = format!(
                                        "{} · {}",
                                        if avail || installed {
                                            "可用"
                                        } else {
                                            "未安装"
                                        },
                                        match signed_in {
                                            Some(true) => "已登录",
                                            Some(false) => "未登录",
                                            None => "状态未知",
                                        }
                                    );
                                    view()
                                        .p_3()
                                        .rounded(px(10.0))
                                        .bg(rgb(0xf5f4f1))
                                        .gap_2()
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    view()
                                                        .gap_1()
                                                        .child(
                                                            text(bname)
                                                                .text_sm()
                                                                .font_weight(FontWeight::SEMIBOLD),
                                                        )
                                                        .child(
                                                            text(status_line).text_xs().text_color(
                                                                move || theme().muted_foreground,
                                                            ),
                                                        ),
                                                )
                                                .child(action_button(
                                                    "检查登录",
                                                    "调用 agentAuth 检查登录状态",
                                                    move || {
                                                        rt_auth.api_action(
                                                            "agentAuth",
                                                            json!({"backend": bid_auth}),
                                                            "检查 Agent 登录状态",
                                                        );
                                                        rt_auth.load_page("hello", json!({}));
                                                    },
                                                )),
                                        )
                                        .child(if profiles.is_empty() {
                                            view().into_element()
                                        } else {
                                            view()
                                                .gap_1()
                                                .children(profiles.into_iter().map(|lp| {
                                                    let lp_name = lp["name"]
                                                        .as_str()
                                                        .or_else(|| lp["id"].as_str())
                                                        .unwrap_or("LoginProfile")
                                                        .to_owned();
                                                    let lp_email = lp["email"]
                                                        .as_str()
                                                        .unwrap_or("")
                                                        .to_owned();
                                                    let lp_label = if lp_email.is_empty() {
                                                        format!("Profile: {lp_name}")
                                                    } else {
                                                        format!("Profile: {lp_name} ({lp_email})")
                                                    };
                                                    text(lp_label).text_xs()
                                                }))
                                                .into_element()
                                        })
                                }))
                                .into_element()
                        })
                        .child(disabled_action_button(
                            "打开交互式终端安装向导（尚未迁移）",
                            "Agent PTY 安装向导暂不可用",
                            "agentSetup PTY 终端控件尚未迁移到 NSH。",
                        )),
                )
                .into_element()
        }
    };

    let rt = runtime.clone();
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(900.0))
            .gap_4()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Extensions")
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(guarded_action_button(
                        "刷新扩展目录",
                        "刷新 Extensions 目录",
                        host_online,
                        "Host 未连接；连接后可刷新扩展目录。",
                        move || {
                            rt.load_page("marketplace", json!({}));
                            rt.load_page("skills", json!({}));
                        },
                    )),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(tab_btn("agents", "Agents", None))
                    .child(tab_btn("connectors", "Connectors", Some("marketplace")))
                    .child(tab_btn("skills", "Skills", Some("skills"))),
            )
            .child(
                nsh_base::input()
                    .value(search)
                    .on_change(move |value: &str| search.set(value.to_owned()))
                    .placeholder("搜索 Agents / Connectors / Skills…")
                    .px_3()
                    .py_2()
                    .rounded(px(9.0))
                    .border_1()
                    .border_color(rgb(0xe1dfda)),
            )
            .child(body),
    )
}
