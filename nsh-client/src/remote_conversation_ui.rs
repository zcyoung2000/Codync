use crate::{
    remote_chat::{Call, RemoteChat},
    remote_chat_ui::Dispatch,
    remote_conversation::{self, REACTIONS},
};
use nsh_base::{MenuButtonItem, input};
use nsh_core::prelude::*;
use serde_json::Value;

pub(crate) fn actions(e: &Value, state: Signal<RemoteChat>, dispatch: Dispatch) -> AnyElement {
    if !remote_conversation::message(e) {
        return view().into_element();
    }
    let s = state.get();
    let epoch = s.epoch();
    let bot = e["botId"].as_str().unwrap_or_default().to_owned();
    let entry = e["id"].as_str().unwrap_or_default().to_owned();
    let active = s.available() && s.feature_contract() && s.selected.as_deref() == Some(&bot);
    let mut items = vec![MenuButtonItem::new("reply", "回复").disabled(!active)];
    for emoji in REACTIONS {
        let c = Call::React {
            bot: bot.clone(),
            entry: entry.clone(),
            emoji: (*emoji).into(),
        };
        items.push(
            MenuButtonItem::new(format!("react:{emoji}"), format!("反应 {emoji}"))
                .disabled(!s.allows(&c))
                .checked(
                    e["data"]["reactions"]
                        .as_array()
                        .is_some_and(|r| r.iter().any(|v| v == emoji)),
                ),
        );
    }
    let label = format!(
        "远程消息操作:{}",
        remote_conversation::preview(e)
            .chars()
            .take(60)
            .collect::<String>()
    );
    let mut row = view().flex_row().flex_wrap().gap_1();
    for emoji in e["data"]["reactions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let c = Call::React {
            bot: bot.clone(),
            entry: entry.clone(),
            emoji: emoji.into(),
        };
        let d = dispatch.clone();
        row = row.child(crate::guarded_action_button(
            format!("{emoji} · 我"),
            format!("移除远程反应:{entry}:{emoji}"),
            s.allows(&c),
            "反应正在提交或连接不可用。",
            move || {
                if state.with_untracked(|s| s.epoch()) == epoch {
                    d(c.clone());
                }
            },
        ));
    }
    for r in e["data"]["botReactions"].as_array().into_iter().flatten() {
        let name = r["bot"]
            .as_str()
            .and_then(|b| s.bots.get(b))
            .and_then(|b| b["name"].as_str())
            .unwrap_or("Agent");
        row = row.child(
            text(format!(
                "{} · {}",
                r["emoji"].as_str().unwrap_or_default(),
                name
            ))
            .text_xs(),
        );
    }
    row.child(crate::chat_ui::native_menu("⋯", label, items, move |id| {
        if state.with_untracked(|s| s.epoch()) != epoch {
            return;
        }
        if id == "reply" {
            state.update(|s| {
                s.quote(&bot, &entry, None);
            });
        } else if let Some(emoji) = id.strip_prefix("react:") {
            dispatch(Call::React {
                bot: bot.clone(),
                entry: entry.clone(),
                emoji: emoji.into(),
            });
        }
    }))
    .into_element()
}
pub(crate) fn quote_row(e: &Value) -> AnyElement {
    let q = &e["data"]["replyTo"];
    if !q.is_object() {
        return view().into_element();
    }
    view()
        .p_2()
        .border_1()
        .rounded(px(5.0))
        .child(
            text(format!(
                "{}：{}",
                if q["part"] == true {
                    "引用选段"
                } else {
                    "回复引用"
                },
                q["text"].as_str().unwrap_or_default()
            ))
            .text_xs(),
        )
        .into_element()
}
pub(crate) type QuoteKey = Option<(u64, String, String, String)>;
// Keep the native input mounted: rebuilding it per character can lose focus and truncate an excerpt.
pub(crate) fn composer(
    state: Signal<RemoteChat>,
    part: Signal<String>,
    key: Signal<QuoteKey>,
) -> AnyElement {
    view()
        .gap_1()
        .p_2()
        .border_1()
        .rounded(px(6.0))
        .label("远程引用预览")
        .style_when(
            move || {
                state.with(|s| {
                    s.selected
                        .as_ref()
                        .is_none_or(|b| !s.replies.contains_key(b))
                })
            },
            |s| s.hidden(),
        )
        .child(dynamic(move || {
            let s = state.get();
            let preview = s
                .selected
                .as_ref()
                .and_then(|b| s.replies.get(b))
                .and_then(|q| s.entries.get(&q.id))
                .map(remote_conversation::preview)
                .unwrap_or_default();
            text(format!("回复：{preview}")).text_xs()
        }))
        .child(
            input()
                .value(part)
                .label("远程引用选段")
                .placeholder("可选：填写要引用的选段；留空引用全文（最多 4000 字节）")
                .on_change(move |v: &str| {
                    state.update(|s| {
                        let Some(bot) = s.selected.clone() else {
                            return;
                        };
                        let epoch = s.epoch();
                        if let Some(q) = s.replies.get_mut(&bot)
                            && key.get_untracked()
                                == Some((epoch, bot, q.id.clone(), q.generation.clone()))
                        {
                            part.set(v.into());
                            q.part = if v.trim().is_empty() {
                                None
                            } else {
                                Some(v.into())
                            };
                        }
                    });
                }),
        )
        .child(dynamic(move || {
            let s = state.get();
            let valid = s
                .selected
                .as_ref()
                .and_then(|b| s.replies.get(b).map(|q| s.reply_valid(b, q)))
                .unwrap_or(false);
            text(if valid {
                "Host 将校验消息归属并生成最终引用。"
            } else {
                "引用消息不可用或选段超过 4000 字节；请修正或取消后发送。"
            })
            .text_xs()
        }))
        .child(crate::action_button(
            "取消引用",
            "取消远程引用",
            move || {
                state.update(|s| {
                    if let Some(b) = &s.selected {
                        s.replies.remove(b);
                    }
                })
            },
        ))
        .into_element()
}
pub(crate) fn queue(state: Signal<RemoteChat>, dispatch: Dispatch) -> AnyElement {
    let s = state.get();
    let epoch = s.epoch();
    let mut tray = view().gap_1().max_h(px(150.0));
    let rows = s.queued_entries();
    if rows.is_empty() {
        return tray.into_element();
    }
    tray = tray.child(text(format!("待处理消息 · {}", rows.len())).text_xs());
    let mut list = view().gap_1();
    for e in rows {
        let bot = e["botId"].as_str().unwrap_or_default().to_owned();
        let entry = e["id"].as_str().unwrap_or_default().to_owned();
        let title = remote_conversation::preview(&e);
        let mut row = view()
            .flex_row()
            .gap_2()
            .p_2()
            .rounded(px(6.0))
            .bg(rgb(0xf1f2ef))
            .child(text(title.clone()).text_xs().flex_1());
        for (now, label) in [(true, "立即处理"), (false, "撤回排队")] {
            let call = Call::Queue {
                bot: bot.clone(),
                entry: entry.clone(),
                now,
            };
            let d = dispatch.clone();
            let enabled = s.allows(&call);
            row = row.child(crate::guarded_action_button(
                label,
                format!("{label}:{title}"),
                enabled,
                "仅对当前普通 Bot 的真实待处理条目操作；提交后等待 Host 更新。",
                move || {
                    if state.with_untracked(|s| s.epoch()) == epoch {
                        d(call.clone());
                    }
                },
            ));
        }
        list = list.child(row);
    }
    tray.child(scroll().max_h(px(120.0)).child(list))
        .into_element()
}
