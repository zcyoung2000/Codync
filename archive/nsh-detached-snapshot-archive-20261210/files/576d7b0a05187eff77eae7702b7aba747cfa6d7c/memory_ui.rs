use crate::memory_model::{
    Context, Dream, FileDetail, Layer, ReadRequest, ReadResult, Section, State,
};
use crate::{memory_info, memory_settings};
use codync_nshm::Snapshot;
use nsh_base::{
    text_view::{Block, Document, Inline},
    theme,
};
use nsh_core::prelude::*;
use std::rc::Rc;

pub(crate) type Dispatch = Rc<dyn Fn(ReadRequest) -> Result<(), String>>;

pub(crate) fn reconcile(
    state: Signal<State>,
    snapshot: &Snapshot,
    active: bool,
    dispatch: &Dispatch,
) {
    let context = snapshot.selected_bot.as_ref().and_then(|id| {
        snapshot
            .bots
            .iter()
            .find(|bot| &bot.id == id)
            .map(|bot| Context {
                bot_id: bot.id.clone(),
                backend: bot.backend.clone(),
                project_folder: bot.config["cwd"].as_str().unwrap_or_default().into(),
                shared_enabled: bot.config["sharedMemory"].as_bool(),
                harness_enabled: bot.config["harnessMemory"].as_bool(),
                harness_shared: bot.config["harnessMemoryShared"] == true,
                supported: bot.backend != "group"
                    && bot.config["kind"] != "group"
                    && bot.config["kind"] != "thread",
                memory_rev: bot.config["memoryRev"].as_u64(),
            })
    });
    let previous = state.get_untracked();
    let mut next = previous.clone();
    let request = next.observe(context, snapshot.online, active);
    if next != previous {
        state.set(next);
    }
    send(state, dispatch, request);
}

pub(crate) fn receive(state: Signal<State>, result: ReadResult) {
    let mut next = state.get_untracked();
    if next.apply(result) {
        state.set(next);
    }
}

fn send(state: Signal<State>, dispatch: &Dispatch, request: Option<ReadRequest>) {
    if let Some(request) = request
        && let Err(error) = dispatch(request.clone())
    {
        receive(
            state,
            ReadResult {
                request,
                answer: Err(error),
            },
        );
    }
}

fn intent(
    state: Signal<State>,
    dispatch: &Dispatch,
    action: impl FnOnce(&mut State) -> Option<ReadRequest>,
) {
    let mut next = state.get_untracked();
    let request = action(&mut next);
    state.set(next);
    send(state, dispatch, request);
}

pub(crate) fn panel(
    state: Signal<State>,
    dispatch: Dispatch,
    controls: memory_settings::Controls,
) -> impl IntoElement {
    dynamic(move || {
        let model = state.get();
        let mut panel = view().gap_3().label("Memory 详情与设置");
        let Some(context) = &model.context else {
            return panel
                .child(muted("请先选择一个 Bot。".into()))
                .into_element();
        };
        if !context.supported {
            return panel
                .child(muted(
                    "群聊或线程没有独立的 Memory，请选择所属 Bot。".into(),
                ))
                .into_element();
        }
        if !model.online {
            return panel
                .child(muted("Host 离线；连接后重新读取 Memory。".into()))
                .into_element();
        }
        let refresh_dispatch = dispatch.clone();
        panel = panel
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(text("Memory").text_sm().font_weight(FontWeight::SEMIBOLD))
                    .child(crate::guarded_action_button(
                        "刷新",
                        "刷新当前 Bot Memory",
                        model.can_read() && model.pending_memory.is_none(),
                        "Memory 正在加载或面板不可用。",
                        move || intent(state, &refresh_dispatch, State::refresh),
                    )),
            )
            .child(muted(
                "这里展示 Bot 记住的内容。需要更改时，请告诉 Bot。".into(),
            ));
        let mut tabs = view().flex_row().flex_wrap().gap_1();
        let mut sections = vec![
            (Section::Shared, "关于你"),
            (Section::Bot, "本 Bot"),
            (Section::Dreams, "Dreams"),
        ];
        if model
            .view
            .as_ref()
            .is_some_and(|view| view.project.is_some())
            || model.section == Section::Project
        {
            sections.push((Section::Project, "项目记忆"));
        }
        for (section, title) in sections {
            let dispatch = dispatch.clone();
            tabs = tabs.child(
                view()
                    .px_2()
                    .py_1()
                    .rounded(px(7.0))
                    .bg(if model.section == section {
                        rgb(0xe4e9e7)
                    } else {
                        rgb(0xf0f1ef)
                    })
                    .label(format!("Memory 层:{title}"))
                    .on_press(move || {
                        intent(state, &dispatch, |model| model.choose_section(section))
                    })
                    .child(text(title).text_xs()),
            );
        }
        panel = panel.child(tabs);
        if let Some(info) = model.info {
            return panel.child(info_panel(&model, state, info)).into_element();
        }
        if let Some(error) = &model.error {
            panel = panel.child(problem(error.clone()));
        }
        if model.pending_memory.is_some() {
            return panel
                .child(muted("正在从 Host 读取 Memory…".into()))
                .into_element();
        }
        let Some(memory) = &model.view else {
            return panel
                .child(muted(
                    "尚未取得当前 Bot 的 Memory。可点击刷新重新读取。".into(),
                ))
                .into_element();
        };
        panel = panel.child(muted(format!(
            "memoryRev {} · 仅显示本次 Host 读取结果",
            memory.memory_rev
        )));
        if model.selected_file.is_some() {
            return panel
                .child(file_panel(&model, state, dispatch.clone()))
                .into_element();
        }
        match model.section {
            Section::Shared | Section::Bot => {
                let shared = model.section == Section::Shared;
                let layer = if shared { &memory.yours } else { &memory.bot };
                if shared {
                    panel = panel.child(muted(if memory.shared {
                        "本 Bot 正在使用共享记忆。".into()
                    } else {
                        "本 Bot 未使用共享记忆；仍可查看共享内容。".into()
                    }));
                    panel = panel.child(setting_control(
                        &model,
                        &controls,
                        memory_settings::Field::Shared,
                    ));
                } else {
                    panel = panel.child(setting_control(
                        &model,
                        &controls,
                        memory_settings::Field::Harness,
                    ));
                    if context.harness_enabled.is_some() || context.harness_shared {
                        panel = panel.child(crate::action_button(
                            "关于 Harness 记忆",
                            "打开 Harness 记忆说明",
                            move || {
                                state.update(|model| {
                                    model.info = Some(memory_info::Kind::Harness);
                                })
                            },
                        ));
                    }
                }
                panel = panel.child(layer_panel(layer));
                if let Some(files) = &memory.files {
                    let notes = if shared { &files.yours } else { &files.bot };
                    let live = notes.files.iter().filter(|note| !note.deleted).count();
                    panel = panel
                        .child(text("笔记").text_sm().font_weight(FontWeight::SEMIBOLD))
                        .child(muted(format!(
                            "{live} / {} 篇 · 每篇上限 {} tokens",
                            files.folder_cap, files.cap
                        )))
                        .child(muted(notes.folder.clone()));
                    if live as u64 > files.folder_cap {
                        panel =
                            panel.child(problem("笔记数量超过额度，可请 Bot 合并整理。".into()));
                    }
                    if live == 0 {
                        panel = panel.child(muted("暂无笔记。Bot 会按主题保存较长的记忆。".into()));
                    }
                    for note in notes.files.iter().filter(|note| !note.deleted) {
                        let name = note.name.clone();
                        let dispatch = dispatch.clone();
                        let mut card = view()
                            .gap_1()
                            .p_3()
                            .rounded(px(9.0))
                            .bg(rgb(0xf0f2ef))
                            .label(format!(
                                "读取 Memory 笔记:{}:{}",
                                if shared { "shared" } else { "bot" },
                                note.name
                            ))
                            .on_press(move || {
                                intent(state, &dispatch, |model| model.open_file(shared, &name))
                            })
                            .child(
                                text(note.name.clone())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD),
                            );
                        if let Some(description) = &note.description {
                            card = card.child(muted(description.clone()));
                        }
                        card = card.child(muted(format!(
                            "{} tokens · v{} · {}",
                            note.tokens,
                            note.version,
                            timestamp(note.updated_at)
                        )));
                        if note.tokens > files.cap {
                            card = card
                                .child(problem(format!("超过每篇 {} tokens 的额度。", files.cap)));
                        }
                        panel = panel.child(card);
                    }
                } else {
                    panel =
                        panel.child(muted("此 Host 未提供笔记列表；可升级 Host 后重试。".into()));
                }
            }
            Section::Dreams => {
                panel = panel.child(crate::action_button(
                    "关于 Dreams",
                    "打开 Dreams 说明",
                    move || {
                        state.update(|model| {
                            model.info = Some(memory_info::Kind::Dreams);
                        })
                    },
                ));
                panel = panel.child(muted(
                    "Bot 在聊天间隙整理记忆。以下是 Host 提供的最近记录。".into(),
                ));
                if memory.dreams.is_empty() {
                    panel = panel.child(muted("暂无 Dreams。".into()));
                }
                for dream in &memory.dreams {
                    panel = panel.child(dream_panel(dream));
                }
            }
            Section::Project => {
                if let Some(project) = &memory.project {
                    panel = panel
                        .child(muted(format!(
                            "{} 自己保存的项目记忆 · 只读",
                            context.backend
                        )))
                        .child(muted(project.path.clone()))
                        .child(if project.text.is_empty() {
                            muted("尚未保存项目记忆。".into())
                        } else {
                            content(project.text.clone())
                        });
                }
            }
        }
        panel.into_element()
    })
}

fn setting_control(
    model: &State,
    controls: &memory_settings::Controls,
    field: memory_settings::Field,
) -> AnyElement {
    let settings = controls.state.get();
    let Some(context) = &model.context else {
        return view().into_element();
    };
    if !settings.context.as_ref().is_some_and(|value| {
        value.bot_id == context.bot_id
            && value.backend == context.backend
            && value.folder == context.project_folder
            && value.harness == context.harness_enabled
            && value.harness_shared == context.harness_shared
            && value.shared == context.shared_enabled
    }) {
        return muted("正在核对当前 Bot 的记忆设置…".into());
    }
    let label = if field == memory_settings::Field::Shared {
        "使用共享记忆".into()
    } else {
        format!("{} 自己的记忆", memory_info::harness_name(&context.backend))
    };
    let value = settings
        .context
        .as_ref()
        .and_then(|context| context.value(field));
    let mut card = view().gap_2();
    if let Some(enabled) = value {
        let intent = settings.intent(field);
        let allowed = intent.is_some();
        let submit_controls = controls.clone();
        card = card.child(crate::guarded_action_button(
            format!("{label}：{}", if enabled { "开启" } else { "关闭" }),
            format!("切换 Memory 设置:{}", field.key()),
            allowed,
            "设置仍在提交、结果未知或当前面板不可操作。",
            move || {
                if let Some(intent) = &intent {
                    submit_controls.submit(intent.clone());
                }
            },
        ));
    } else if field == memory_settings::Field::Harness && context.harness_shared {
        card = card.child(muted(format!("{label} · 所有会话共享，不能按 Bot 关闭。")));
    } else {
        return view().into_element();
    }
    if let Some((_, unknown)) = settings.status(field) {
        if unknown {
            let unlock_controls = controls.clone();
            card = card
                .child(problem(
                    "此设置的上次请求结果未知；请核对 Host 当前值后再继续。".into(),
                ))
                .child(crate::action_button(
                    "解除防重锁…",
                    "核对并解除 Memory 设置防重锁",
                    move || unlock_controls.confirm_unlock(field),
                ));
        } else {
            card = card.child(muted("等待 Host 确认设置…".into()));
        }
    }
    if !settings.notice.is_empty() {
        card = card.child(muted(settings.notice));
    }
    card.into_element()
}

fn info_panel(model: &State, state: Signal<State>, info: memory_info::Kind) -> AnyElement {
    let Some(context) = &model.context else {
        return view().into_element();
    };
    let (title, points) = match info {
        memory_info::Kind::Harness => {
            let name = memory_info::harness_name(&context.backend);
            let access = if context.harness_shared {
                memory_info::Access::Shared
            } else if context.backend == "claude" {
                memory_info::Access::Readable
            } else {
                memory_info::Access::Hidden
            };
            (
                format!("{name} 自己的记忆"),
                memory_info::harness_points(name, access),
            )
        }
        memory_info::Kind::Dreams => ("Dreams 如何整理记忆".into(), memory_info::dreams_points()),
    };
    view()
        .gap_3()
        .child(crate::action_button(
            "返回记忆",
            "关闭 Memory 说明",
            move || {
                state.update(|model| {
                    model.info = None;
                })
            },
        ))
        .child(text(title).text_sm().font_weight(FontWeight::SEMIBOLD))
        .children(points.into_iter().map(|point| {
            view()
                .gap_1()
                .p_3()
                .rounded(px(9.0))
                .bg(rgb(0xf0f2ef))
                .child(
                    text(point.title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(content(point.detail))
        }))
        .into_element()
}

fn layer_panel(layer: &Layer) -> AnyElement {
    let mut panel = view()
        .gap_2()
        .child(muted(format!("已用 {} / {} tokens", layer.used, layer.cap)));
    if layer.used > layer.cap {
        panel = panel.child(problem("这一层已超过额度，可请 Bot 整理记忆。".into()));
    }
    if layer.entries.is_empty() {
        panel = panel.child(muted("这一层尚无记忆。".into()));
    }
    for entry in &layer.entries {
        let mut card = view()
            .gap_1()
            .p_3()
            .rounded(px(9.0))
            .bg(rgb(0xf0f2ef))
            .child(content(entry.text.clone()))
            .child(muted(format!(
                "{} · {} · {}",
                author(&entry.author, entry.author_bot.as_deref()),
                timestamp(entry.updated_at),
                entry.state
            )));
        if !entry.evidence.is_empty() {
            card = card.child(muted(format!("来源消息：{}", entry.evidence.join("、"))));
        }
        panel = panel.child(card);
    }
    panel.into_element()
}

fn dream_panel(dream: &Dream) -> AnyElement {
    let mut card = view()
        .gap_2()
        .p_3()
        .rounded(px(9.0))
        .bg(rgb(0xf0f2ef))
        .child(
            text(format!(
                "#{} · {}{}",
                dream.id,
                timestamp(dream.at),
                if dream.undone { " · 已撤销" } else { "" }
            ))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD),
        );
    for added in &dream.added {
        card = card.child(content(format!("+ {added}")));
    }
    for archived in &dream.archived {
        card = card.child(content(format!("− {archived}")));
    }
    for file in &dream.files {
        card = card.child(muted(format!(
            "写入 {} / {} · v{}",
            if file.shared { "共享层" } else { "本 Bot" },
            file.name,
            file.version
        )));
    }
    card.into_element()
}

fn file_panel(model: &State, state: Signal<State>, dispatch: Dispatch) -> AnyElement {
    let Some(target) = &model.selected_file else {
        return view().into_element();
    };
    let shared = target.shared;
    let name = target.file.clone();
    let retry_dispatch = dispatch.clone();
    let mut panel = view()
        .gap_3()
        .child(crate::action_button(
            "返回列表",
            "关闭 Memory 笔记",
            move || state.update(State::close_file),
        ))
        .child(
            text(target.file.clone())
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(muted(if target.shared {
            "共享笔记 · 只读".into()
        } else {
            "本 Bot 笔记 · 只读".into()
        }));
    if let Some(error) = &model.detail_error {
        panel = panel
            .child(problem(error.clone()))
            .child(crate::guarded_action_button(
                "重新读取笔记",
                "重新读取当前 Memory 笔记",
                model.can_read(),
                "Host 离线。",
                move || {
                    intent(state, &retry_dispatch, |model| {
                        model.open_file(shared, &name)
                    })
                },
            ));
    }
    if model.pending_file.is_some() {
        return panel
            .child(muted("正在读取笔记及最近版本…".into()))
            .into_element();
    }
    let Some(detail) = &model.detail else {
        return panel.into_element();
    };
    panel = panel.child(muted(detail.path.clone()));
    if let Some(hash) = &detail.hash {
        panel = panel.child(muted(format!("SHA-256 {hash}")));
    }
    let mut choices = view()
        .flex_row()
        .flex_wrap()
        .gap_1()
        .child(crate::action_button(
            "当前内容",
            "查看 Memory 笔记当前内容",
            move || state.update(|model| model.choose_version(None)),
        ));
    for version in &detail.versions {
        let id = version.id;
        choices = choices.child(
            view()
                .px_2()
                .py_1()
                .rounded(px(6.0))
                .bg(if model.selected_version == Some(id) {
                    rgb(0xdfe7e2)
                } else {
                    rgb(0xf0f1ef)
                })
                .label(format!("查看 Memory 笔记版本 {id}"))
                .on_press(move || state.update(|model| model.choose_version(Some(id))))
                .child(text(format!("v{id}")).text_xs()),
        );
    }
    panel = panel
        .child(muted(format!(
            "最近 {} 个版本（Host 最多返回 20 个）",
            detail.versions.len()
        )))
        .child(choices)
        .child(version_content(detail, model.selected_version));
    panel.into_element()
}

fn version_content(detail: &FileDetail, selected: Option<i64>) -> AnyElement {
    let (body, caption) = match selected {
        Some(id) => match detail.versions.iter().find(|version| version.id == id) {
            Some(version) => (
                version.content.clone(),
                format!(
                    "v{} · {} · {} · {} · rev {}",
                    version.id,
                    timestamp(version.at),
                    author(&version.author, version.author_bot.as_deref()),
                    version.cause,
                    version.rev
                ),
            ),
            None => return problem("所选历史版本已不在当前结果中，请重新选择。".into()),
        },
        None => (detail.content.clone(), "当前磁盘内容 · 只读".into()),
    };
    view()
        .gap_2()
        .child(muted(caption))
        .child(match body {
            None => muted("此版本记录了笔记删除。".into()),
            Some(body) if body.is_empty() => muted("此版本的内容为空。".into()),
            Some(body) => content(body),
        })
        .into_element()
}

fn content(body: String) -> AnyElement {
    nsh_base::text_view::text_view()
        .document(Document::new(vec![Block::paragraph(vec![Inline::text(
            body,
        )])]))
        .selectable(true)
        .into_element()
}

fn muted(message: String) -> AnyElement {
    text(message)
        .text_xs()
        .text_color(move || theme().muted_foreground)
        .into_element()
}

fn problem(message: String) -> AnyElement {
    text(message)
        .text_xs()
        .text_color(rgb(0x9c4937))
        .label("Memory 读取错误")
        .into_element()
}

fn author(value: &str, bot: Option<&str>) -> String {
    match value {
        "user" | "computer" => "你写的".into(),
        "bot" => bot
            .map(|id| format!("Bot {id} 记住的"))
            .unwrap_or_else(|| "Bot 记住的".into()),
        "dream" => "Dreaming 整理".into(),
        "imported" => "导入的记忆".into(),
        other => other.into(),
    }
}

fn timestamp(milliseconds: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(milliseconds);
    let seconds = now.abs_diff(milliseconds) / 1_000;
    if seconds < 60 {
        return "刚刚".into();
    }
    let (amount, unit) = if seconds < 3_600 {
        (seconds / 60, "分钟")
    } else if seconds < 86_400 {
        (seconds / 3_600, "小时")
    } else {
        (seconds / 86_400, "天")
    };
    format!(
        "{amount} {unit}{}",
        if milliseconds > now { "后" } else { "前" }
    )
}
