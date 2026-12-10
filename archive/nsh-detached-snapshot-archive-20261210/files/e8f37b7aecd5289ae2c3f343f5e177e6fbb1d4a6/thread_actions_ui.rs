use super::*;
use codync_nshm::thread_actions::{attention_allowed, drop_allowed, rename_allowed, task};
use codync_nshm::{Snapshot, ThreadSelection};
use thread_actions::{Actions, Operation};

fn submit(
    runtime: &Runtime,
    actions: Signal<Actions>,
    target: &ThreadSelection,
    operation: Operation,
) {
    actions.update(|actions| {
        if let Err(reason) = actions.submit(
            &runtime.snapshot(),
            target,
            operation,
            |method, body, label| runtime.try_tracked_api_action(method, body, label),
        ) {
            actions.report(target, reason);
        }
    });
}

pub fn render(
    runtime: Runtime,
    snapshot: Signal<Snapshot>,
    actions: Signal<Actions>,
    target: ThreadSelection,
) -> impl IntoElement {
    let current = snapshot.get();
    let editor = actions.with(|actions| actions.editor(&target));
    let rename_reason = rename_allowed(&current, &target).err();
    let drop_reason = drop_allowed(&current, &target).err();
    let rename_runtime = runtime.clone();
    let rename_target = target.clone();
    let drop_runtime = runtime.clone();
    let drop_target = target.clone();
    let drop_title = task(&current, &target)
        .and_then(|task| task["title"].as_str().map(str::to_owned))
        .unwrap_or_else(|| current.thread_title.clone());
    let refresh_runtime = runtime.clone();
    let review_target = target.clone();
    let review_snapshot = snapshot;
    let notice = editor.notice.clone();
    let mut panel = view().gap_2().child(
        view().flex_row().flex_wrap().gap_2()
            .child(guarded_action_button("重命名", "重命名当前工作线程", rename_reason.is_none() && !editor.blocked(), "此任务暂不能重命名，请核对 Host 能力、来源或待确认操作。", move || {
                actions.update(|actions| {
                    if let Err(reason) = actions.begin(&rename_runtime.snapshot(), &rename_target) { actions.report(&rename_target, reason.into()); }
                });
            }))
            .child(guarded_action_button("移出工作列表", "移出当前工作任务，保留聊天历史", drop_reason.is_none() && !editor.blocked(), "此任务暂不能移出，请先停止运行任务或核对待确认操作。", move || {
                let runtime = drop_runtime.clone();
                let target = drop_target.clone();
                let title = drop_title.clone();
                spawn(async move {
                    let result = alert_dialog().title("移出工作列表")
                        .description(format!("将“{title}”移出工作列表？聊天历史保留；排队工作将取消，Host 可能回收该任务的临时文件夹或 worktree。此操作不是删除 Bot。"))
                        .cancel("cancel", "取消").action("drop", "移出").show().await;
                    let confirmed = result.ok().is_some_and(|result| result.action.as_deref() == Some("drop"));
                    actions.update(|actions| {
                        if let Err(reason) = actions.confirm_drop(&runtime.snapshot(), &target, confirmed, |method, body, label| runtime.try_tracked_api_action(method, body, label)) { actions.report(&target, reason); }
                    });
                });
            }))
    );
    if let Some(reason) = rename_reason {
        panel = panel.child(
            text(reason)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        );
    }
    if let Some(reason) = drop_reason {
        panel = panel.child(
            text(reason)
                .text_xs()
                .text_color(move || theme().muted_foreground),
        );
    }
    if editor.open {
        let value_target = target.clone();
        let edit_target = target.clone();
        let save_target = target.clone();
        let cancel_target = target.clone();
        let save_runtime = runtime.clone();
        let value = computed(move || actions.with(|actions| actions.editor(&value_target).title));
        panel = panel.child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    input()
                        .label("工作线程名称")
                        .value(value)
                        .placeholder("最多 80 个字符")
                        .on_change(move |value: &str| {
                            actions.update(|actions| actions.edit(&edit_target, value.into()))
                        })
                        .flex_1(),
                )
                .child(guarded_action_button(
                    "保存名称",
                    "保存工作线程名称",
                    !editor.blocked() && rename_reason.is_none(),
                    "本次操作待确认或 Host 不支持，输入已保留。",
                    move || {
                        let title = actions.with(|actions| actions.editor(&save_target).title);
                        submit(
                            &save_runtime,
                            actions,
                            &save_target,
                            Operation::Rename(title),
                        );
                    },
                ))
                .child(action_button(
                    "取消",
                    "取消线程重命名",
                    move || actions.update(|actions| actions.cancel(&cancel_target)),
                )),
        );
    }
    if !notice.is_empty() {
        panel = panel.child(text(notice).text_sm());
    }
    if editor.unknown() {
        panel = panel.child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(action_button(
                    "刷新工作列表",
                    "只读刷新，核对未知操作",
                    move || {
                        refresh_runtime.load_page("threads", json!({}));
                        refresh_runtime.load_page("hello", json!({}));
                    },
                ))
                .child(action_button(
                    "核对当前结果",
                    "按当前任务状态核对，不重新发送",
                    move || {
                        actions.update(|actions| {
                            actions.review(&review_snapshot.get_untracked(), &review_target)
                        })
                    },
                )),
        );
    }
    panel
        .child(attention_panel(runtime, &current, target))
        .into_element()
}

fn attention_panel(
    runtime: Runtime,
    snapshot: &Snapshot,
    target: ThreadSelection,
) -> impl IntoElement {
    let attention = snapshot
        .task_attention
        .as_ref()
        .filter(|attention| attention.target == target);
    let needs_you = task(snapshot, &target).is_some_and(|task| task["status"] == "needsYou");
    if !needs_you && snapshot.thread_status != "needsYou" && attention.is_none() {
        return view().into_element();
    }
    let allowed = attention_allowed(snapshot, &target);
    let owner_name = snapshot
        .bots
        .iter()
        .find(|bot| bot.id == target.bot_id)
        .map(|bot| bot.name.as_str())
        .unwrap_or("所属 Bot 不可用");
    let load_runtime = runtime.clone();
    let load_target = target.clone();
    let loading = attention.is_some_and(|attention| attention.loading);
    let mut panel = view()
        .gap_2()
        .p_3()
        .rounded(px(8.0))
        .bg(rgb(0xf5f4f1))
        .label("当前工作任务的 Bot 聊天待办")
        .child(text(format!("Bot 聊天待办 · {owner_name}")).font_weight(FontWeight::MEDIUM))
        .child(text(format!("Bot: {} · Task: {}", target.bot_id, target.task_id)).text_xs())
        .child(guarded_action_button(
            if attention.is_some() {
                "刷新此任务待办"
            } else {
                "到 Bot 聊天处理"
            },
            "定位所属 Bot 的此任务待办卡",
            allowed.is_ok() && !loading,
            "当前任务不可处理或正在定位待办。",
            move || load_runtime.load_thread_attention(load_target.clone()),
        ));
    if let Err(reason) = allowed {
        return panel.child(text(reason).text_sm()).into_element();
    }
    let Some(attention) = attention else {
        return panel.child(text("将定位此任务的审批、选择或登录待办；保持当前线程与草稿。未加载时不会提交决定。").text_sm()).into_element();
    };
    panel = panel.child(text(attention.notice.clone()).text_sm());
    if loading {
        return panel.into_element();
    }
    let Some(card) = attention.card() else {
        return panel
            .child(text("此任务当前没有已定位的待办卡。请刷新待办或核对任务是否已处理。").text_sm())
            .into_element();
    };
    let awaiting = snapshot.task_attention_actions.contains_key(&card.id);
    if awaiting {
        panel = panel.child(
            text("此卡已有待确认决定；刷新只核对状态，不重发。确认终态前不能再次提交。").text_sm(),
        );
    }
    panel = panel.child(text(format!("待办 ID: {}", card.id)).text_xs());
    if !card.data["connectionRequest"].is_null() {
        return panel.child(text("此任务等待 Agent 登录。此入口尚不支持直接登录；请在所属 Bot 的登录设置完成登录后刷新，不会将登录请求当作工具审批。").text_sm()).into_element();
    }
    let title = card.data["title"]
        .as_str()
        .or_else(|| card.data["question"].as_str())
        .unwrap_or("此任务需要处理");
    panel = panel.child(text(title.to_owned()).font_weight(FontWeight::MEDIUM));
    if let Some(detail) = card.data["detail"]
        .as_str()
        .or_else(|| card.data["text"].as_str())
    {
        panel = panel.child(text(detail.to_owned()).text_sm());
    }
    let (method, choices) = if card.kind == "permission" {
        (
            "respondPermission",
            card.data["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|option| {
                    Some((
                        option["name"].as_str()?.to_owned(),
                        json!({"entryId":card.id,"optionId":option["optionId"].as_str()?}),
                    ))
                })
                .collect::<Vec<_>>(),
        )
    } else {
        (
            "respondDecision",
            card.data["choices"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|option| {
                    Some((
                        option.as_str()?.to_owned(),
                        json!({"entryId":card.id,"option":option}),
                    ))
                })
                .collect::<Vec<_>>(),
        )
    };
    if choices.is_empty() {
        return panel.child(text("此线程待办没有可提交的选项。官方协议不支持向线程卡自由输入：文字会进入 Bot 主聊天，不能作为该线程的回答。本入口未发送任何决定；请核对任务与最新卡片。").text_sm()).into_element();
    }
    let buttons = each(
        move || choices.clone(),
        |choice: &(String, Value)| choice.0.clone(),
        move |choice, _index| {
            let (label, body) = choice.get_untracked();
            let runtime = runtime.clone();
            let target = target.clone();
            guarded_action_button(
                label,
                "处理此任务的当前待办",
                !awaiting,
                "此待办的决定尚未确认，请刷新核对，勿重复提交。",
                move || {
                    let _ = runtime.respond_thread_attention(
                        target.clone(),
                        method.into(),
                        body.clone(),
                    );
                },
            )
        },
    );
    panel
        .child(view().flex_row().flex_wrap().gap_2().child(buttons))
        .into_element()
}
