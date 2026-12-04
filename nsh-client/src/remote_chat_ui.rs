use crate::remote_chat::{Call, RemoteChat};
use codync_nshm::remote::runtime::{RemoteAction, RemoteOperation, RemoteRuntime};
use nsh_base::{input, text_view};
use nsh_core::prelude::*;
use serde_json::Value;

pub(crate) fn submit(runtime: &RemoteRuntime, state: Signal<RemoteChat>, call: Call) {
    let target = state.get_untracked();
    let transport = runtime.snapshot();
    let changing = transport.pending.values().any(|action| {
        matches!(
            action,
            RemoteAction::ConnectDirect
                | RemoteAction::ConnectRelay
                | RemoteAction::Disconnect
                | RemoteAction::SignOut
                | RemoteAction::ConfigureAccount
                | RemoteAction::RestoreAccount
        )
    });
    let mutation_blocked = match &call {
        Call::Send { bot, .. } => !target.can_send() || target.selected.as_deref() != Some(bot),
        Call::Stop { bot } => {
            !target.ready || target.needs_resync || target.selected.as_deref() != Some(bot)
        }
        _ => false,
    };
    if !target.connected
        || target.computer != transport.connected_computer
        || changing
        || transport.channel_needs_resync
        || transport.account_phase != codync_nshm::remote::runtime::AccountPhase::SignedIn
        || mutation_blocked
    {
        state.update(|s| {
            s.notice = "连接正在变化；未发送远程请求，请在目标电脑连接稳定后操作。".into()
        });
        return;
    }
    let operation = match call.rpc() {
        Some((method, body)) => RemoteOperation::ChannelCall {
            method: method.into(),
            body,
        },
        None => RemoteOperation::SubscribeEvents { since: 0 },
    };
    match runtime.submit(operation) {
        Ok(id) => state.update(|s| s.track(id, call)),
        Err(_) => state.update(|s| s.notice = "远程请求未入队；请等待当前操作完成。".into()),
    }
}

pub(crate) fn remote_view(
    state: Signal<RemoteChat>,
    draft: Signal<String>,
    runtime: RemoteRuntime,
) -> impl IntoElement {
    let bots_runtime = runtime.clone();
    let rows = each(
        move || state.with(|s| s.bots.values().cloned().collect::<Vec<_>>()),
        |bot: &Value| bot["id"].as_str().unwrap_or_default().to_owned(),
        move |bot, _| {
            let runtime = bots_runtime.clone();
            dynamic(move || {
                let bot = bot.get();
                let id = bot["id"].as_str().unwrap_or_default().to_owned();
                let name = bot["name"].as_str().unwrap_or("Bot").to_owned();
                let selected = state.with(|s| s.selected.as_deref() == Some(id.as_str()));
                view()
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .bg(if selected {
                        rgb(0xe3e5e5)
                    } else {
                        rgb(0xf5f6f6)
                    })
                    .role(nsh_core::element::AccessibilityRole::Button)
                    .label(format!("选择远程 Bot:{name}"))
                    .on_press({
                        let runtime = runtime.clone();
                        move || {
                            let mut s = state.get_untracked();
                            let call = s.select(&id);
                            draft.set(s.drafts.get(&id).cloned().unwrap_or_default());
                            state.set(s);
                            if let Some(call) = call {
                                submit(&runtime, state, call);
                            }
                        }
                    })
                    .child(text(name).text_sm())
                    .into_element()
            })
        },
    );
    let messages = each(
        move || state.with(RemoteChat::visible_entries),
        |entry: &Value| entry["id"].as_str().unwrap_or_default().to_owned(),
        move |entry, _| {
            dynamic(move || {
                let e = entry.get();
                let mine = e["kind"] == "user";
                let text_content = e["data"]["text"].as_str().unwrap_or_default().to_owned();
                view()
                    .flex_row()
                    .style_when(move || mine, |style| style.justify_end())
                    .child(
                        view()
                            .max_w(px(650.0))
                            .px_3()
                            .py_2()
                            .rounded(px(12.0))
                            .bg(if mine { rgb(0xe1e2e2) } else { rgb(0xf0f1f1) })
                            .child(text_view().markdown(text_content).selectable(true))
                            .child(
                                if e["data"]["attachments"]
                                    .as_array()
                                    .is_some_and(|a| !a.is_empty())
                                {
                                    text("此消息含附件；远程附件打开尚未接入")
                                        .text_xs()
                                        .into_element()
                                } else {
                                    view().into_element()
                                },
                            ),
                    )
                    .into_element()
            })
        },
    );
    let controls_runtime = runtime.clone();
    view().flex_1().min_h(px(0.0)).flex_row()
        .child(view().w(px(250.0)).p_3().gap_2().bg(rgb(0xf5f6f6))
            .child(text("远程对话").font_weight(FontWeight::SEMIBOLD))
            .child(dynamic(move||text(state.with(|s|if s.connected {format!("{} · {}",s.name,if s.ready{"已同步"}else{"正在同步"})}else{"未连接；请先在 Cloud / Relay 选择电脑".into()}))))
            .child(scroll().flex_1().child(view().gap_2().child(rows))))
        .child(view().flex_1().min_w(px(0.0)).p_4().gap_3()
            .child(dynamic(move||text(state.with(|s|s.selected.as_ref().and_then(|id|s.bots.get(id)).and_then(|b|b["name"].as_str()).unwrap_or("选择已验证电脑上的 Bot").to_owned())).font_weight(FontWeight::SEMIBOLD)))
            .child(scroll().flex_1().min_h(px(0.0)).label("远程消息列表").child(view().gap_2().child(messages)))
            .child(dynamic(move||text(state.with(|s|s.notice.clone())).text_xs()))
            .child(input().label("远程消息输入").value(draft).multiline(true).placeholder("发送到当前远程电脑…").min_h(px(44.0)).max_h(px(130.0))
                .on_change(move|value:&str|{draft.set(value.into());state.update(|s|{if let Some(id)=s.selected.clone(){s.drafts.insert(id,value.into());}});})
                .border_1().rounded(px(10.0)).px_3().py_2())
            .child(dynamic(move||{
                let s=state.get();let can=s.can_send();let send=controls_runtime.clone();let stop=controls_runtime.clone();let older=controls_runtime.clone();
                view().flex_row().gap_2()
                    .child(crate::guarded_action_button("发送远程消息","发送远程消息",can&&!draft.get().trim().is_empty(),"远程电脑未连接、同步尚未完成或消息正在提交。",move||{
                        let s = state.get_untracked();
                        if !s.can_send() { return; }
                        if let Some(bot) = s.selected {
                            let text = draft.get_untracked();
                            if !text.trim().is_empty() { submit(&send, state, Call::Send { bot, text }); }
                        }
                    }))
                    .child(crate::guarded_action_button("停止","停止远程 Bot",can,"远程电脑尚不可操作。",move||{if let Some(bot)=state.get_untracked().selected{submit(&stop,state,Call::Stop{bot});}}))
                    .child(crate::guarded_action_button("更早消息","加载远程更早历史",can,"请先连接并选择远程 Bot。",move||{
                        let s=state.get_untracked();if let Some(bot)=s.selected.clone(){let before=s.visible_entries().iter().filter_map(|e|e["seq"].as_i64()).min().unwrap_or(i64::MAX);submit(&older,state,Call::History{bot,before});}
                    })).into_element()
            }))
            .child(text("当前视图支持远程文字、历史与停止；不回退到本机 Host。真实手机互通需设备验收。").text_xs()))
}
