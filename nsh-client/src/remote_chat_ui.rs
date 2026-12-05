use crate::remote_chat::{Call, RemoteChat};
use codync_nshm::remote::runtime::{AccountPhase, RemoteAction, RemoteOperation, RemoteRuntime};
use nsh_base::{MenuButtonItem, input, text_view};
use nsh_core::{
    element::ImageSrc,
    file_dialog::{OpenDialog, SaveDialog},
    prelude::*,
};
use serde_json::{Value, json};
pub(crate) type Dispatch = std::rc::Rc<dyn Fn(Call)>;
fn plain_view(value: String) -> nsh_base::text_view::TextViewElement {
    use nsh_base::text_view::{Block, Document, Inline};
    text_view()
        .document(Document::new(vec![Block::paragraph(vec![Inline::text(
            value,
        )])]))
        .selectable(true)
}
pub(crate) fn submit(runtime: &RemoteRuntime, state: Signal<RemoteChat>, call: Call) {
    let target = state.get_untracked();
    let transport = runtime.snapshot();
    let changing = transport.pending.values().any(|a| {
        matches!(
            a,
            RemoteAction::ConnectDirect
                | RemoteAction::ConnectRelay
                | RemoteAction::Disconnect
                | RemoteAction::SignOut
                | RemoteAction::ConfigureAccount
                | RemoteAction::RestoreAccount
        )
    });
    if !target.allows(&call)
        || target.computer != transport.connected_computer
        || changing
        || transport.channel_needs_resync
        || transport.account_phase != AccountPhase::SignedIn
    {
        state.update(|s| s.notice = "连接、目标或能力已变化；未提交远程操作。".into());
        return;
    }
    let operation = match call.rpc() {
        Some((method, body)) => RemoteOperation::ChannelCall {
            method: method.into(),
            body,
        },
        None if matches!(call, Call::Subscribe) => RemoteOperation::SubscribeEvents { since: 0 },
        None => {
            state.update(|s| s.notice = "附件分块状态失效，未提交请求。".into());
            return;
        }
    };
    match runtime.submit(operation) {
        Ok(id) => state.update(|s| s.track(id, call)),
        Err(_) => state.update(|s| {
            s.transfers.interrupt();
            s.notice = "远程操作未入队；附件不会自动重试。".into();
        }),
    }
}
pub(crate) fn flush(runtime: &RemoteRuntime, state: Signal<RemoteChat>) {
    let mut calls = Vec::new();
    state.update(|s| calls = s.take_outbox());
    for call in calls {
        submit(runtime, state, call);
    }
}
pub(crate) fn remote_view(
    state: Signal<RemoteChat>,
    draft: Signal<String>,
    runtime: RemoteRuntime,
) -> impl IntoElement {
    surface(
        state,
        draft,
        std::rc::Rc::new(move |call| submit(&runtime, state, call)),
    )
}
fn current_config(s: &RemoteChat) -> Value {
    s.selected
        .as_ref()
        .and_then(|id| s.bots.get(id))
        .cloned()
        .unwrap_or(Value::Null)
}
fn run_menu(
    state: Signal<RemoteChat>,
    dispatch: Dispatch,
    editing: Signal<Option<(u64, String)>>,
    model: Signal<String>,
    options: Signal<String>,
) -> AnyElement {
    let s = state.get();
    let epoch = s.epoch();
    let cfg = current_config(&s);
    let bot = s.selected.clone().unwrap_or_default();
    let active = s.available()
        && s.feature_contract()
        && !s.has_pending_key(&format!("patch:{bot}"))
        && cfg["kind"] != "group"
        && cfg["kind"] != "thread";
    let catalog = s.catalogs.get(&bot).cloned().unwrap_or(Value::Null);
    let mut items = vec![
        MenuButtonItem::new("refresh", "刷新 Agent 与模型能力").disabled(!active),
        MenuButtonItem::new("default", "默认模型")
            .disabled(!active)
            .checked(cfg["model"].is_null()),
    ];
    for m in catalog["models"].as_array().into_iter().flatten() {
        if let Some(id) = m["id"].as_str() {
            items.push(
                MenuButtonItem::new(
                    format!("model:{id}"),
                    m["name"].as_str().unwrap_or(id).to_owned(),
                )
                .disabled(!active)
                .checked(cfg["model"] == id),
            );
        }
    }
    let selected = catalog["models"]
        .as_array()
        .and_then(|ms| {
            ms.iter().find(|m| {
                m["id"] == cfg["model"]
                    || (cfg["model"].is_null() && m["id"] == catalog["currentModelId"])
            })
        })
        .cloned();
    if let Some(selected) = &selected {
        for (index, opt) in selected["options"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let mut choices = Vec::new();
            for val in opt["values"].as_array().into_iter().flatten() {
                if let Some(id) = val["id"].as_str() {
                    choices.push(
                        MenuButtonItem::new(
                            format!("option:{index}:{id}"),
                            val["name"].as_str().unwrap_or(id).to_owned(),
                        )
                        .checked(cfg["modelOptions"][opt["id"].as_str().unwrap_or_default()] == id)
                        .disabled(!active),
                    );
                }
            }
            items.push(MenuButtonItem::submenu(
                opt["name"].as_str().unwrap_or("模型选项").to_owned(),
                choices,
            ));
        }
    }
    let agents = s
        .backends
        .iter()
        .filter_map(|a| {
            a["id"].as_str().map(|id| {
                MenuButtonItem::new(
                    format!("agent:{id}"),
                    format!(
                        "{} · {} · {}",
                        a["name"].as_str().unwrap_or(id),
                        if a["installed"] == true {
                            "已安装"
                        } else {
                            "未安装"
                        },
                        match a["signedIn"].as_bool() {
                            Some(true) => "已登录",
                            Some(false) => "未登录",
                            None => "登录未知",
                        }
                    ),
                )
                .disabled(!active || a["installed"] != true)
                .checked(cfg["backend"] == id)
            })
        })
        .collect::<Vec<_>>();
    items.push(MenuButtonItem::submenu("Agent（Host 报告）", agents));
    items.push(MenuButtonItem::new("advanced", "模型 / Thinking 高级设置…").disabled(!active));
    let label = format!(
        "{} · {} ▾",
        cfg["backend"].as_str().unwrap_or("Agent"),
        cfg["model"].as_str().unwrap_or("默认模型")
    );
    crate::chat_ui::native_menu(label, "远程 Agent 与模型设置", items, move |id| {
        if !active {
            return;
        }
        if id == "refresh" {
            state.update(|s| {
                s.outbox.push_back(Call::Capabilities);
                s.request_models(&bot);
            });
            return;
        }
        if id == "advanced" {
            model.set(cfg["model"].as_str().unwrap_or_default().into());
            options.set(
                cfg["modelOptions"]
                    .as_object()
                    .map(|_| cfg["modelOptions"].to_string())
                    .unwrap_or_else(|| "{}".into()),
            );
            editing.set(Some((epoch, bot.clone())));
            return;
        }
        let mut patch = json!({"id":bot});
        if let Some(agent) = id.strip_prefix("agent:") {
            patch["backend"] = json!(agent);
            patch["model"] = Value::Null;
            patch["modelOptions"] = json!({});
            patch["loginProfile"] = Value::Null;
        } else if id == "default" || id.starts_with("model:") {
            patch["model"] = id.strip_prefix("model:").map_or(Value::Null, |v| json!(v));
            patch["modelOptions"] = json!({});
        } else if let Some((index, value)) =
            id.strip_prefix("option:").and_then(|s| s.split_once(':'))
        {
            let Some(key) = index.parse::<usize>().ok().and_then(|i| {
                selected
                    .as_ref()
                    .and_then(|m| m["options"][i]["id"].as_str())
            }) else {
                return;
            };
            patch["modelOptions"] = cfg["modelOptions"].clone();
            if !patch["modelOptions"].is_object() {
                patch["modelOptions"] = json!({});
            }
            patch["modelOptions"][key] = json!(value);
        } else {
            return;
        }
        dispatch(Call::Patch {
            bot: bot.clone(),
            patch,
        });
    })
    .into_element()
}
fn permission(e: Value, state: Signal<RemoteChat>, dispatch: Dispatch) -> AnyElement {
    let entry = e["id"].as_str().unwrap_or_default().to_owned();
    let bot = e["botId"].as_str().unwrap_or_default().to_owned();
    let s = state.get();
    let pending = s.permission_pending(&e) && s.available() && s.feature_contract();
    if e["data"]["status"] != "pending" {
        return view()
            .p_2()
            .child(
                text(format!(
                    "{} · {}",
                    e["data"]["title"].as_str().unwrap_or("远程审批"),
                    e["data"]["status"].as_str().unwrap_or("已结束")
                ))
                .text_xs(),
            )
            .into_element();
    }
    let mut card = view()
        .gap_2()
        .p_3()
        .rounded(px(9.0))
        .bg(rgb(0xf1eee6))
        .label(format!("远程审批卡:{entry}"))
        .child(
            text(
                e["data"]["title"]
                    .as_str()
                    .unwrap_or("远程工具审批")
                    .to_owned(),
            )
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(format!(
                "电脑：{} · 状态：{}",
                s.name,
                e["data"]["status"].as_str().unwrap_or("未知")
            ))
            .text_xs(),
        );
    if let Some(command) = e["data"]["command"].as_str() {
        card = card.child(plain_view(command.to_owned()));
    }
    let mut buttons = view().flex_row().flex_wrap().gap_2();
    for option in e["data"]["options"].as_array().into_iter().flatten() {
        if let Some(id) = option["optionId"].as_str() {
            let call = Call::Permission {
                bot: bot.clone(),
                entry: entry.clone(),
                option: id.into(),
            };
            let label = option["name"].as_str().unwrap_or(id).to_owned();
            let dispatch = dispatch.clone();
            let enabled = pending && s.allows(&call);
            buttons = buttons.child(crate::guarded_action_button(
                label,
                format!("远程审批:{entry}:{id}"),
                enabled,
                "审批已提交、卡片已结束或远程连接不可用。",
                move || dispatch(call.clone()),
            ));
        }
    }
    card.child(buttons).into_element()
}
fn file_card(
    bot: &str,
    file: &Value,
    state: Signal<RemoteChat>,
    shared_entry: Option<&str>,
) -> AnyElement {
    let id = file["id"].as_str().unwrap_or_default().to_owned();
    let name = file["name"].as_str().unwrap_or("附件").to_owned();
    let cache_id = shared_entry.map_or_else(|| id.clone(), |e| format!("shared:{e}:{id}"));
    let key = (bot.to_owned(), cache_id);
    let s = state.get();
    let kind = if shared_entry.is_some() {
        "Agent 文件"
    } else {
        "附件"
    };
    let incoming = s.transfers.incoming.get(&key).cloned();
    let mut card = view()
        .gap_2()
        .p_2()
        .rounded(px(8.0))
        .bg(rgb(0xe9eceb))
        .child(
            text(format!(
                "{} · {} bytes",
                name,
                file["size"].as_u64().unwrap_or(0)
            ))
            .text_xs(),
        );
    if let Some(data) = incoming {
        if let Some(entry) = shared_entry
            && data.expected.as_ref() != s.shared_file(bot, entry, &id).as_ref()
        {
            return card
                .child(text("Agent 文件元数据已变化；未预览/保存，请重新连接后核对。").text_xs())
                .into_element();
        }
        if data.failed {
            card = card.child(text("下载未完成；重连后可重新读取，不自动重试。"));
        } else if !data.complete {
            card = card.child(
                text(format!(
                    "加密下载：{} / {} bytes",
                    data.bytes.len(),
                    data.total.unwrap_or(0)
                ))
                .text_xs(),
            );
        } else {
            if let Some(url) = data.image_data_url() {
                let dim = imagesize::blob_size(&data.bytes).ok();
                let (w, h) = dim
                    .map(|d| {
                        let scale = (300.0_f32 / d.width as f32)
                            .min(180.0 / d.height as f32)
                            .min(1.0);
                        (d.width as f32 * scale, d.height as f32 * scale)
                    })
                    .unwrap_or((240.0, 160.0));
                card = card.child(
                    image(ImageSrc::from(url))
                        .w(px(w))
                        .h(px(h))
                        .label(format!("远程{kind}内联预览:{id}")),
                );
            } else if let Some(text) = data.text_preview() {
                card = card.child(plain_view(text).max_h(px(160.0)));
            } else {
                card = card.child(text("文件已接收；此格式不做内联预览。"));
            }
            if data.expected.is_some() {
                card = card.child(text("Agent 文件 SHA-256 已校验").text_xs());
            }
            let epoch = s.epoch();
            let bytes = data.bytes.clone();
            let save_name = data.name.clone();
            card = card.child(crate::action_button(
                "另存为…",
                format!("保存远程{kind}:{name}"),
                move || {
                    let bytes = bytes.clone();
                    let name = save_name.clone();
                    spawn(async move {
                        if let Ok(Some(path)) = pick_save_path(
                            SaveDialog::new().file_name(name).button_label("保存附件"),
                        )
                        .await
                        {
                            if state.get_untracked().epoch() != epoch {
                                return;
                            }
                            let result = std::fs::write(path, bytes.as_slice());
                            state.update(|s| {
                                s.notice = if result.is_ok() {
                                    "附件已保存到所选位置。"
                                } else {
                                    "附件保存失败；未更改连接。"
                                }
                                .into()
                            });
                        }
                    });
                },
            ));
        }
    } else {
        let bot = bot.to_owned();
        let download_name = name.clone();
        let epoch = s.epoch();
        let shared = shared_entry.map(str::to_owned);
        let enabled = s.available()
            && s.feature_contract()
            && shared
                .as_ref()
                .is_none_or(|e| s.shared_file(&bot, e, &id).is_some());
        card = card.child(crate::guarded_action_button(
            "预览 / 下载",
            format!("预览远程{kind}:{name}"),
            enabled,
            "先完成远程连接与同步；未知版本不猜测附件协议。",
            move || {
                state.update(|s| {
                    if s.epoch() != epoch {
                        return;
                    }
                    if let Some(entry) = &shared {
                        s.download_shared(&bot, entry, &id);
                    } else {
                        s.download(&bot, &id, &download_name);
                    }
                })
            },
        ));
    }
    card.into_element()
}
pub(crate) fn surface(
    state: Signal<RemoteChat>,
    draft: Signal<String>,
    dispatch: Dispatch,
) -> impl IntoElement {
    let editing = signal(None::<(u64, String)>);
    let quote_part = signal(String::new());
    let quote_key = signal(None::<(u64, String, String, String)>);
    effect(move || {
        let s = state.get();
        let key = s.selected.as_ref().and_then(|b| {
            s.replies
                .get(b)
                .map(|q| (s.epoch(), b.clone(), q.id.clone(), q.generation.clone()))
        });
        if quote_key.get_untracked() != key {
            quote_key.set(key);
            quote_part.set(
                s.selected
                    .as_ref()
                    .and_then(|b| s.replies.get(b))
                    .and_then(|q| q.part.clone())
                    .unwrap_or_default(),
            );
        }
    });
    let message_scroll = element_ref();
    let follow = signal(true);
    let tail = signal((None::<String>, 0_i64));
    effect(move || {
        let s = state.get();
        let key = (
            s.selected.clone(),
            s.visible_entries()
                .iter()
                .filter_map(|e| e["seq"].as_i64())
                .max()
                .unwrap_or(0),
        );
        if tail.get_untracked() != key {
            tail.set(key);
            if follow.get_untracked() {
                message_scroll.scroll_to_end(false);
            }
        }
    });
    let model = signal(String::new());
    let options = signal("{}".to_owned());
    let editor_epoch = signal(state.with_untracked(|s| s.epoch()));
    effect(move || {
        let epoch = state.with(|s| s.epoch());
        if editor_epoch.get_untracked() != epoch {
            editor_epoch.set(epoch);
            editing.set(None);
            model.set(String::new());
            options.set("{}".into());
        }
    });
    let menu_dispatch = dispatch.clone();
    let message_dispatch = dispatch.clone();
    let bot_dispatch = dispatch.clone();
    let rows = each(
        move || state.with(|s| s.bots.values().cloned().collect::<Vec<_>>()),
        |b: &Value| b["id"].as_str().unwrap_or_default().to_owned(),
        move |bot, _| {
            let dispatch = bot_dispatch.clone();
            dynamic(move || {
                let b = bot.get();
                let id = b["id"].as_str().unwrap_or_default().to_owned();
                let name = b["name"].as_str().unwrap_or("Bot").to_owned();
                let selected = state.with(|s| s.selected.as_deref() == Some(id.as_str()));
                let dispatch = dispatch.clone();
                view()
                    .p_2()
                    .rounded(px(7.0))
                    .bg(if selected {
                        rgb(0xe3e5e5)
                    } else {
                        rgb(0xf5f6f6)
                    })
                    .role(nsh_core::element::AccessibilityRole::Button)
                    .label(format!("选择远程 Bot:{name}"))
                    .on_press(move || {
                        let mut s = state.get_untracked();
                        let call = s.select(&id);
                        draft.set(s.drafts.get(&id).cloned().unwrap_or_default());
                        editing.set(None);
                        model.set(String::new());
                        options.set("{}".into());
                        follow.set(true);
                        state.set(s);
                        if let Some(c) = call {
                            dispatch(c);
                        }
                    })
                    .child(text(name).text_sm())
                    .into_element()
            })
        },
    );
    let messages = each(
        move || state.with(RemoteChat::visible_entries),
        |e: &Value| e["id"].as_str().unwrap_or_default().to_owned(),
        move |entry, _| {
            let dispatch = message_dispatch.clone();
            dynamic(move || {
                let e = entry.get();
                if e["kind"] == "permission" {
                    return permission(e, state, dispatch.clone());
                }
                let mine = e["kind"] == "user";
                let mut bubble = view()
                    .max_w(px(650.0))
                    .p_3()
                    .rounded(px(10.0))
                    .bg(if mine { rgb(0xe1e2e2) } else { rgb(0xf0f1f1) })
                    .child(crate::remote_conversation_ui::quote_row(&e))
                    .child(
                        text_view()
                            .markdown(e["data"]["text"].as_str().unwrap_or_default().to_owned())
                            .selectable(true),
                    );
                for file in e["data"]["attachments"].as_array().into_iter().flatten() {
                    bubble = bubble.child(file_card(
                        e["botId"].as_str().unwrap_or_default(),
                        file,
                        state,
                        None,
                    ));
                }
                for file in e["data"]["files"].as_array().into_iter().flatten() {
                    bubble = bubble.child(file_card(
                        e["botId"].as_str().unwrap_or_default(),
                        file,
                        state,
                        e["id"].as_str(),
                    ));
                }
                bubble = bubble.child(crate::remote_conversation_ui::actions(
                    &e,
                    state,
                    dispatch.clone(),
                ));
                view()
                    .flex_row()
                    .style_when(move || mine, |s| s.justify_end())
                    .child(bubble)
                    .into_element()
            })
        },
    );
    let send_dispatch = dispatch.clone();
    let stop_dispatch = dispatch.clone();
    let older_dispatch = dispatch.clone();
    let queue_dispatch = dispatch;
    view().flex_1().min_h(px(0.0)).flex_row()
 .child(view().w(px(220.0)).p_3().gap_2().bg(rgb(0xf5f6f6))
 .child(text("远程对话").font_weight(FontWeight::SEMIBOLD))
 .child(dynamic(move||text(state.with(|s|if s.connected{format!("{} · {}",s.name,if s.ready{"已同步"}else{"正在同步"})}else{"未连接；请先在 Cloud / Relay 选择电脑".into()})).text_sm()))
 .child(dynamic(move||text(state.with(|s|format!("Host {} · {}",s.host_version,if s.feature_contract(){"已核对消息/文件/审批协议"}else{"扩展能力未验证，已禁用"}))).text_xs()))
 .child(scroll().flex_1().child(view().gap_2().child(rows))))
 .child(view().flex_1().min_w(px(0.0)).min_h(px(0.0)).p_4().gap_2()
 .child(dynamic(move||text(current_config(&state.get())["name"].as_str().unwrap_or("选择已验证电脑上的 Bot").to_owned()).font_weight(FontWeight::SEMIBOLD)))
 .child(dynamic(move||run_menu(state,menu_dispatch.clone(),editing,model,options)))
 .child(view().gap_2().p_2().rounded(px(8.0)).border_1().style_when(move||{let s=state.get();editing.get().is_none()||editing.get()!=s.selected.clone().map(|b|(s.epoch(),b))},|s|s.hidden())
 .child(text("Host 未提供候选值时可填写自定义 ID/选项；Agent 是否接受以实际回报为准。").text_xs())
 .child(input().label("远程模型 ID").value(model).on_change(move|v:&str|model.set(v.into())).placeholder("留空使用默认模型"))
 .child(input().label("远程 Thinking 选项 JSON").value(options).on_change(move|v:&str|options.set(v.into())).multiline(true).placeholder("模型选项 JSON 对象"))
 .child(dynamic(move||text(state.with(|s|s.controls_patch(&model.get(),&options.get()).err().unwrap_or("").to_owned())).text_xs()))
 .child(dynamic({let dispatch=stop_dispatch.clone();move||{let dispatch=dispatch.clone();let s=state.get();let can=editing.get()==s.selected.clone().map(|b|(s.epoch(),b))&&s.controls_patch(&model.get(),&options.get()).ok().is_some_and(|c|s.allows(&c));view().flex_row().gap_2().child(crate::guarded_action_button("应用运行设置","应用远程运行设置",can,"运行设置未就绪、JSON 无效或操作正在提交。",move||{let s=state.get_untracked();if editing.get_untracked()!=s.selected.clone().map(|b|(s.epoch(),b)){return;}match s.controls_patch(&model.get_untracked(),&options.get_untracked()){Ok(c)=>dispatch(c),Err(e)=>state.update(|s|s.notice=e.into())}})).child(crate::action_button("收起","收起远程运行设置",move||editing.set(None))).into_element()}}))
 )
 .child(scroll().flex_1().min_h(px(0.0)).label("远程消息列表").element_ref(&message_scroll).on_scroll(move|e:&nsh_core::element::ScrollEvent|follow.set(e.content_size.height.0-e.size.height.0-e.offset.y.0<72.0)).child(view().gap_2().child(messages)))
 .child(dynamic(move||text(state.with(|s|s.notice.clone())).text_xs()))
 .child(dynamic(move||crate::remote_conversation_ui::queue(state,queue_dispatch.clone())))
 .child(crate::remote_conversation_ui::composer(state,quote_part,quote_key))
 .child(dynamic(move||{let s=state.get();let bot=s.selected.clone().unwrap_or_default();let mut row=view().flex_row().flex_wrap().gap_2();for f in s.transfers.outgoing.get(&bot).into_iter().flatten(){let id=f.id.clone();let b=bot.clone();let id_retry=id.clone();let retry_bot=b.clone();row=row.child(view().gap_1().p_2().border_1().rounded(px(7.0)).child(text(format!("{} · {}",f.name,if f.uncertain{"未确认，需要重新上传".into()}else if f.complete{"上传完成".into()}else{format!("{} / {} bytes",f.confirmed,f.bytes.len())})).text_xs()).child(crate::action_button("移除",format!("移除远程附件:{}",f.name),move||state.update(|s|s.remove_file(&b,&id)))).child(crate::guarded_action_button("重新上传",format!("重新上传远程附件:{}",f.name),s.available()&&s.feature_contract()&&f.uncertain,"仅对已中断文件显式重新上传。",move||state.update(|s|s.retry_file(&retry_bot,&id_retry)))));}row.into_element()}))
 .child(input().label("远程消息输入").value(draft).multiline(true).placeholder("发送到当前远程电脑…").min_h(px(44.0)).max_h(px(100.0)).border_1().rounded(px(9.0)).px_3().py_2().on_change(move|v:&str|{draft.set(v.into());state.update(|s|{if let Some(id)=s.selected.clone(){s.drafts.insert(id,v.into());}});}))
 .child(dynamic(move||{let s=state.get();let send=send_dispatch.clone();let stop=stop_dispatch.clone();let older=older_dispatch.clone();let can_send=s.selected.as_ref().and_then(|b|s.prepare_send(b,draft.get())).is_some();let files=s.available()&&s.feature_contract()&&s.selected.is_some();view().flex_row().gap_2()
 .child(crate::guarded_action_button("添加附件…","添加远程附件",files,"连接和同步完成后可选附件；每个文件上限 20 MiB。",move||{let original=state.get_untracked();let epoch=original.epoch();let bot=original.selected.clone();spawn(async move{if let Ok(Some(paths))=pick_paths(OpenDialog::files().multiple(true).button_label("添加远程附件")).await{if state.get_untracked().epoch()!=epoch{return;}
 if let Some(bot)=bot{for path in paths{match crate::remote_transfer::Outgoing::from_path(&path){Ok(f)=>state.update(|s|{s.add_file(&bot,f);}),Err(e)=>state.update(|s|s.notice=e.into())}}}}});}))
 .child(crate::guarded_action_button("发送远程消息","发送远程消息",can_send,"草稿为空、尚未连接、附件未确认或消息正在提交。",move||{let s=state.get_untracked();if let Some(c)=s.selected.as_ref().and_then(|b|s.prepare_send(b,draft.get_untracked())){follow.set(true);send(c);}}))
 .child(crate::guarded_action_button("停止","停止远程 Bot",s.selected.as_ref().is_some_and(|bot|s.allows(&Call::Stop{bot:bot.clone()})),"先连接并选择远程 Bot。",move||{if let Some(bot)=state.get_untracked().selected{stop(Call::Stop{bot});}}))
 .child(crate::guarded_action_button("更早消息","加载远程更早历史",s.selected.as_ref().is_some_and(|bot|s.available()&&s.history_before(bot).is_some()&&!s.has_pending_key(&format!("history:{bot}"))),"历史已读完、正在加载或连接不可用。",move||{let s=state.get_untracked();if let Some(bot)=s.selected.clone(){let Some(before)=s.history_before(&bot)else{return;};older(Call::History{bot,before});}})).into_element()}))
 .child(text("断线保留只读记录；重连需重新选择引用。文件、反应和队列操作不会自动重试。").text_xs()))
}
