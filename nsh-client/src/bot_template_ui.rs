use crate::{bot_template, chat_ui};
use codync_nshm::Runtime;
use nsh_base::{MenuButtonItem, input, theme};
use nsh_core::prelude::*;

fn button(
    label: &'static str,
    accessibility: &'static str,
    blocked: bool,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(nsh_core::element::AccessibilityRole::Button)
        .focusable(true)
        .label(accessibility)
        .disabled(blocked)
        .px_3()
        .py_2()
        .rounded(px(8.0))
        .bg(move || theme().secondary)
        .on_press(press)
        .child(text(label).text_sm())
}

pub fn chooser(
    runtime: Runtime,
    notice: Signal<String>,
    state: chat_ui::BotFormState,
) -> impl IntoElement {
    dynamic(move || {
        let selection = state.templates.get();
        let blocked =
            state.saving.get() || state.action_id.get().is_some() || state.unknown_create.get();
        if !selection.open {
            return button(
                "选择模板（可选）",
                "打开新 Bot 模板选择",
                blocked,
                move || {
                    if state.page.get_untracked() != "bot-form" {
                        return;
                    }
                    if let Err(reason) = bot_template::can_apply(
                        &state.draft.get_untracked(),
                        state.template_blocked(),
                    ) {
                        notice.set(reason.into());
                        return;
                    }
                    state.templates.update(|selection| selection.open = true);
                },
            )
            .into_element();
        }
        let snapshot = runtime.snapshot();
        let items = snapshot
            .bots
            .iter()
            .filter(|bot| bot_template::eligible(bot))
            .map(|bot| {
                MenuButtonItem::new(bot.id.clone(), format!("{} · {}", bot.name, bot.backend))
                    .disabled(blocked)
            })
            .collect::<Vec<_>>();
        let source_runtime = runtime.clone();
        let mut panel = view()
            .gap_2()
            .p_3()
            .border_1()
            .border_color(move || theme().border)
            .rounded(px(8.0))
            .child(
                text(
                    "模板只预填本机新建草稿，不会创建 Bot。名称始终保留；明确应用后替换其余配置。",
                )
                .text_sm(),
            )
            .child(if items.is_empty() {
                text("当前没有普通 Bot 模板来源；可以粘贴已有的模板 JSON。这里不是远程模板库。")
                    .text_xs()
                    .into_element()
            } else {
                chat_ui::native_menu(
                    "选择现有 Bot 的配置 ▾",
                    "选择新 Bot 模板来源",
                    items,
                    move |id| {
                        if state.page.get_untracked() != "bot-form" {
                            return;
                        }
                        let result = state.change_templates(|selection| {
                            selection.choose_bot(
                                &source_runtime.snapshot(),
                                id,
                                &state.draft.get_untracked(),
                                state.template_blocked(),
                            )
                        });
                        if let Err(reason) = result {
                            notice.set(reason);
                        }
                    },
                )
                .into_element()
            })
            .child(
                input()
                    .label("粘贴 Bot 模板 JSON")
                    .placeholder("粘贴官方导出的 JSON 配置…")
                    .multiline(true)
                    .min_h(px(72.0))
                    .value(move || {
                        state
                            .templates
                            .with(|selection| selection.json_text.clone())
                    })
                    .disabled(blocked)
                    .on_change(move |value: &str| {
                        state.templates.update(|selection| {
                            selection.changed();
                            selection.json_text = value.into();
                        })
                    }),
            )
            .child(button(
                "预览 JSON",
                "预览粘贴的 Bot 模板",
                blocked,
                move || {
                    if state.page.get_untracked() != "bot-form" {
                        return;
                    }
                    let result = state.change_templates(|selection| {
                        selection.stage_json(&state.draft.get_untracked(), state.template_blocked())
                    });
                    if let Err(reason) = result {
                        notice.set(reason);
                    }
                },
            ));
        if let Some(preview) = selection.preview {
            let backend = preview.settings["backend"].as_str().unwrap_or("");
            let encoded = serde_json::to_string_pretty(&preview.settings).unwrap_or_default();
            panel = panel
                .child(text(format!("预览：{}", preview.source)).text_sm().font_weight(FontWeight::SEMIBOLD))
                .child(text(bot_template::agent_notice(&snapshot, backend)).text_xs())
                .child(text("保留嵌套配置及未知的 Agent/模型/模式值；不会带入对话、任务、登录或运行身份。应用后仍须检查并单独点击创建。").text_xs())
                .child(scroll().max_h(px(190.0)).child(text(encoded).text_xs()))
                .child(button("应用模板到草稿（保留名称）", "确认应用 Bot 模板", blocked, move || {
                    if state.page.get_untracked() != "bot-form" { return; }
                    let result = state.change_templates(|selection| selection.apply(
                        preview.ticket, &state.draft.get_untracked(), state.template_blocked(),
                    ));
                    match result {
                        Ok(draft) => {
                            state.draft.set(draft);
                            notice.set("模板已应用到本地草稿，名称已保留；尚未创建或保存 Bot。".into());
                        }
                        Err(reason) => notice.set(reason),
                    }
                }));
        }
        panel
            .child(button(
                "取消模板选择",
                "取消模板并保留 Bot 草稿",
                false,
                move || {
                    state.templates.update(bot_template::Selection::cancel);
                },
            ))
            .into_element()
    })
}
