use codync_nshm::{BotSummary, Runtime};
use nsh_base::{MenuButtonItem, alert_dialog, input, menu_button, theme};
use nsh_core::prelude::*;
use serde_json::{Value, json};

pub fn native_menu(
    label: impl Into<String>,
    accessibility: impl Into<String>,
    items: Vec<MenuButtonItem>,
    select: impl Fn(&str) + 'static,
) -> impl IntoElement {
    menu_button()
        .items(items)
        .accessibility_label(Some(SharedString::from(accessibility.into())))
        .on_select(move |id: &SharedString| select(id.as_ref()))
        .px_2()
        .py_1()
        .rounded(px(7.0))
        .child(
            text(label.into())
                .text_size(px(12.0))
                .max_w(px(260.0))
                .truncate(),
        )
}

pub fn reactive_menu(
    label: &'static str,
    accessibility: &'static str,
    items: impl Fn() -> Vec<MenuButtonItem> + 'static,
    select: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let select = std::rc::Rc::new(select);
    // Preserve native AppKit menu tracking during unrelated SSE/status updates.
    let items = computed(items);
    dynamic(move || {
        let select = select.clone();
        native_menu(label, accessibility, items.get(), move |id| select(id))
    })
}

pub fn is_image(name: &str) -> bool {
    name.rsplit('.').next().is_some_and(|ext| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp"
        )
    })
}

pub fn bot_working(bot: &BotSummary) -> bool {
    matches!(
        bot.status.as_str(),
        "working" | "thinking" | "running" | "needsInput"
    )
}

pub fn roster_preview(bot: &BotSummary) -> String {
    let preview = if !bot.activity.is_empty() {
        bot.activity.clone()
    } else if matches!(bot.status.as_str(), "error" | "failed") {
        "运行出错".into()
    } else if let Some(last) = bot.config["lastMessage"].as_str() {
        last.to_owned()
    } else if bot.config["kind"] == "group" {
        format!(
            "{} 位成员",
            bot.config["members"].as_array().map_or(0, Vec::len)
        )
    } else {
        "尚无消息".to_owned()
    };
    preview.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn roster_section(bot: &BotSummary) -> String {
    if bot.config["pinned"] == true {
        "已固定".into()
    } else {
        bot.config["section"]
            .as_str()
            .filter(|section| !section.is_empty())
            .unwrap_or("对话")
            .to_owned()
    }
}

pub fn filtered_bots(bots: &[BotSummary], query: &str, filter: &str) -> Vec<BotSummary> {
    let query = query.trim().to_lowercase();
    let mut result = bots
        .iter()
        .filter(|bot| {
            let hidden = bot.config["hidden"] == true;
            let matches = match filter {
                "unread" => bot.unread > 0 && !hidden,
                "working" => bot_working(bot) && !hidden,
                "groups" => bot.config["kind"] == "group" && !hidden,
                "hidden" => hidden,
                _ => !hidden,
            };
            matches
                && (query.is_empty()
                    || format!(
                        "{} {} {}",
                        bot.name,
                        bot.backend,
                        bot.config["section"].as_str().unwrap_or_default()
                    )
                    .to_lowercase()
                    .contains(&query))
        })
        .cloned()
        .collect::<Vec<_>>();
    result.sort_by_key(|bot| {
        (
            bot.config["pinned"] != true,
            bot.config["section"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        )
    });
    result
}

pub fn draft_field(
    label: &'static str,
    draft: Signal<Value>,
    key: &'static str,
    multiline: bool,
) -> impl IntoElement {
    view()
        .gap_1()
        .child(
            text(label)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            input()
                .label(label)
                .placeholder(label)
                .multiline(multiline)
                .value(move || {
                    draft.with(|value| value[key].as_str().unwrap_or_default().to_owned())
                })
                .on_change(move |text: &str| draft.update(|value| value[key] = json!(text)))
                .min_h(px(if multiline { 70.0 } else { 32.0 }))
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(0xe4e3df)),
        )
}

pub const TEMPLATE_FIELDS: &[&str] = &[
    "kind",
    "name",
    "description",
    "members",
    "backend",
    "model",
    "modelOptions",
    "command",
    "cwd",
    "permission",
    "mode",
    "avatarColor",
    "avatarShape",
    "projects",
    "skills",
    "connectors",
    "section",
    "notify",
    "computer",
    "manageTeam",
    "sharedMemory",
    "harnessMemory",
    "fastMode",
    "maxThreads",
    "threadWorktrees",
    "worktreeMode",
    "slowNearLimit",
    "compaction",
    "sharedFolders",
];

pub fn fresh_bot() -> Value {
    json!({"name":"", "description":"", "backend":"claude", "cwd":"", "permission":"ask", "mode":"auto"})
}

pub fn bot_form(
    draft: Signal<Value>,
    runtime: Runtime,
    online: bool,
    bots: Vec<BotSummary>,
    notice: Signal<String>,
) -> impl IntoElement {
    let group = draft.with_untracked(|value| value["kind"] == "group");
    let editing = draft.with_untracked(|value| value["id"].as_str().is_some());
    let mut form = view()
        .gap_3()
        .w_full()
        .max_w(px(620.0))
        .child(
            text(if group { "群聊" } else { "新建 Bot" })
                .text_size(px(22.0))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(draft_field("名称", draft, "name", false))
        .child(draft_field("说明", draft, "description", true));
    if group {
        form = form.child(text("成员 · 所有成员依次回复，使用 @名称 指定成员").text_sm());
        for bot in bots.into_iter().filter(|bot| bot.config["kind"] != "group") {
            let id = bot.id;
            let name = bot.name;
            form = form.child(dynamic(move || {
                let selected = draft.with(|value| {
                    value["members"]
                        .as_array()
                        .is_some_and(|members| members.contains(&json!(id)))
                });
                let member_id = id.clone();
                view()
                    .flex_row()
                    .gap_2()
                    .py_2()
                    .label(format!("选择成员:{name}"))
                    .disabled(!online)
                    .on_press(move || {
                        draft.update(|value| {
                            let mut members =
                                value["members"].as_array().cloned().unwrap_or_default();
                            if members.contains(&json!(member_id)) {
                                members.retain(|member| member != &json!(member_id));
                            } else {
                                members.push(json!(member_id));
                            }
                            value["members"] = json!(members);
                        })
                    })
                    .child(text(if selected { "☑" } else { "☐" }))
                    .child(text(name.clone()).text_sm())
            }));
        }
    } else {
        form = form
            .child(dynamic(move || {
                native_menu(
                    draft.with(|value| {
                        format!(
                            "Agent · {} ▾",
                            value["backend"].as_str().unwrap_or("claude")
                        )
                    }),
                    "选择新 Bot Agent",
                    ["claude", "codex", "pi", "custom"]
                        .map(|id| MenuButtonItem::new(id, id).disabled(!online))
                        .to_vec(),
                    move |id| draft.update(|value| value["backend"] = json!(id)),
                )
            }))
            .child(draft_field("模型（留空使用默认）", draft, "model", false))
            .child(draft_field(
                "工作目录（留空使用独立目录）",
                draft,
                "cwd",
                false,
            ))
            .child(draft_field("自定义命令", draft, "command", false))
            .child(draft_field("分组", draft, "section", false))
            .child(native_menu(
                "权限策略 ▾",
                "选择新 Bot 权限",
                vec![
                    MenuButtonItem::new("ask", "操作前询问").disabled(!online),
                    MenuButtonItem::new("auto", "自动批准").disabled(!online),
                ],
                move |id| draft.update(|value| value["permission"] = json!(id)),
            ));
    }
    let save_runtime = runtime.clone();
    form = form.child(dynamic(move || {
        let enabled = online
            && draft.with(|value| {
                !value["name"].as_str().unwrap_or_default().trim().is_empty()
                    && (!group
                        || value["members"]
                            .as_array()
                            .is_some_and(|members| !members.is_empty()))
            });
        let runtime = save_runtime.clone();
        view()
            .label("保存 Bot 表单")
            .disabled(!enabled)
            .px_3()
            .py_2()
            .rounded(px(8.0))
            .bg(rgb(0xe2ebe4))
            .on_press(move || {
                if !enabled {
                    return;
                }
                let mut value = draft.get_untracked();
                for key in ["model", "command"] {
                    if value[key]
                        .as_str()
                        .is_some_and(|text| text.trim().is_empty())
                    {
                        value[key] = Value::Null;
                    }
                }
                runtime.api_action(
                    if editing { "updateBot" } else { "createBot" },
                    value,
                    if editing {
                        "保存群聊"
                    } else {
                        "创建 Bot"
                    },
                );
                notice.set(String::new());
            })
            .child(text(if editing { "保存群聊" } else { "创建" }).text_sm())
    }));
    if editing {
        form = form.child(
            view()
                .label("删除群聊")
                .disabled(!online)
                .on_press(move || {
                    if !online {
                        return;
                    }
                    let runtime = runtime.clone();
                    let id = draft.with_untracked(|value| {
                        value["id"].as_str().unwrap_or_default().to_owned()
                    });
                    spawn(async move {
                        if let Ok(result) = alert_dialog()
                            .title("删除群聊？")
                            .description("群聊记录会删除；成员 Bot 和它们的独立对话会保留。")
                            .cancel("cancel", "取消")
                            .destructive("delete", "删除")
                            .show()
                            .await
                            && result.action.as_deref() == Some("delete")
                        {
                            runtime.delete_bot(id);
                        }
                    });
                })
                .child(text("删除群聊").text_sm().text_color(rgb(0xb6493c))),
        );
    }
    scroll().flex_1().p_6().child(form)
}

pub fn model_controls(
    config: Value,
    raw: String,
    runtime: Runtime,
    online: bool,
    edit: impl Fn() + 'static,
) -> impl IntoElement {
    let catalog: Value = serde_json::from_str(&raw).unwrap_or_default();
    let matching = catalog["_backend"] == config["backend"]
        && catalog["_loginProfile"] == config["loginProfile"];
    let models = if matching {
        catalog["models"].as_array().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut items = vec![
        MenuButtonItem::new("refresh", "刷新此 Agent 的模型").disabled(!online),
        MenuButtonItem::new("default", "默认模型")
            .checked(config["model"].is_null())
            .disabled(!online),
    ];
    for model in &models {
        let id = model["id"].as_str().unwrap_or_default();
        items.push(
            MenuButtonItem::new(
                format!("model:{id}"),
                model["name"].as_str().unwrap_or(id).to_owned(),
            )
            .checked(config["model"] == id)
            .disabled(!online),
        );
    }
    if let Some(model) = models.iter().find(|model| {
        model["id"] == config["model"]
            || (config["model"].is_null() && model["id"] == catalog["currentModelId"])
    }) {
        for (index, option) in model["options"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let key = option["id"].as_str().unwrap_or_default();
            let choices = option["values"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|value| {
                    let id = value["id"].as_str().unwrap_or_default();
                    MenuButtonItem::new(
                        format!("option:{index}:{id}"),
                        value["name"].as_str().unwrap_or(id).to_owned(),
                    )
                    .checked(
                        config["modelOptions"][key] == id
                            || (config["modelOptions"][key].is_null() && option["default"] == id),
                    )
                    .disabled(!online)
                });
            items.push(MenuButtonItem::submenu(
                option["name"].as_str().unwrap_or(key).to_owned(),
                choices,
            ));
        }
    }
    items
        .push(MenuButtonItem::new("edit", "Agent / 自定义模型 / Thinking 设置…").disabled(!online));
    let label = format!(
        "{} · {} ▾",
        config["backend"].as_str().unwrap_or("Agent"),
        models
            .iter()
            .find(|model| model["id"] == config["model"]
                || (config["model"].is_null() && model["id"] == catalog["currentModelId"]))
            .and_then(|model| model["name"].as_str())
            .unwrap_or_else(|| config["model"].as_str().unwrap_or("默认模型"))
    );
    native_menu(label, "Agent 与模型设置", items, move |id| {
        if !online {
            return;
        }
        if id == "edit" {
            edit();
            return;
        }
        if id == "refresh" {
            runtime.load_page("agentModels", json!({"backend":config["backend"], "loginProfile":config["loginProfile"], "refresh":true}));
            return;
        }
        let mut patch = config.clone();
        if id == "default" || id.starts_with("model:") {
            patch["model"] = id
                .strip_prefix("model:")
                .map_or(Value::Null, |id| json!(id));
            patch["modelOptions"] = json!({});
        } else if let Some(option) = id.strip_prefix("option:") {
            let Some((index, value)) = option.split_once(':') else {
                return;
            };
            let Some(model) = models.iter().find(|model| {
                model["id"] == config["model"]
                    || (config["model"].is_null() && model["id"] == catalog["currentModelId"])
            }) else {
                return;
            };
            let Some(key) = index
                .parse::<usize>()
                .ok()
                .and_then(|index| model["options"][index]["id"].as_str())
            else {
                return;
            };
            if !patch["modelOptions"].is_object() {
                patch["modelOptions"] = json!({});
            }
            patch["modelOptions"][key] = json!(value);
        } else {
            return;
        }
        runtime.api_action("updateBot", patch, "更新模型设置");
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bot(name: &str, config: Value) -> BotSummary {
        BotSummary {
            id: name.into(),
            name: name.into(),
            backend: "claude".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config,
        }
    }
    #[test]
    fn failure_activity_is_not_a_running_job() {
        let mut failed = bot("Failed", json!({}));
        failed.status = "failed".into();
        failed.activity = "Couldn't start".into();
        assert!(!bot_working(&failed));
        assert!(filtered_bots(&[failed], "", "working").is_empty());
    }

    #[test]
    fn roster_respects_hidden_search_sections_and_pins() {
        let bots = vec![
            bot("Hidden", json!({"hidden":true})),
            bot("Normal", json!({"section":"Work"})),
            bot("Pinned", json!({"pinned":true})),
        ];
        assert_eq!(filtered_bots(&bots, "", "all")[0].name, "Pinned");
        assert_eq!(filtered_bots(&bots, "work", "all")[0].name, "Normal");
        assert_eq!(filtered_bots(&bots, "", "hidden")[0].name, "Hidden");
        assert!(filtered_bots(&bots, "", "groups").is_empty());
    }
}
