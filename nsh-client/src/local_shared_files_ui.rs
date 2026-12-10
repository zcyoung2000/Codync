use crate::local_shared_files::State;
use codync_nshm::{
    Message, Runtime, Snapshot,
    shared_files::{SharedFile, Target},
};
use nsh_core::element::ImageSrc;
use nsh_core::file_dialog::SaveDialog;
use nsh_core::prelude::*;

pub fn cards(
    message: &Message,
    runtime: Runtime,
    snapshot: Signal<Snapshot>,
    state: Signal<State>,
) -> AnyElement {
    if message.kind != "agent" || message.data["final"] != true || message.data["removed"] == true {
        return view().into_element();
    }
    let Some(files) = message.data["files"]
        .as_array()
        .filter(|files| !files.is_empty())
    else {
        return view().into_element();
    };
    if files.len() > 32 {
        return text("Agent 共享文件列表超出预算；未读取")
            .text_xs()
            .into_element();
    }
    let mut rows = view().gap_2();
    for metadata in files {
        let file = SharedFile::parse(metadata);
        let entry = message.id.clone();
        let owner = message.bot_id.clone();
        let runtime = runtime.clone();
        rows = rows.child(dynamic(move || {
            let mut card = view()
                .gap_2()
                .p_2()
                .max_w(px(320.0))
                .rounded(px(8.0))
                .bg(rgb(0xe9eceb));
            let Some(file) = file.clone() else {
                return card
                    .child(text("Agent 文件元数据无效或超过 20 MiB；未读取").text_xs())
                    .into_element();
            };
            card = card.child(
                text(format!(
                    "Agent 共享文件 · {} · {}",
                    file.name,
                    crate::format_size(file.size as u64)
                ))
                .text_xs(),
            );
            let current = snapshot.get();
            if !current.online {
                return card
                    .child(text("Host 离线；未读取，不自动重试").text_xs())
                    .into_element();
            }
            let expected_owner = current
                .selected_thread
                .as_ref()
                .map(|thread| thread.thread_id.as_str())
                .unwrap_or(owner.as_str());
            let target = if current.selected_thread.is_some() {
                Target::resolve_thread(&current, &entry, &file.id)
            } else {
                Target::resolve(&current, &entry, &file.id)
            }
            .filter(|target| target.owner_bot() == expected_owner && target.file() == &file);
            let Some(target) = target else {
                return card
                    .child(text("文件目标、版本或聊天已变化；未读取").text_xs())
                    .into_element();
            };
            let transfer = state.with(|cache| cache.transfers.get(&target).cloned());
            if let Some(transfer) = transfer {
                if let Some(error) = transfer.error {
                    card = card.child(text(error).text_xs());
                } else if !transfer.incoming.complete {
                    card = card.child(
                        text(format!(
                            "读取中：{} / {} bytes",
                            transfer.incoming.bytes.len(),
                            file.size
                        ))
                        .text_xs(),
                    );
                } else {
                    card = card.child(text("SHA-256 已校验 · 仅内存预览，未保存到磁盘").text_xs());
                    let save_target = target.clone();
                    let save_name = file.name.clone();
                    let save_runtime = runtime.clone();
                    card = card.child(crate::chat_chrome::text_button(
                        "保存到文件…",
                        "保存已校验的 Agent 共享文件",
                        move || {
                            let target = save_target.clone();
                            let name = save_name.clone();
                            let runtime = save_runtime.clone();
                            spawn(async move {
                                if let Ok(Some(path)) = pick_save_path(
                                    SaveDialog::new()
                                        .file_name(name)
                                        .button_label("保存到文件…"),
                                )
                                .await
                                {
                                    let current = runtime.snapshot();
                                    let result = state.with_untracked(|cache| {
                                        cache.save_verified(&current, &target, &path)
                                    });
                                    state.update(|cache| {
                                        cache.notice = match result {
                                            Ok(()) => "Agent 文件已保存到所选位置".into(),
                                            Err(error) => error,
                                        };
                                    });
                                }
                            });
                        },
                    ));
                    if let Some(url) = transfer.incoming.image_data_url() {
                        let dimensions = imagesize::blob_size(&transfer.incoming.bytes)
                            .expect("verified image dimensions");
                        let scale = (300.0_f32 / dimensions.width as f32)
                            .min(180.0 / dimensions.height as f32)
                            .min(1.0);
                        card = card.child(
                            image(ImageSrc::from(url))
                                .label("Agent 共享文件图片预览")
                                .w(px(dimensions.width as f32 * scale))
                                .h(px(dimensions.height as f32 * scale)),
                        );
                    } else if let Some(body) = transfer.incoming.text_preview() {
                        use nsh_base::text_view::{Block, Document, Inline};
                        card = card.child(
                            scroll().max_h(px(160.0)).child(
                                nsh_base::text_view::text_view()
                                    .document(Document::new(vec![Block::paragraph(vec![
                                        Inline::text(body),
                                    ])]))
                                    .selectable(true),
                            ),
                        );
                    } else {
                        card = card.child(text("文件已接收；此格式不做内联预览").text_xs());
                    }
                }
                let clear_target = target.clone();
                card = card.child(crate::chat_chrome::text_button(
                    "清除预览",
                    "清除 Agent 共享文件预览",
                    move || {
                        state.update(|cache| {
                            cache.transfers.remove(&clear_target);
                        });
                    },
                ));
            } else {
                let runtime = runtime.clone();
                card = card.child(crate::chat_chrome::text_button(
                    "读取预览",
                    "读取 Agent 共享文件",
                    move || {
                        state.update(|cache| {
                            cache.request(&runtime, &snapshot.get_untracked(), target.clone())
                        });
                    },
                ));
            }
            let notice = state.with(|cache| cache.notice.clone());
            if !notice.is_empty() {
                card = card.child(text(notice).text_xs());
            }
            card.into_element()
        }));
    }
    rows.into_element()
}
