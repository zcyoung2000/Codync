use crate::{
    library_io::{self, Answer, Operation, Pending, Request, Response},
    library_model::{
        Artifact, Card, Content, Context, Document, Filter, Item, MAX_ITEMS, date_group,
        events::Cursor,
        images::{self, Preview, Target as ImageTarget},
    },
    local_shared_files,
};
use codync_nshm::{Message, Runtime, Snapshot, shared_files::Target};
use nsh_base::text_view::{Block, Document as TextDocument, Inline};
use nsh_core::{element::ImageSrc, prelude::*};
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Default, PartialEq)]
pub struct State {
    context: Option<Context>,
    epoch: u64,
    sequence: u64,
    pending: Option<Arc<Pending>>,
    items: Vec<Item>,
    filter: Filter,
    loaded: bool,
    selected: Option<Artifact>,
    document: Option<Document>,
    title: String,
    notice: String,
    error: Option<String>,
    mutation_uncertain: bool,
    title_base: String,
    title_conflict: bool,
    viewer: bool,
    intent: Option<Card>,
    needs_list: bool,
    needs_read: bool,
    versions: BTreeMap<String, Artifact>,
    cursor: Cursor,
    projection_stamp: Option<(String, u64)>,
    projection_bad: bool,
    files_stamp: Option<[u8; 32]>,
    image_target: Option<ImageTarget>,
    image: Option<Preview>,
    image_sequence: Option<u64>,
    image_loaded: bool,
    zoom: u8,
}

impl State {
    pub fn open_card(&mut self, snapshot: &Snapshot, card: Card) -> Result<(), String> {
        if !card.current(snapshot) {
            return Err("卡片来源与当前聊天不匹配；未打开".into());
        }
        self.synchronize(snapshot, true, true);
        self.close_preview();
        self.viewer = true;
        self.intent = Some(card);
        self.invalidate();
        Ok(())
    }

    fn desired_context(
        &self,
        snapshot: &Snapshot,
        visible: bool,
        chat_visible: bool,
    ) -> Option<Context> {
        let current = Context::from_snapshot(snapshot);
        let keep_viewer = self.viewer && self.context == current;
        (chat_visible && (visible || keep_viewer))
            .then_some(current)
            .flatten()
    }

    fn synchronize(&mut self, snapshot: &Snapshot, visible: bool, chat_visible: bool) -> bool {
        let context = self.desired_context(snapshot, visible, chat_visible);
        if self.context == context {
            return false;
        }
        if let Some(pending) = self.pending.take() {
            pending.cancel();
        }
        let epoch = self.epoch.saturating_add(1);
        *self = Self {
            needs_list: context.is_some(),
            files_stamp: context
                .as_ref()
                .map(|context| files_stamp(snapshot, &context.bot)),
            context,
            epoch,
            ..Self::default()
        };
        true
    }

    fn start(&mut self, runtime: &Runtime, context: &Context, operation: Operation) {
        if self.context.as_ref() != Some(context) || !context.current(&runtime.snapshot()) {
            return;
        }
        if self.pending.is_some() {
            self.error = Some("Library 请求尚未结束；未重复发送".into());
            return;
        }
        if matches!(&operation, Operation::Rename { .. }) && self.mutation_uncertain {
            self.error = Some("上次标题结果未确认；请先刷新核对当前值".into());
            return;
        }
        let Some(sequence) = self.sequence.checked_add(1) else {
            self.error = Some("Library 请求序号耗尽；未发送".into());
            return;
        };
        self.sequence = sequence;
        let request = Request {
            context: context.clone(),
            epoch: self.epoch,
            sequence,
            operation,
        };
        match library_io::submit(runtime.clone(), request.clone()) {
            Ok(pending) => {
                self.pending = Some(pending);
                self.error = None;
                self.notice.clear();
            }
            Err(reason) => self.error = Some(reason),
        }
    }

    fn contains(&self, artifact: &Artifact) -> bool {
        self.loaded
            && self.items.iter().any(
                |item| matches!(&item.content, Content::Artifact(current) if current == artifact),
            )
    }

    fn open(&mut self, runtime: &Runtime, context: &Context, artifact: Artifact) {
        if self.context.as_ref() != Some(context)
            || self.pending.is_some()
            || !self.contains(&artifact)
        {
            return;
        }
        self.intent = None;
        self.image_target = None;
        self.image = None;
        self.image_sequence = None;
        self.image_loaded = false;
        self.select_version(artifact);
        self.drive(runtime);
    }

    fn select_version(&mut self, artifact: Artifact) {
        let same_target = self
            .selected
            .as_ref()
            .is_some_and(|old| old.id == artifact.id && old.bot == artifact.bot);
        let dirty = same_target && self.title != self.title_base;
        if dirty && self.title_base != artifact.title {
            self.title_conflict = true;
            self.notice = "远端标题已变化；已保留本地标题草稿，请核对后保存。".into();
        }
        if !dirty {
            self.title = artifact.title.clone();
            self.title_conflict = false;
        }
        self.title_base = artifact.title.clone();
        if let Some(document) = &mut self.document {
            if document.artifact.same_content(&artifact) {
                document.artifact = artifact.clone();
            } else {
                self.document = None;
            }
        }
        self.needs_read = self.document.is_none();
        self.selected = Some(artifact);
    }

    fn invalidate(&mut self) {
        self.loaded = false;
        self.needs_list = true;
        self.needs_read = false;
        self.document = None;
        self.image_target = None;
        self.image = None;
        self.image_sequence = None;
        self.image_loaded = false;
    }

    fn observe(&mut self, artifact: Artifact) -> Result<(), String> {
        if let Some(known) = self.versions.get(&artifact.id) {
            if known.revision > artifact.revision {
                return Ok(());
            }
            if known.revision == artifact.revision && known != &artifact {
                return Err("同一 Artifact 版本出现冲突；请重新同步".into());
            }
        } else if self.versions.len() >= MAX_ITEMS {
            return Err("Artifact 事件状态达到容量上限；请刷新".into());
        }
        self.versions.insert(artifact.id.clone(), artifact.clone());
        if self
            .selected
            .as_ref()
            .is_some_and(|selected| selected.id == artifact.id && selected.bot == artifact.bot)
        {
            self.select_version(artifact.clone());
        }
        if let Some(item) = self.items.iter_mut().find(
            |item| matches!(&item.content, Content::Artifact(current) if current.id == artifact.id),
        ) {
            item.at = artifact.updated;
            item.content = Content::Artifact(artifact);
        } else if self.items.len() < MAX_ITEMS {
            self.items.push(Item {
                at: artifact.updated,
                content: Content::Artifact(artifact),
            });
        } else {
            return Err("Library 事件列表达到容量上限；请刷新".into());
        }
        self.items.sort_by_key(|item| std::cmp::Reverse(item.at));
        Ok(())
    }

    fn consume(&mut self, value: &serde_json::Value) {
        let Some(context) = self.context.clone() else {
            return;
        };
        self.projection_stamp = Cursor::stamp(value);
        match self.cursor.consume(value, &context.bot) {
            Ok(changes) => {
                self.projection_bad = false;
                if changes.invalidated {
                    self.versions.clear();
                    self.invalidate();
                }
                for artifact in changes.artifacts {
                    if let Err(error) = self.observe(artifact) {
                        self.versions.clear();
                        self.invalidate();
                        self.error = Some(error);
                        break;
                    }
                }
            }
            Err(error) => {
                self.projection_bad = true;
                self.invalidate();
                self.error = Some(error);
            }
        }
    }

    fn accept_list(&mut self, snapshot: &Snapshot, mut items: Vec<Item>) -> Result<(), String> {
        for item in &mut items {
            if let Content::Artifact(artifact) = &mut item.content {
                if let Some(known) = self.versions.get(&artifact.id) {
                    if known.revision == artifact.revision && known != artifact {
                        return Err("列表与事件的 Artifact 版本冲突；未接受旧列表".into());
                    }
                    if known.revision > artifact.revision {
                        *artifact = known.clone();
                        item.at = artifact.updated;
                    }
                }
            }
        }
        for artifact in self.versions.values() {
            if !items.iter().any(|item| matches!(&item.content, Content::Artifact(current) if current.id == artifact.id)) {
                items.push(Item { at: artifact.updated, content: Content::Artifact(artifact.clone()) });
            }
        }
        if items.len() > MAX_ITEMS {
            return Err("Library 合并列表超出预算".into());
        }
        items.sort_by_key(|item| std::cmp::Reverse(item.at));
        self.items = items;
        for item in &self.items {
            if let Content::Artifact(artifact) = &item.content {
                self.versions.insert(artifact.id.clone(), artifact.clone());
            }
        }
        self.loaded = true;
        self.mutation_uncertain = false;
        if self
            .intent
            .as_ref()
            .is_some_and(|intent| !intent.current(snapshot))
        {
            self.intent = None;
            self.selected = None;
            self.document = None;
            return Err("卡片来源消息已变化；未打开其它目标".into());
        }
        let wanted = self
            .intent
            .as_ref()
            .map(|intent| intent.artifact.clone())
            .or_else(|| self.selected.as_ref().map(|artifact| artifact.id.clone()));
        let artifact = wanted.as_ref().and_then(|wanted| {
            self.items.iter().find_map(|item| match &item.content {
                Content::Artifact(artifact) if &artifact.id == wanted => Some(artifact.clone()),
                _ => None,
            })
        });
        if let Some(artifact) = artifact {
            if self
                .intent
                .as_ref()
                .is_some_and(|intent| artifact.updated < intent.updated)
            {
                return Err("Library 尚未包含卡片指示的产物版本；请刷新".into());
            }
            self.intent = None;
            self.select_version(artifact);
        } else if wanted.is_some() {
            self.document = None;
            self.selected = None;
            self.intent = None;
            return Err("此产物已不在当前 Bot Library 中".into());
        }
        Ok(())
    }

    fn drive(&mut self, runtime: &Runtime) {
        if self.pending.is_some() {
            return;
        }
        let Some(context) = self.context.clone() else {
            return;
        };
        if self.needs_list {
            self.needs_list = false;
            self.start(runtime, &context, Operation::List);
        } else if self.needs_read {
            self.needs_read = false;
            if let Some(artifact) = self
                .selected
                .clone()
                .filter(|artifact| self.contains(artifact))
            {
                self.start(runtime, &context, Operation::Read(artifact));
            }
        }
    }

    fn close_preview(&mut self) {
        self.viewer = false;
        self.intent = None;
        self.selected = None;
        self.document = None;
        self.title.clear();
        self.title_base.clear();
        self.title_conflict = false;
        self.needs_read = false;
    }

    fn rename(&mut self, runtime: &Runtime, context: &Context, artifact: &Artifact) {
        if self.selected.as_ref() != Some(artifact) || !self.contains(artifact) {
            return;
        }
        if let Err(reason) = artifact.rename_body(&self.title) {
            self.error = Some(reason);
            return;
        }
        let title = self.title.trim().to_owned();
        if title == artifact.title {
            return;
        }
        self.start(
            runtime,
            context,
            Operation::Rename {
                artifact: artifact.clone(),
                title,
            },
        );
    }

    fn ready(&self) -> Option<(Request, Response)> {
        let pending = self.pending.as_ref()?;
        Some((pending.request.clone(), pending.poll()?))
    }

    fn apply_response(&mut self, snapshot: &Snapshot, expected: &Request, response: Response) {
        let matches_request = expected == &response.request
            && self.context.as_ref() == Some(&response.request.context)
            && response.request.context.current(snapshot)
            && self.epoch == response.request.epoch
            && self.sequence == response.request.sequence;
        if !matches_request {
            return;
        }
        let target_current = match &response.request.operation {
            Operation::List => !self.needs_list,
            Operation::Read(artifact) | Operation::Rename { artifact, .. } => {
                self.selected.as_ref() == Some(artifact) && self.contains(artifact)
            }
            Operation::Image(target) => self.loaded && self.image_target.as_ref() == Some(target),
        };
        if !target_current {
            if matches!(&response.request.operation, Operation::Rename { .. }) {
                self.mutation_uncertain = true;
                self.invalidate();
                self.notice = "标题请求期间产物已更新；已保留草稿，正在刷新核对修改结果。".into();
            }
            return;
        }
        match response.result {
            Err(failure) => {
                self.mutation_uncertain |= failure.mutation_uncertain;
                self.error = Some(failure.message);
            }
            Ok(Answer::List(items)) if response.request.operation == Operation::List => {
                if !self.needs_list
                    && let Err(error) = self.accept_list(snapshot, items)
                {
                    self.error = Some(error);
                }
            }
            Ok(Answer::Read(document))
                if matches!(&response.request.operation, Operation::Read(artifact)
                if self.selected.as_ref() == Some(artifact) && document.artifact == *artifact && self.contains(artifact)) =>
            {
                self.document = Some(document);
                self.needs_read = false;
                self.notice = "Artifact 全部分块及 SHA-256 已校验；以纯文本显示 HTML 源码。".into();
            }
            Ok(Answer::Renamed(renamed))
                if matches!(&response.request.operation, Operation::Rename { artifact, .. }
                if self.selected.as_ref() == Some(artifact) && self.contains(artifact)) =>
            {
                self.title = renamed.title.clone();
                self.title_base = renamed.title.clone();
                self.title_conflict = false;
                if let Err(error) = self.observe(renamed) {
                    self.invalidate();
                    self.error = Some(error);
                } else {
                    self.notice = "Host 已返回匹配身份、内容版本和标题的修改结果。".into();
                }
            }
            Ok(Answer::Image(preview))
                if matches!(&response.request.operation, Operation::Image(target)
                    if self.loaded && self.image_target.as_ref() == Some(target) && &preview.target == target
                    && self.items.iter().any(|item| ImageTarget::from_content(&response.request.context, &item.content).as_ref() == Some(target))) =>
            {
                self.image = Some(preview);
                self.image_sequence = Some(response.request.sequence);
                self.image_loaded = false;
                self.zoom = 1;
                self.notice =
                    "附件分块与大小已核对；等待原生图片解码。官方未提供附件 SHA-256。".into();
            }
            Ok(_) => self.error = Some("Library 响应与当前请求或版本不匹配；未写入面板".into()),
        }
    }

    fn image_decoded(
        &mut self,
        context: &Context,
        target: &ImageTarget,
        epoch: u64,
        sequence: u64,
        dimensions: Option<(f64, f64)>,
    ) {
        if self.context.as_ref() != Some(context)
            || self.image_target.as_ref() != Some(target)
            || self.epoch != epoch
            || self.image_sequence != Some(sequence)
            || self
                .image
                .as_ref()
                .is_none_or(|preview| &preview.target != target)
        {
            return;
        }
        if let Some((width, height)) = dimensions {
            if width > 0.0
                && height > 0.0
                && width <= 12000.0
                && height <= 12000.0
                && width * height <= 32_000_000.0
            {
                self.image_loaded = true;
                return;
            }
        }
        self.image = None;
        self.image_sequence = None;
        self.image_loaded = false;
        self.error = Some(if dimensions.is_some() {
            "原生图片解码尺寸超出预算；已移除预览".into()
        } else {
            "原生图片解码失败；未显示图片".into()
        });
    }
}

#[cfg(test)]
#[path = "library_ui_tests.rs"]
mod tests;

pub fn install(runtime: Runtime, visible: impl Fn() -> bool + 'static) -> Signal<State> {
    install_with_updates(runtime, visible, || true, |_| None)
}

pub fn install_with_updates(
    runtime: Runtime,
    visible: impl Fn() -> bool + 'static,
    chat_visible: impl Fn() -> bool + 'static,
    updates: impl Fn(&Snapshot) -> Option<serde_json::Value> + 'static,
) -> Signal<State> {
    let state = signal(State::default());
    set_interval(Duration::from_millis(200), move || {
        let snapshot = runtime.snapshot();
        let visible = visible();
        let chat_visible = chat_visible();
        let context =
            state.with_untracked(|state| state.desired_context(&snapshot, visible, chat_visible));
        let projection = context.as_ref().and_then(|_| updates(&snapshot));
        let files = context
            .as_ref()
            .map(|context| files_stamp(&snapshot, &context.bot));
        let changed = state.with_untracked(|state| {
            state.context != context
                || state.files_stamp != files
                || state.pending.is_none() && (state.needs_list || state.needs_read)
                || projection.as_ref().is_some_and(|value| {
                    let stamp = Cursor::stamp(value);
                    stamp != state.projection_stamp || stamp.is_none() && !state.projection_bad
                })
        });
        let response = state.with_untracked(State::ready);
        if !changed && response.is_none() {
            return;
        }
        state.update(|state| {
            state.synchronize(&snapshot, visible, chat_visible);
            if state.files_stamp != files {
                state.files_stamp = files;
                state.invalidate();
            }
            if let Some(projection) = projection {
                let stamp = Cursor::stamp(&projection);
                if stamp != state.projection_stamp || stamp.is_none() && !state.projection_bad {
                    state.consume(&projection);
                }
            }
            if let Some((expected, response)) = response {
                state.pending = None;
                state.apply_response(&snapshot, &expected, response);
            }
            state.drive(&runtime);
        });
    });
    state
}

fn files_stamp(snapshot: &Snapshot, bot: &str) -> [u8; 32] {
    use sha2::{Digest as _, Sha256};
    let mut digest = Sha256::new();
    for message in snapshot
        .messages
        .iter()
        .filter(|message| message.bot_id == bot)
    {
        for kind in ["files", "attachments"] {
            let Some(files) = message.data[kind]
                .as_array()
                .filter(|files| !files.is_empty())
            else {
                continue;
            };
            digest.update(message.id.as_bytes());
            digest.update(kind.as_bytes());
            digest.update(files.len().to_le_bytes());
            for file in files.iter().take(32) {
                for field in ["id", "name", "sha256"] {
                    let value = file[field].as_str().unwrap_or_default();
                    digest.update(value.len().to_le_bytes());
                    digest.update(&value.as_bytes()[..value.len().min(512)]);
                }
                digest.update(file["size"].as_u64().unwrap_or_default().to_le_bytes());
            }
        }
    }
    digest.finalize().into()
}

pub fn card(
    message: &Message,
    runtime: Runtime,
    snapshot: Signal<Snapshot>,
    state: Signal<State>,
) -> Option<AnyElement> {
    let current = snapshot.get();
    let context = Context::from_snapshot(&current)?;
    let card = Card::from_message(message, &context)?;
    let title = card.title.clone();
    Some(
        crate::action_button(
            format!("▤ {title} · Artifact"),
            "打开聊天 Artifact 安全预览",
            move || {
                let current = runtime.snapshot();
                if !context.current(&current) || !card.current(&current) {
                    return;
                }
                state.update(|state| {
                    if let Err(error) = state.open_card(&current, card.clone()) {
                        state.error = Some(error);
                    } else {
                        state.drive(&runtime);
                    }
                });
            },
        )
        .into_element(),
    )
}

pub fn render_viewer(
    runtime: Runtime,
    snapshot: Signal<Snapshot>,
    state: Signal<State>,
) -> AnyElement {
    let current = snapshot.get();
    let (viewer, context, artifact, document, title, pending, uncertain, loaded, error) = state
        .with(|state| {
            (
                state.viewer,
                state.context.clone(),
                state.selected.clone(),
                state.document.clone(),
                state.title.clone(),
                state.pending.is_some(),
                state.mutation_uncertain,
                state.loaded,
                state.error.clone(),
            )
        });
    if !viewer
        || context
            .as_ref()
            .is_none_or(|context| !context.current(&current))
    {
        return view().into_element();
    }
    let mut panel = view().gap_2().child(crate::action_button(
        "关闭 Artifact",
        "关闭聊天 Artifact 预览",
        move || state.update(State::close_preview),
    ));
    if let Some(error) = error {
        panel = panel.child(text(error).text_xs());
    }
    let Some(context) = context else {
        return view().into_element();
    };
    if let Some(artifact) = artifact {
        panel = panel.child(artifact_panel(
            runtime.clone(),
            state,
            context.clone(),
            artifact,
            document,
            title,
            pending,
            uncertain,
            !loaded,
        ));
    } else {
        panel = panel.child(
            text(if pending {
                "正在读取卡片对应的当前产物…"
            } else {
                "尚未读取此产物；请刷新核对。"
            })
            .text_xs(),
        );
    }
    panel
        .child(crate::guarded_action_button(
            "刷新产物",
            "重新读取聊天 Artifact",
            !pending,
            "当前请求尚未结束",
            move || {
                if context.current(&runtime.snapshot()) {
                    state.update(|state| {
                        state.invalidate();
                        state.drive(&runtime);
                    });
                }
            },
        ))
        .into_element()
}

fn plain_text(body: String) -> AnyElement {
    nsh_base::text_view::text_view()
        .document(TextDocument::new(vec![Block::paragraph(vec![
            Inline::text(body),
        ])]))
        .selectable(true)
        .into_element()
}

pub fn render(
    runtime: Runtime,
    snapshot: Signal<Snapshot>,
    state: Signal<State>,
    shared: Signal<local_shared_files::State>,
) -> AnyElement {
    let current = snapshot.get();
    let expected = Context::from_snapshot(&current);
    let (
        context,
        items,
        filter,
        loaded,
        pending,
        selected,
        document,
        title,
        notice,
        error,
        uncertain,
    ) = state.with(|state| {
        (
            state.context.clone(),
            state.items.clone(),
            state.filter,
            state.loaded,
            state.pending.is_some(),
            state.selected.clone(),
            state.document.clone(),
            state.title.clone(),
            state.notice.clone(),
            state.error.clone(),
            state.mutation_uncertain,
        )
    });
    let Some(context) = context.filter(|context| Some(context) == expected.as_ref()) else {
        return text("连接 Host 并选择 Bot 后读取 Library；切换聊天时清除旧面板。")
            .text_xs()
            .into_element();
    };
    let refresh_runtime = runtime.clone();
    let refresh_context = context.clone();
    let mut panel = view().min_w_0().gap_2().child(crate::guarded_action_button(
        if pending {
            "读取中…"
        } else {
            "刷新 Library"
        },
        "重新读取当前 Bot Library",
        !pending,
        "Library 请求尚未结束；未重复发送。",
        move || {
            if refresh_context.current(&refresh_runtime.snapshot()) {
                state.update(|state| {
                    state.invalidate();
                    state.drive(&refresh_runtime);
                });
            }
        },
    ));
    if let Some(error) = error {
        panel = panel.child(text(error).text_xs());
    }
    if !notice.is_empty() {
        panel = panel.child(text(notice).text_xs());
    }
    let mut filters = view().flex_row().flex_wrap().gap_1();
    for (kind, label) in [
        (Filter::All, "全部"),
        (Filter::Artifact, "Artifacts"),
        (Filter::File, "Bot 文件"),
        (Filter::Attachment, "用户附件"),
    ] {
        let count = items
            .iter()
            .filter(|item| kind == Filter::All || item.kind() == kind)
            .count();
        let target_context = context.clone();
        filters = filters.child(crate::action_button(
            format!(
                "{}{} ({count})",
                if filter == kind { "✓ " } else { "" },
                label
            ),
            format!("Library 分类:{label}"),
            move || {
                state.update(|state| {
                    if state.context.as_ref() == Some(&target_context) {
                        state.filter = kind;
                    }
                })
            },
        ));
    }
    panel = panel.child(filters);
    if loaded && items.is_empty() {
        panel = panel.child(
            text("Library 为空。Bot 发布的 Artifact、共享文件和用户附件会显示在这里。").text_xs(),
        );
    } else if !loaded && !pending && error_is_absent(state) {
        panel = panel.child(text("尚未读取当前 Library；点击刷新。").text_xs());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64;
    let mut last_group = None;
    let mut visible_count = 0;
    for item in items
        .into_iter()
        .filter(|item| filter == Filter::All || item.kind() == filter)
    {
        visible_count += 1;
        let group = date_group(item.at, now);
        if last_group != Some(group) {
            panel = panel.child(text(group).text_xs().font_weight(FontWeight::SEMIBOLD));
            last_group = Some(group);
        }
        let mut row = view()
            .min_w_0()
            .p_2()
            .rounded(px(8.0))
            .bg(rgb(0xf3f2ee))
            .gap_1();
        match item.content {
            Content::Artifact(artifact) => {
                row = row
                    .child(
                        text(artifact.title.clone())
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        text(format!(
                            "Artifact · {} · {}",
                            crate::format_size(artifact.size as u64),
                            artifact.id
                        ))
                        .text_xs(),
                    );
                let open_runtime = runtime.clone();
                let open_context = context.clone();
                row = row.child(crate::guarded_action_button(
                    "打开源码预览",
                    "安全读取 Artifact",
                    !pending,
                    "请先等待当前 Library 请求结束。",
                    move || {
                        state.update(|state| {
                            state.open(&open_runtime, &open_context, artifact.clone())
                        });
                    },
                ));
            }
            Content::File {
                entry,
                id,
                name,
                size,
                readable,
            } => {
                row = row
                    .child(text(name).text_xs().font_weight(FontWeight::MEDIUM))
                    .child(
                        text(format!(
                            "Bot 文件 · {} · entry {entry} · file {id}",
                            crate::format_size(size)
                        ))
                        .text_xs(),
                    )
                    .child(shared_preview(
                        &runtime,
                        shared,
                        &current,
                        &context,
                        &entry,
                        &id,
                        readable.as_ref(),
                    ));
            }
            Content::Attachment {
                entry,
                id,
                name,
                size,
            } => {
                let target = ImageTarget::from_content(
                    &context,
                    &Content::Attachment {
                        entry: entry.clone(),
                        id: id.clone(),
                        name: name.clone(),
                        size,
                    },
                );
                row = row
                    .child(text(name).text_xs().font_weight(FontWeight::MEDIUM))
                    .child(
                        text(format!(
                            "用户附件 · {} · entry {entry} · file {id}",
                            crate::format_size(size)
                        ))
                        .text_xs(),
                    );
                if let Some(target) = target {
                    let image_runtime = runtime.clone();
                    let image_context = context.clone();
                    row = row.child(crate::guarded_action_button(
                        "预览图片",
                        "读取 Library 图片附件",
                        loaded && !pending,
                        "请先完成当前 Library 请求或刷新列表",
                        move || {
                            if !image_context.current(&image_runtime.snapshot()) {
                                return;
                            }
                            state.update(|state| {
                                if !state.loaded
                                    || state.pending.is_some()
                                    || !state.items.iter().any(|item| {
                                        ImageTarget::from_content(&image_context, &item.content)
                                            .as_ref()
                                            == Some(&target)
                                    })
                                {
                                    return;
                                }
                                state.image_target = Some(target.clone());
                                state.image = None;
                                state.image_sequence = None;
                                state.image_loaded = false;
                                state.start(
                                    &image_runtime,
                                    &image_context,
                                    Operation::Image(target.clone()),
                                );
                            });
                        },
                    ));
                } else {
                    row = row.child(
                        text("仅显示元数据；内存图片预览限支持的位图格式、20 MiB 和主聊天附件。")
                            .text_xs(),
                    );
                }
            }
        }
        panel = panel.child(row);
    }
    if loaded && visible_count == 0 && filter != Filter::All {
        panel = panel.child(text("此分类没有条目。").text_xs());
    }
    panel = panel.child(image_panel(state));
    if let Some(artifact) = selected.filter(|_| !state.with(|state| state.viewer)) {
        panel = panel.child(artifact_panel(
            runtime, state, context, artifact, document, title, pending, uncertain, !loaded,
        ));
    }
    panel.into_element()
}

fn error_is_absent(state: Signal<State>) -> bool {
    state.with(|state| state.error.is_none())
}

fn artifact_panel(
    runtime: Runtime,
    state: Signal<State>,
    context: Context,
    artifact: Artifact,
    document: Option<Document>,
    title: String,
    pending: bool,
    uncertain: bool,
    stale: bool,
) -> AnyElement {
    let input_context = context.clone();
    let input_artifact = artifact.clone();
    let title_value = computed(move || state.with(|state| state.title.clone()));
    let rename_context = context.clone();
    let rename_artifact = artifact.clone();
    let close_context = context.clone();
    let mut panel = view()
        .min_w_0()
        .gap_2()
        .p_2()
        .rounded(px(8.0))
        .bg(rgb(0xeceeea))
        .child(
            text(format!("Artifact · {}", artifact.title))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            nsh_base::input()
                .label("Library Artifact 标题")
                .value(title_value)
                .placeholder("Artifact 标题")
                .on_change(move |value: &str| {
                    state.update(|state| {
                        if state.context.as_ref() == Some(&input_context)
                            && state.selected.as_ref() == Some(&input_artifact)
                            && state.pending.is_none()
                        {
                            state.title = value.chars().take(201).collect();
                        }
                    })
                }),
        )
        .child(crate::guarded_action_button(
            "保存标题",
            "修改当前 Artifact 标题",
            !pending
                && !stale
                && !uncertain
                && artifact.rename_body(&title).is_ok()
                && title.trim() != artifact.title,
            "请核对标题，等待当前请求完成；结果不确定时先刷新。",
            move || state.update(|state| state.rename(&runtime, &rename_context, &rename_artifact)),
        ))
        .child(crate::guarded_action_button(
            "关闭预览",
            "关闭当前 Artifact 预览",
            !pending,
            "请先等待当前请求结束。",
            move || {
                state.update(|state| {
                    if state.context.as_ref() == Some(&close_context) && state.pending.is_none() {
                        state.close_preview();
                    }
                })
            },
        ));
    if state.with(|state| state.title_conflict) {
        panel = panel.child(text("远端标题已变化；本地草稿已保留，请核对后保存。").text_xs());
    }
    if let Some(document) = document.filter(|document| document.artifact == artifact) {
        let (preview, truncated) = document.source_preview();
        panel = panel
            .child(text("已校验 HTML 源码 · 纯文本预览，不执行脚本或加载资源").text_xs())
            .child(scroll().max_h(px(320.0)).child(plain_text(preview)));
        if truncated {
            panel = panel
                .child(text("源码预览仅显示前 24,000 个字符；完整内容已在内存校验。").text_xs());
        }
    } else if !pending {
        panel =
            panel.child(text("未取得当前版本的完整已校验内容；请关闭后重新打开或刷新。").text_xs());
    }
    panel.into_element()
}

fn image_panel(state: Signal<State>) -> AnyElement {
    let (context, target, preview, loaded, zoom, epoch, sequence) = state.with(|state| {
        (
            state.context.clone(),
            state.image_target.clone(),
            state.image.clone(),
            state.image_loaded,
            state.zoom.clamp(1, 4),
            state.epoch,
            state.image_sequence,
        )
    });
    let (Some(context), Some(target)) = (context, target) else {
        return view().into_element();
    };
    let mut panel = view()
        .gap_2()
        .min_w_0()
        .child(text(target.name.clone()).text_xs())
        .child(crate::action_button(
            "关闭图片",
            "关闭 Library 图片预览",
            move || {
                state.update(|state| {
                    state.image_target = None;
                    state.image = None;
                    state.image_sequence = None;
                    state.image_loaded = false;
                })
            },
        ));
    let Some(preview) = preview.filter(|preview| preview.target == target) else {
        return panel
            .child(text("尚未取得此附件的完整图片预览。").text_xs())
            .into_element();
    };
    let Some(sequence) = sequence else {
        return panel.into_element();
    };
    let fits = (640.0 / preview.width as f32)
        .min(480.0 / preview.height as f32)
        .min(1.0);
    let load_context = context.clone();
    let load_target = target.clone();
    panel = panel.child(
        scroll().max_h(px(480.0)).child(
            image(preview.source)
                .label("Library 用户附件图片预览")
                .w(px(preview.width as f32 * fits * zoom as f32))
                .h(px(preview.height as f32 * fits * zoom as f32))
                .on_load(
                    move |size: &nsh_core::geometry::Size<nsh_core::geometry::DevicePixels>| {
                        state.update(|state| {
                            state.image_decoded(
                                &load_context,
                                &load_target,
                                epoch,
                                sequence,
                                Some((f64::from(size.width.0), f64::from(size.height.0))),
                            );
                        });
                    },
                )
                .on_error(move |_: &str| {
                    state.update(|state| {
                        state.image_decoded(&context, &target, epoch, sequence, None);
                    })
                }),
        ),
    );
    panel
        .child(
            text(if loaded {
                "原生图片已解码；仅内存预览，未保存，也未校验服务端 hash。"
            } else {
                "等待原生图片解码；尚未确认显示成功。"
            })
            .text_xs(),
        )
        .child(crate::action_button(
            "放大",
            "放大 Library 图片",
            move || {
                state.update(|state| state.zoom = state.zoom.clamp(1, 4).saturating_add(1).min(4))
            },
        ))
        .child(crate::action_button(
            "缩小",
            "缩小 Library 图片",
            move || {
                state.update(|state| state.zoom = state.zoom.clamp(1, 4).saturating_sub(1).max(1))
            },
        ))
        .into_element()
}

fn shared_preview(
    runtime: &Runtime,
    state: Signal<local_shared_files::State>,
    current: &Snapshot,
    context: &Context,
    entry: &str,
    id: &str,
    expected: Option<&codync_nshm::shared_files::SharedFile>,
) -> AnyElement {
    let Some(expected) = expected else {
        return text("文件元数据缺少 SHA-256、格式无效或超过 20 MiB；仅显示元数据。")
            .text_xs()
            .into_element();
    };
    let target = if current.selected_thread.is_some() {
        Target::resolve_thread(current, entry, id)
    } else {
        Target::resolve(current, entry, id)
    }
    .filter(|target| target.owner_bot() == context.bot && target.file() == expected);
    let Some(target) = target else {
        return text("文件不在当前已加载的匹配聊天历史中；请先加载对应历史后再预览。")
            .text_xs()
            .into_element();
    };
    let transfer = state.with(|state| state.transfers.get(&target).cloned());
    let mut panel = view().min_w_0().gap_1();
    if let Some(transfer) = transfer {
        if let Some(error) = transfer.error {
            panel = panel.child(text(error).text_xs());
        } else if !transfer.incoming.complete || transfer.incoming.failed {
            panel = panel.child(
                text(format!(
                    "读取中：{} / {} bytes",
                    transfer.incoming.bytes.len(),
                    expected.size
                ))
                .text_xs(),
            );
        } else if let Some(url) = transfer.incoming.image_data_url() {
            if let Ok(dimensions) = imagesize::blob_size(&transfer.incoming.bytes) {
                let scale = (240.0_f32 / dimensions.width.max(1) as f32)
                    .min(160.0 / dimensions.height.max(1) as f32)
                    .min(1.0);
                panel = panel.child(
                    image(ImageSrc::from(url))
                        .label("Library Bot 文件图片预览")
                        .w(px(dimensions.width as f32 * scale))
                        .h(px(dimensions.height as f32 * scale)),
                );
            }
        } else if let Some(body) = transfer.incoming.text_preview() {
            panel = panel.child(scroll().max_h(px(160.0)).child(plain_text(body)));
        } else {
            panel = panel.child(text("文件已完整校验；此格式不做内联预览。").text_xs());
        }
        panel = panel.child(text("仅内存预览；尚未保存到磁盘。").text_xs());
        let clear_target = target;
        panel = panel.child(crate::action_button(
            "清除文件预览",
            "清除 Library 文件预览",
            move || {
                state.update(|state| {
                    state.transfers.remove(&clear_target);
                });
            },
        ));
    } else {
        let runtime = runtime.clone();
        let expected_context = context.clone();
        panel = panel.child(crate::action_button(
            "读取文件预览",
            "通过共享路径读取 Library 文件",
            move || {
                let current = runtime.snapshot();
                if expected_context.current(&current) {
                    state.update(|state| state.request(&runtime, &current, target.clone()));
                }
            },
        ));
    }
    let notice = state.with(|state| state.notice.clone());
    if !notice.is_empty() {
        panel = panel.child(text(notice).text_xs());
    }
    panel.into_element()
}
