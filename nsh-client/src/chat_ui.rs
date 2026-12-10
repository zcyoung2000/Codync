use codync_nshm::{BotSummary, Runtime, SendOutcome, Snapshot, UploadFile};
use nsh_base::{MenuButtonItem, alert_dialog, input, menu_button, theme};
use nsh_core::prelude::*;
use serde_json::{Value, json};

pub type PendingSend = (u64, String, Vec<UploadFile>, bool, String);
pub type ChatDraft = (String, Vec<UploadFile>, Option<Value>);
pub type SavedDrafts = std::collections::BTreeMap<String, ChatDraft>;
pub type ReplyState = (Signal<Option<Value>>, Signal<SendDrafts>);

#[derive(Clone, Default, PartialEq)]
pub struct SendDrafts {
    revisions: std::collections::BTreeMap<String, u64>,
    submissions: std::collections::BTreeMap<u64, (String, u64, ChatDraft)>,
}

impl SendDrafts {
    pub fn cancel_reply(
        &mut self,
        snapshot: &Snapshot,
        owner: &str,
        quote: &mut Option<Value>,
    ) -> bool {
        if snapshot.selected_bot.as_deref() != Some(owner) {
            return false;
        }
        self.choose_reply(owner, quote, None);
        true
    }

    pub fn reply_to(
        &mut self,
        snapshot: &Snapshot,
        target: &codync_nshm::reaction_actions::Target,
        quote: &mut Option<Value>,
    ) -> bool {
        if snapshot.selected_bot.as_deref() != Some(target.bot_id.as_str()) {
            return false;
        }
        let Ok(message) = codync_nshm::reaction_actions::eligible(snapshot, target) else {
            return false;
        };
        self.choose_reply(&target.bot_id, quote, Some(json!({
            "id":message.id,
            "author":if message.kind == "user" { "user" } else { message.data["author"].as_str().unwrap_or(&message.bot_id) },
            "text":message.text.chars().take(500).collect::<String>(),
        })));
        true
    }

    pub fn choose_reply(&mut self, bot: &str, quote: &mut Option<Value>, next: Option<Value>) {
        self.edited(bot);
        *quote = next;
    }

    pub fn settle(
        &mut self,
        submitted: &PendingSend,
        succeeded: bool,
        selected: Option<&str>,
        visible: &mut ChatDraft,
        saved: &mut SavedDrafts,
    ) {
        let (request_id, _, _, _, bot) = submitted;
        let sent = self
            .submissions
            .get(request_id)
            .map(|binding| binding.2.clone());
        if !self.complete(*request_id, bot) || !succeeded {
            return;
        }
        let target = if selected == Some(bot.as_str()) {
            Some(visible)
        } else {
            saved.get_mut(bot)
        };
        if let Some(target) = target
            && sent.as_ref() == Some(target)
        {
            *target = ChatDraft::default();
        }
    }

    pub fn edited(&mut self, bot: &str) {
        let revision = self.revisions.entry(bot.to_owned()).or_default();
        *revision = revision.wrapping_add(1);
    }

    pub fn submitted(&mut self, id: u64, bot: &str, contents: ChatDraft) {
        self.submissions.insert(
            id,
            (
                bot.to_owned(),
                self.revisions.get(bot).copied().unwrap_or_default(),
                contents,
            ),
        );
    }

    pub fn complete(&mut self, id: u64, bot: &str) -> bool {
        self.submissions
            .remove(&id)
            .is_some_and(|(owner, revision, _)| {
                owner == bot && revision == self.revisions.get(bot).copied().unwrap_or_default()
            })
    }
}

#[cfg(test)]
#[path = "message_drafts_tests.rs"]
mod message_drafts_tests;

pub fn pending_send_blocks(
    pending: &[PendingSend],
    snapshot: &Snapshot,
    bot_id: Option<&str>,
    text: &str,
    files: &[UploadFile],
) -> bool {
    pending
        .iter()
        .any(|(id, submitted, uploads, is_thread, bot)| {
            if *is_thread || Some(bot.as_str()) != bot_id {
                return false;
            }
            match snapshot
                .send_receipts
                .get(id)
                .map(|receipt| receipt.outcome)
            {
                Some(SendOutcome::Unknown) => submitted.trim() == text.trim() && uploads == files,
                _ => true,
            }
        })
}

pub fn matches_unconfirmed_text(
    pending: &[PendingSend],
    snapshot: &Snapshot,
    bot_id: &str,
    text: &str,
) -> bool {
    pending.iter().any(|(id, submitted, _, is_thread, bot)| {
        !is_thread
            && bot == bot_id
            && submitted.trim() == text.trim()
            && snapshot.send_receipts.get(id).is_some_and(|receipt| {
                receipt.id == *id
                    && receipt.bot_id == bot_id
                    && receipt.outcome == SendOutcome::Unknown
            })
    })
}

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
    message_preview(&preview)
}

// Same first-line/block/bold/code rules as the official message-preview.ts.
pub fn message_preview(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .trim_start_matches(['#', '>', '-', '*', ' '])
        .replace("**", "")
        .replace('`', "")
}

pub fn mention_members(draft: &str, members: &[BotSummary]) -> Vec<BotSummary> {
    let Some(at) = draft.rfind('@') else {
        return vec![];
    };
    if at > 0 && !draft[..at].chars().last().is_some_and(char::is_whitespace) {
        return vec![];
    }
    let query = draft[at + 1..].to_lowercase();
    if query.starts_with(char::is_whitespace)
        || query.contains('\n')
        || query.chars().count() > 24
        || members
            .iter()
            .any(|member| query == format!("{} ", member.name.to_lowercase()))
    {
        return vec![];
    }
    members
        .iter()
        .filter(|member| member.name.to_lowercase().contains(&query))
        .cloned()
        .collect()
}

pub fn with_mention(draft: &str, name: &str) -> String {
    match draft.rfind('@') {
        Some(at) => format!("{}@{name} ", &draft[..at]),
        None => format!(
            "{}@{name} ",
            if draft.is_empty() {
                String::new()
            } else {
                format!("{} ", draft.trim_end())
            }
        ),
    }
}

// An HTTP send acknowledgement can arrive after the SSE "sent" update.
// Runtime keeps SSE entries in trace_messages; do not resurrect a queued button
// from that late acknowledgement. This is a UI projection, not a Host mutation.
pub fn reconcile_delivery(messages: &mut [codync_nshm::Message], trace: &[codync_nshm::Message]) {
    for message in messages {
        if message.kind == "user"
            && message.data["status"] == "queued"
            && trace.iter().any(|entry| {
                entry.id == message.id
                    && entry.bot_id == message.bot_id
                    && entry.kind == "user"
                    && entry.data["status"] == "sent"
            })
        {
            message.status = "sent".into();
            message.data["status"] = json!("sent");
        }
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
                && bot.config["deleted"] != true
                && bot.config["plain"] != true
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
    crate::bot_roster::sort(&mut result, false);
    result
}

pub fn draft_field(
    label: &'static str,
    draft: Signal<Value>,
    key: &'static str,
    multiline: bool,
    templates: Signal<crate::bot_template::Selection>,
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
                .on_change(move |text: &str| {
                    templates.update(crate::bot_template::Selection::changed);
                    draft.update(|value| value[key] = json!(text));
                })
                .min_h(px(if multiline { 70.0 } else { 32.0 }))
                .px_3()
                .py_2()
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(0xe4e3df)),
        )
}

pub fn fresh_bot() -> Value {
    json!({"name":"", "description":"", "backend":"claude", "cwd":"", "permission":"ask", "mode":"auto"})
}

pub fn discard_bot_form_draft(already_submitting: bool) -> Option<Value> {
    (!already_submitting).then(fresh_bot)
}

#[derive(Clone, Copy)]
pub struct BotFormState {
    pub draft: Signal<Value>,
    pub page: Signal<String>,
    pub saving: Signal<bool>,
    pub action_id: Signal<Option<u64>>,
    pub unknown_create: Signal<bool>,
    pub submitted_draft: Signal<Option<Value>>,
    pub templates: Signal<crate::bot_template::Selection>,
}

impl BotFormState {
    pub fn template_blocked(&self) -> bool {
        self.saving.get_untracked()
            || self.action_id.get_untracked().is_some()
            || self.unknown_create.get_untracked()
    }

    pub fn change_templates<R>(
        &self,
        change: impl FnOnce(&mut crate::bot_template::Selection) -> R,
    ) -> R {
        let mut selection = self.templates.get_untracked();
        let result = change(&mut selection);
        self.templates.set(selection);
        result
    }
}

fn submit_bot_form(runtime: Runtime, state: BotFormState, notice: Signal<String>, editing: bool) {
    let BotFormState {
        draft,
        saving,
        action_id,
        unknown_create,
        submitted_draft,
        templates,
        ..
    } = state;
    if saving.get_untracked() || !runtime.snapshot().online {
        return;
    }
    let original_draft = draft.get_untracked();
    templates.update(crate::bot_template::Selection::cancel);
    let mut value = original_draft.clone();
    for key in ["model", "command"] {
        if value[key]
            .as_str()
            .is_some_and(|text| text.trim().is_empty())
        {
            value[key] = Value::Null;
        }
    }
    saving.set(true);
    unknown_create.set(false);
    submitted_draft.set(Some(original_draft));
    let id = match runtime.try_tracked_api_action(
        if editing { "updateBot" } else { "createBot" },
        value,
        if editing {
            "保存群聊"
        } else {
            "创建 Bot"
        },
    ) {
        Ok(id) => id,
        Err(error) => {
            saving.set(false);
            submitted_draft.set(None);
            notice.set(error.message().to_owned());
            return;
        }
    };
    action_id.set(Some(id));
    notice.set(String::new());
}

pub fn bot_form(
    runtime: Runtime,
    online: bool,
    bots: Vec<BotSummary>,
    notice: Signal<String>,
    state: BotFormState,
) -> impl IntoElement {
    let BotFormState {
        draft,
        page,
        saving,
        action_id,
        unknown_create,
        submitted_draft,
        templates,
    } = state;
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
        .child(draft_field("名称", draft, "name", false, templates))
        .child(draft_field("指令", draft, "description", true, templates));
    if !group && !editing {
        form = form.child(crate::bot_template_ui::chooser(
            runtime.clone(),
            notice,
            state,
        ));
    }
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
                    move |id| {
                        templates.update(crate::bot_template::Selection::changed);
                        draft.update(|value| value["backend"] = json!(id));
                    },
                )
            }))
            .child(draft_field(
                "模型（留空使用默认）",
                draft,
                "model",
                false,
                templates,
            ))
            .child(draft_field(
                "工作目录（留空使用独立目录）",
                draft,
                "cwd",
                false,
                templates,
            ))
            .child(draft_field(
                "自定义命令",
                draft,
                "command",
                false,
                templates,
            ))
            .child(draft_field("分组", draft, "section", false, templates))
            .child(native_menu(
                "权限策略 ▾",
                "选择新 Bot 权限",
                vec![
                    MenuButtonItem::new("ask", "操作前询问").disabled(!online),
                    MenuButtonItem::new("auto", "自动批准").disabled(!online),
                ],
                move |id| {
                    templates.update(crate::bot_template::Selection::changed);
                    draft.update(|value| value["permission"] = json!(id));
                },
            ));
    }
    let save_runtime = runtime.clone();
    form = form.child(dynamic(move || {
        let enabled = online
            && !saving.get()
            && draft.with(|value| {
                !value["name"].as_str().unwrap_or_default().trim().is_empty()
                    && (!group
                        || value["members"]
                            .as_array()
                            .is_some_and(|members| !members.is_empty()))
            });
        let runtime = save_runtime.clone();
        let saving = saving;
        let action_id = action_id;
        let unknown_create = unknown_create;
        let submitted_draft = submitted_draft;
        let notice = notice;
        view()
            .label("保存 Bot 表单")
            .disabled(!enabled)
            .px_3()
            .py_2()
            .rounded(px(8.0))
            .bg(rgb(0xe2ebe4))
            .on_press(move || {
                if !enabled || saving.get_untracked() {
                    return;
                }
                if unknown_create.get_untracked() && !editing {
                    let runtime = runtime.clone();
                    let draft = draft;
                    let saving = saving;
                    let action_id = action_id;
                    let unknown_create = unknown_create;
                    let submitted_draft = submitted_draft;
                    let notice = notice;
                    spawn(async move {
                        if let Ok(result) = alert_dialog()
                            .title("请先核对 Bot 列表")
                            .description("上次创建请求的结果未知。只有确认列表中不存在该 Bot 后，才继续创建，避免重复。")
                            .cancel("cancel", "返回核对")
                            .destructive("retry", "确认不存在并重试")
                            .show()
                            .await
                            && result.action.as_deref() == Some("retry")
                        {
                            submit_bot_form(
                                runtime,
                                BotFormState {
                                    draft,
                                    page,
                                    saving,
                                    action_id,
                                    unknown_create,
                                    submitted_draft,
                                    templates,
                                },
                                notice,
                                editing,
                            );
                        }
                    });
                } else {
                    submit_bot_form(
                        runtime.clone(),
                        BotFormState {
                            draft,
                            page,
                            saving,
                            action_id,
                            unknown_create,
                            submitted_draft,
                            templates,
                        },
                        notice,
                        editing,
                    );
                }
            })
            .child(text(if editing { "保存群聊" } else { "创建" }).text_sm())
    }));
    form = form.child(dynamic(move || {
        let submitting = saving.get();
        view()
            .label("取消 Bot 表单")
            .disabled(submitting)
            .px_3()
            .py_2()
            .rounded(px(8.0))
            .on_press(move || {
                if let Some(discarded) = discard_bot_form_draft(saving.get_untracked()) {
                    templates.update(crate::bot_template::Selection::cancel);
                    draft.set(discarded);
                    action_id.set(None);
                    unknown_create.set(false);
                    submitted_draft.set(None);
                    notice.set(String::new());
                    page.set("chat".into());
                }
            })
            .child(text("取消").text_sm())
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
    #[test]
    fn delayed_delivery_cannot_clear_retyped_draft_or_another_bot() {
        let mut drafts = super::SendDrafts::default();
        drafts.edited("a");
        drafts.submitted(1, "a", super::ChatDraft::default());
        drafts.edited("a");
        drafts.edited("a");
        assert!(!drafts.complete(1, "a"));
        drafts.submitted(2, "a", super::ChatDraft::default());
        drafts.edited("b");
        assert!(drafts.complete(2, "a"));
        assert!(!drafts.complete(2, "a"));
        drafts.submitted(3, "b", super::ChatDraft::default());
        assert!(!drafts.complete(3, "a"));
    }
    #[test]
    fn unknown_delivery_blocks_original_but_preserves_new_input_and_other_bot() {
        use codync_nshm::{SendOutcome, SendReceipt, Snapshot};
        let pending = vec![(7, "submitted".to_owned(), vec![], false, "a".to_owned())];
        let mut snapshot = Snapshot::default();
        snapshot.send_receipts.insert(
            7,
            SendReceipt {
                id: 7,
                bot_id: "a".into(),
                nonce: "one-nonce".into(),
                entry_id: None,
                outcome: SendOutcome::Unknown,
            },
        );
        assert!(super::pending_send_blocks(
            &pending,
            &snapshot,
            Some("a"),
            " submitted ",
            &[]
        ));
        assert!(super::matches_unconfirmed_text(
            &pending,
            &snapshot,
            "a",
            "submitted"
        ));
        assert!(!super::matches_unconfirmed_text(
            &pending,
            &snapshot,
            "a",
            "new input"
        ));
        assert!(!super::matches_unconfirmed_text(
            &pending,
            &snapshot,
            "b",
            "submitted"
        ));
        assert!(!super::pending_send_blocks(
            &pending,
            &snapshot,
            Some("a"),
            "new input",
            &[]
        ));
        assert!(!super::pending_send_blocks(
            &pending,
            &snapshot,
            Some("b"),
            "submitted",
            &[]
        ));
        snapshot.send_receipts.get_mut(&7).unwrap().outcome = SendOutcome::Sending;
        assert!(super::pending_send_blocks(
            &pending,
            &snapshot,
            Some("a"),
            "new input",
            &[]
        ));
    }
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
    fn preview_matches_official_first_line_rules() {
        assert_eq!(
            message_preview("\n ## **640×400** `image`\nignored"),
            "640×400 image"
        );
        assert_eq!(
            message_preview("plain a_b and *italic*"),
            "plain a_b and *italic*"
        );
        assert_eq!(message_preview("\n\n"), "");
    }

    #[test]
    fn bot_form_cancel_only_discards_an_idle_local_draft() {
        assert_eq!(discard_bot_form_draft(true), None);
        let draft = discard_bot_form_draft(false).unwrap();
        assert_eq!(draft, fresh_bot());
        assert!(draft.get("id").is_none());
    }

    #[test]
    fn fresh_bot_form_draft_cannot_carry_an_unknown_create_id() {
        let draft = discard_bot_form_draft(false).unwrap();
        assert!(draft.get("id").is_none());
        assert_eq!(draft["permission"], "ask");
        assert_eq!(draft["mode"], "auto");
    }

    #[test]
    fn mentions_match_full_names_without_routing_on_the_client() {
        let members = vec![bot("Ann Smith", json!({})), bot("Ben", json!({}))];
        assert_eq!(mention_members("你好 @sm", &members)[0].name, "Ann Smith");
        assert_eq!(with_mention("你好 @sm", "Ann Smith"), "你好 @Ann Smith ");
        assert!(mention_members("mail@ann", &members).is_empty());
        assert!(mention_members("@Ann Smith ", &members).is_empty());
        assert!(mention_members("@ann\n", &members).is_empty());
        assert!(mention_members("@everyone", &members).is_empty());
        assert_eq!(mention_members("@", &members).len(), 2);
    }

    #[test]
    fn late_http_ack_cannot_requeue_an_sse_delivered_message() {
        use codync_nshm::Message;
        let queued = Message {
            id: "u".into(),
            bot_id: "b".into(),
            seq: 1,
            kind: "user".into(),
            text: "hello".into(),
            status: "queued".into(),
            data: json!({"status":"queued"}),
        };
        let mut sent = queued.clone();
        sent.status = "sent".into();
        sent.data["status"] = json!("sent");
        let mut messages = vec![queued.clone()];
        reconcile_delivery(&mut messages, &[sent]);
        assert_eq!(messages[0].data["status"], "sent");
        reconcile_delivery(&mut messages, std::slice::from_ref(&queued));
        assert_eq!(messages[0].data["status"], "sent");
        let mut still_queued = vec![queued];
        reconcile_delivery(&mut still_queued, &[]);
        assert_eq!(still_queued[0].data["status"], "queued");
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
    fn roster_uses_host_position_activity_and_stable_id_order() {
        let bots = vec![
            bot("late", json!({"section":"Work", "position":3})),
            bot("z", json!({"section":"Work", "position":0, "lastAt":9})),
            bot("a", json!({"section":"Work", "position":0, "lastAt":9})),
            bot("older", json!({"section":"Work", "position":0, "lastAt":1})),
            bot(
                "pin-last",
                json!({"pinned":true, "section":"A", "position":8}),
            ),
            bot(
                "pin-first",
                json!({"pinned":true, "section":"Z", "position":0}),
            ),
        ];
        assert_eq!(
            filtered_bots(&bots, "", "all")
                .iter()
                .map(|bot| bot.id.as_str())
                .collect::<Vec<_>>(),
            ["pin-first", "pin-last", "a", "z", "older", "late"]
        );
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
