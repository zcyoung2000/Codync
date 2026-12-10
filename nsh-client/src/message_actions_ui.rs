use super::*;
use codync_nshm::reaction_actions::Target;
use message_reactions::Actions;

fn apply(
    runtime: &Runtime,
    actions: Signal<Actions>,
    target: &Target,
    operation: &str,
    read_id: Option<u64>,
) {
    actions.update(|actions| {
        let snapshot = runtime.snapshot();
        let dispatch =
            |target, operation, generation| runtime.request_reaction(target, operation, generation);
        let result = match operation {
            "review-reactions" => actions.read(&snapshot, target, dispatch),
            "continue-reactions" => read_id
                .ok_or_else(|| "尚未完成本次核对。".into())
                .and_then(|read_id| actions.continue_current(&snapshot, target, read_id)),
            "cancel-reaction-review" => {
                actions.cancel_review(target, read_id);
                Ok(())
            }
            emoji => actions.submit(&snapshot, target, emoji, dispatch),
        };
        if let Err(reason) = result {
            actions.report(target, reason);
        }
    });
}

pub fn menu(
    message: Message,
    runtime: Runtime,
    reply: Option<chat_ui::ReplyState>,
    snapshot: Signal<codync_nshm::Snapshot>,
    actions: Signal<Actions>,
) -> impl IntoElement {
    let target = message_reactions::target(&message);
    let menu_target = target.clone();
    let reply_target = target.clone();
    let items = computed(move || {
        let current = snapshot.get();
        let state = actions.get();
        let allowed = state.can_toggle(&current, &menu_target).is_ok();
        let mut items = vec![
            MenuButtonItem::new("copy", "复制消息"),
            MenuButtonItem::new("reply", "回复").disabled(
                reply.is_none()
                    || current.selected_bot.as_deref() != Some(menu_target.bot_id.as_str())
                    || codync_nshm::reaction_actions::eligible(&current, &menu_target).is_err(),
            ),
            MenuButtonItem::submenu(
                "表情反应",
                ["👍", "❤️", "🎉", "👀"]
                    .map(|emoji| MenuButtonItem::new(emoji, emoji).disabled(!allowed)),
            ),
        ];
        if state.unknown(&menu_target) {
            items.push(
                MenuButtonItem::new("review-reactions", "核对 Host 当前反应")
                    .disabled(!state.can_read(&current, &menu_target)),
            );
            items.push(
                MenuButtonItem::new("continue-reactions", "以当前状态继续（原操作仍未确认）")
                    .disabled(!state.can_continue(&current, &menu_target)),
            );
            items.push(MenuButtonItem::new(
                "cancel-reaction-review",
                "取消此次核对",
            ));
        }
        (items, state.review_id(&menu_target))
    });
    dynamic(move || {
        let runtime = runtime.clone();
        let target = target.clone();
        let reply_target = reply_target.clone();
        let body = message.text.clone();
        let (items, read_id) = items.get();
        native_menu(
            "•••",
            format!("消息操作:{}", message.id),
            items,
            move |operation| match operation {
                "copy" => copy_text_to_clipboard(&body),
                "reply" => {
                    if let Some((quote, drafts)) = reply {
                        let mut value = quote.get_untracked();
                        drafts.update(|drafts| {
                            drafts.reply_to(&runtime.snapshot(), &reply_target, &mut value);
                        });
                        quote.set(value);
                    }
                }
                operation => apply(&runtime, actions, &target, operation, read_id),
            },
        )
    })
}

pub fn chips(
    message: &Message,
    runtime: Runtime,
    snapshot: Signal<codync_nshm::Snapshot>,
    actions: Signal<Actions>,
) -> impl IntoElement {
    let target = message_reactions::target(message);
    dynamic(move || {
        let current = snapshot.get();
        let state = actions.get();
        let reactions = state.reactions(&current, &target);
        let notice = state.notice(&target);
        if reactions.is_empty() && notice.is_empty() {
            return None;
        }
        let allowed = state.can_toggle(&current, &target).is_ok();
        let mut rows = view().flex_row().flex_wrap().gap_1();
        for emoji in &reactions {
            let runtime = runtime.clone();
            let target = target.clone();
            let emoji = emoji.clone();
            rows = rows.child(guarded_action_button(
                emoji.clone(),
                "切换表情反应",
                allowed,
                "该消息不可操作或反应仍待确认。",
                move || apply(&runtime, actions, &target, &emoji, None),
            ));
        }
        let mut panel = view().gap_1().child(rows);
        if !notice.is_empty() {
            panel = panel.child(
                text(format!(
                    "{notice} 本机已知反应（以核对为准）：{}",
                    if reactions.is_empty() {
                        "无".into()
                    } else {
                        reactions.join(" ")
                    },
                ))
                .label(format!("反应状态:{}", target.entry_id))
                .text_xs(),
            );
        }
        Some(panel.into_element())
    })
}
