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

pub(crate) struct SettingsPageProps {
    pub(crate) settings_tab: Signal<String>,
    pub(crate) host_online: bool,
    pub(crate) page_data: std::collections::BTreeMap<String, String>,
    pub(crate) remote: RemoteSnapshot,
    pub(crate) runtime: Runtime,
    pub(crate) on_open_account: Box<dyn Fn() + 'static>,
}

pub(crate) fn settings_page(props: SettingsPageProps) -> impl IntoElement {
    let SettingsPageProps {
        settings_tab,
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
                        .child(action_button("打开账户详情", "前往账户页面", move || {
                            on_open_account();
                        })),
                )
                .child(
                    view()
                        .p_4()
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(0xe7e5df))
                        .bg(rgb(0xffffff))
                        .gap_2()
                        .child(text("外观与偏好").font_weight(FontWeight::SEMIBOLD))
                        .child(cloud_status_row("外观主题", "跟随系统（NSH 默认）".into()))
                        .child(cloud_status_row("应用语言", "简体中文".into()))
                        .child(disabled_action_button(
                            "外观 / 字号 / Dock / 灵动岛偏好（尚未迁移）",
                            "通用偏好设置暂不可修改",
                            "官方 prefs（appearance、textSize、language、Dock、Island）持久化尚未迁移。",
                        )),
                )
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
                            .child(text("Over SSH").font_weight(FontWeight::SEMIBOLD))
                            .child(disabled_action_button(
                                "添加 SSH 电脑（尚未迁移）",
                                "添加 SSH 电脑暂不可用",
                                "SSH profile 管理、密钥配置发现与远程 Host 隧道尚未迁移到 NSH。",
                            )),
                    )
                    .child(
                        text("通过 SSH 在其他电脑上运行 Bot 的配置文件与隧道管理尚未迁移。")
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                    ),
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
    runtime: Runtime,
) -> impl IntoElement {
    let parsed = serde_json::from_str::<Value>(&raw_network).ok();
    let networks = parsed
        .as_ref()
        .and_then(|value| value["networks"].as_array().cloned())
        .unwrap_or_default();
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
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(disabled_action_button(
                        "创建网络（尚未迁移）",
                        "创建网络暂不可用",
                        "NetworkSetupSheet 创建向导尚未迁移到 NSH。",
                    ))
                    .child(disabled_action_button(
                        "加入网络（尚未迁移）",
                        "加入网络暂不可用",
                        "邀请码加入与恢复流程尚未迁移到 NSH。",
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
                        view()
                            .p_4()
                            .rounded(px(14.0))
                            .border_1()
                            .border_color(rgb(0xe7e5df))
                            .bg(rgb(0xffffff))
                            .gap_1()
                            .child(text(name).font_weight(FontWeight::SEMIBOLD))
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
    pub(crate) library_raw: String,
    pub(crate) runtime: Runtime,
    pub(crate) on_close: Box<dyn Fn() + 'static>,
    pub(crate) on_open_bot_settings: Box<dyn Fn() + 'static>,
}

pub(crate) fn details_panel(props: DetailsPanelProps) -> impl IntoElement {
    let DetailsPanelProps {
        bot,
        host_online,
        tab,
        library_raw,
        runtime,
        on_close,
        on_open_bot_settings,
    } = props;
    let active = tab.get();
    let tab_btn = |id: &'static str, title: &'static str, load_lib: bool| {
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
                if load_lib {
                    rt.load_page("library", json!({}));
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
                .into_element(),
            "library" => {
                let rt = runtime.clone();
                view()
                    .gap_2()
                    .child(guarded_action_button(
                        "刷新 Library",
                        "刷新 Bot Library",
                        host_online,
                        "Host 未连接；连接后可读取 Library。",
                        move || rt.load_page("library", json!({})),
                    ))
                    .child(
                        text(if library_raw.trim().is_empty() {
                            "尚未加载 Library 或当前 Bot 无产物记录。".to_owned()
                        } else {
                            library_raw
                        })
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                    )
                    .into_element()
            }
            "memory" => view()
                .gap_2()
                .child(cloud_status_row(
                    "共享记忆",
                    status_text(bot.config["sharedMemory"].as_bool()),
                ))
                .child(cloud_status_row(
                    "Harness 记忆",
                    status_text(bot.config["harnessMemory"].as_bool()),
                ))
                .child(disabled_action_button(
                    "Memory 文件编辑器（尚未迁移）",
                    "Memory 文件编辑暂不可用",
                    "官方 MemoryFiles 浏览与编辑视图尚未迁移。",
                ))
                .into_element(),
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
            _ => view()
                .gap_2()
                .child(cloud_status_row("Bot", bot.name))
                .child(cloud_status_row("ID", bot.id))
                .child(cloud_status_row(
                    "工作线程数",
                    bot.config["work"]
                        .as_array()
                        .map_or(0, Vec::len)
                        .to_string(),
                ))
                .child(disabled_action_button(
                    "Terminal / Browser 分屏标签（尚未迁移）",
                    "分屏终端与浏览器暂不可用",
                    "DetailsPanel 多窗格 TerminalTab / BrowserTab 尚未迁移。",
                ))
                .into_element(),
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
                        .child(tab_btn("details", "Details", false))
                        .child(tab_btn("computer", "Computer", false))
                        .child(tab_btn("library", "Library", true))
                        .child(tab_btn("memory", "Memory", false))
                        .child(tab_btn("settings", "Settings", false)),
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
