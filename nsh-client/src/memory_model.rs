use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Context {
    pub bot_id: String,
    pub backend: String,
    pub project_folder: String,
    pub shared_enabled: Option<bool>,
    pub harness_enabled: Option<bool>,
    pub harness_shared: bool,
    pub supported: bool,
    pub memory_rev: Option<u64>,
}

impl Context {
    fn same_selection(&self, other: &Self) -> bool {
        self.bot_id == other.bot_id
            && self.backend == other.backend
            && self.project_folder == other.project_folder
            && self.shared_enabled == other.shared_enabled
            && self.harness_enabled == other.harness_enabled
            && self.harness_shared == other.harness_shared
            && self.supported == other.supported
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Section {
    Shared,
    #[default]
    Bot,
    Dreams,
    Project,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileTarget {
    pub bot_id: String,
    pub shared: bool,
    pub file: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReadKind {
    Memory,
    File {
        target: FileTarget,
        listed_version: i64,
        listed_hash: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadRequest {
    pub request_id: u64,
    pub selection_generation: u64,
    pub bot_id: String,
    pub minimum_memory_rev: Option<u64>,
    pub kind: ReadKind,
}

impl ReadRequest {
    pub fn method(&self) -> &'static str {
        match &self.kind {
            ReadKind::Memory => "memory",
            ReadKind::File { .. } => "memoryFile",
        }
    }

    pub fn body(&self) -> Value {
        match &self.kind {
            ReadKind::Memory => json!({"botId": self.bot_id}),
            ReadKind::File { target, .. } => {
                json!({"botId": self.bot_id, "shared": target.shared, "file": target.file})
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReadResult {
    pub request: ReadRequest,
    pub answer: Result<Value, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub text: String,
    pub author: String,
    pub author_bot: Option<String>,
    pub updated_at: i64,
    pub state: String,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layer {
    pub entries: Vec<Entry>,
    pub used: u64,
    pub cap: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note {
    pub name: String,
    pub description: Option<String>,
    pub tokens: u64,
    pub deleted: bool,
    pub version: i64,
    pub hash: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NoteLayer {
    pub files: Vec<Note>,
    pub folder: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Files {
    pub yours: NoteLayer,
    pub bot: NoteLayer,
    pub cap: u64,
    pub folder_cap: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DreamFile {
    pub name: String,
    pub shared: bool,
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Dream {
    pub id: i64,
    pub at: i64,
    pub undone: bool,
    pub added: Vec<String>,
    pub archived: Vec<String>,
    pub files: Vec<DreamFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectMemory {
    pub path: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MemoryView {
    pub shared: bool,
    pub yours: Layer,
    pub bot: Layer,
    pub files: Option<Files>,
    pub dreams: Vec<Dream>,
    pub project: Option<ProjectMemory>,
    pub memory_rev: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Version {
    pub id: i64,
    pub content: Option<String>,
    pub author: String,
    pub author_bot: Option<String>,
    pub cause: String,
    pub at: i64,
    pub rev: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileDetail {
    pub target: FileTarget,
    pub content: Option<String>,
    pub hash: Option<String>,
    pub path: String,
    pub versions: Vec<Version>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub context: Option<Context>,
    pub online: bool,
    pub active: bool,
    pub section: Section,
    pub info: Option<crate::memory_info::Kind>,
    pub view: Option<MemoryView>,
    pub selected_file: Option<FileTarget>,
    pub detail: Option<FileDetail>,
    pub selected_version: Option<i64>,
    pub error: Option<String>,
    pub detail_error: Option<String>,
    pub pending_memory: Option<ReadRequest>,
    pub pending_file: Option<ReadRequest>,
    generation: u64,
    next_request: u64,
    revision_floor: Option<u64>,
    needs_refresh: bool,
}

impl State {
    pub fn observe(
        &mut self,
        context: Option<Context>,
        online: bool,
        active: bool,
    ) -> Option<ReadRequest> {
        let changed = match (&self.context, &context) {
            (Some(previous), Some(next)) => !previous.same_selection(next),
            (None, None) => false,
            _ => true,
        };
        let boundary = changed || self.online != online || self.active != active;
        if boundary {
            self.generation = self.generation.saturating_add(1);
            self.info = None;
            self.clear_data();
            self.needs_refresh = true;
            if changed {
                let same_bot = self.context.as_ref().map(|value| &value.bot_id)
                    == context.as_ref().map(|value| &value.bot_id);
                if !same_bot {
                    self.section = Section::Bot;
                }
                let next_floor = context.as_ref().and_then(|value| value.memory_rev);
                self.revision_floor = if same_bot {
                    self.revision_floor.max(next_floor)
                } else {
                    next_floor
                };
            }
        }
        if let Some(revision) = context.as_ref().and_then(|value| value.memory_rev)
            && self
                .revision_floor
                .is_none_or(|previous| revision > previous)
        {
            self.revision_floor = Some(revision);
            self.clear_data();
            self.needs_refresh = true;
        }
        self.context = context;
        self.online = online;
        self.active = active;
        if active && online && self.needs_refresh {
            self.refresh()
        } else {
            None
        }
    }

    fn clear_data(&mut self) {
        self.view = None;
        self.pending_memory = None;
        self.error = None;
        self.close_file();
    }

    pub fn can_read(&self) -> bool {
        self.online
            && self.active
            && self
                .context
                .as_ref()
                .is_some_and(|context| context.supported)
    }

    pub fn refresh(&mut self) -> Option<ReadRequest> {
        if !self.can_read() || self.pending_memory.is_some() {
            return None;
        }
        self.clear_data();
        self.needs_refresh = false;
        let request = self.request(ReadKind::Memory)?;
        self.pending_memory = Some(request.clone());
        Some(request)
    }

    fn request(&mut self, kind: ReadKind) -> Option<ReadRequest> {
        let context = self.context.as_ref()?;
        let Some(next) = self.next_request.checked_add(1) else {
            self.error = Some("Memory 请求序号已耗尽，请重新打开应用。".into());
            return None;
        };
        self.next_request = next;
        Some(ReadRequest {
            request_id: next,
            selection_generation: self.generation,
            bot_id: context.bot_id.clone(),
            minimum_memory_rev: self.revision_floor,
            kind,
        })
    }

    pub fn choose_section(&mut self, section: Section) -> Option<ReadRequest> {
        self.info = None;
        self.close_file();
        self.section = section;
        if section == Section::Project {
            self.refresh()
        } else {
            None
        }
    }

    pub fn open_file(&mut self, shared: bool, name: &str) -> Option<ReadRequest> {
        if !self.can_read() || self.pending_memory.is_some() {
            return None;
        }
        let context = self.context.as_ref()?;
        let view = self.view.as_ref()?;
        let files = view.files.as_ref()?;
        let layer = if shared { &files.yours } else { &files.bot };
        let note = layer
            .files
            .iter()
            .find(|note| !note.deleted && note.name == name)?;
        let target = FileTarget {
            bot_id: context.bot_id.clone(),
            shared,
            file: note.name.clone(),
        };
        let kind = ReadKind::File {
            target: target.clone(),
            listed_version: note.version,
            listed_hash: note.hash.clone(),
        };
        self.close_file();
        let request = self.request(kind)?;
        self.selected_file = Some(target);
        self.pending_file = Some(request.clone());
        Some(request)
    }

    pub fn close_file(&mut self) {
        self.selected_file = None;
        self.pending_file = None;
        self.detail = None;
        self.detail_error = None;
        self.selected_version = None;
    }

    pub fn choose_version(&mut self, id: Option<i64>) {
        if id.is_none()
            || self
                .detail
                .as_ref()
                .is_some_and(|detail| detail.versions.iter().any(|version| Some(version.id) == id))
        {
            self.selected_version = id;
        }
    }

    pub fn apply(&mut self, result: ReadResult) -> bool {
        let request = result.request;
        if !self.can_read()
            || request.selection_generation != self.generation
            || self.context.as_ref().map(|value| &value.bot_id) != Some(&request.bot_id)
        {
            return false;
        }
        match &request.kind {
            ReadKind::Memory if self.pending_memory.as_ref() == Some(&request) => {
                self.pending_memory = None;
                let parsed = result
                    .answer
                    .and_then(|value| MemoryView::parse(&value, &request.bot_id));
                match parsed {
                    Ok(view)
                        if self
                            .revision_floor
                            .is_none_or(|floor| view.memory_rev >= floor)
                            && request
                                .minimum_memory_rev
                                .is_none_or(|floor| view.memory_rev >= floor) =>
                    {
                        self.revision_floor = Some(view.memory_rev);
                        if self.section == Section::Project && view.project.is_none() {
                            self.section = Section::Bot;
                        }
                        self.view = Some(view);
                        self.error = None;
                    }
                    Ok(_) => self.error = Some("Memory 结果早于当前修订号；请刷新后重试。".into()),
                    Err(error) => self.error = Some(error),
                }
                true
            }
            ReadKind::File {
                target,
                listed_version,
                listed_hash,
            } if self.pending_file.as_ref() == Some(&request)
                && self.selected_file.as_ref() == Some(target) =>
            {
                self.pending_file = None;
                let still_current = self.view.as_ref().is_some_and(|view| {
                    Some(view.memory_rev) == request.minimum_memory_rev
                        && Some(view.memory_rev) == self.revision_floor
                });
                if !still_current {
                    self.detail_error =
                        Some("Memory 修订号已变化，请刷新列表后重新打开笔记。".into());
                    return true;
                }
                let parsed = result.answer.and_then(|value| {
                    FileDetail::parse(&value, target, *listed_version, listed_hash)
                });
                match parsed {
                    Ok(detail) => {
                        self.detail = Some(detail);
                        self.detail_error = None;
                    }
                    Err(error) => self.detail_error = Some(error),
                }
                true
            }
            _ => false,
        }
    }
}

impl MemoryView {
    pub fn parse(value: &Value, bot_id: &str) -> Result<Self, String> {
        let files = match value.get("files") {
            None | Some(Value::Null) => None,
            Some(files) => Some(Files {
                yours: parse_notes(&files["yours"], None)?,
                bot: parse_notes(&files["bot"], Some(bot_id))?,
                cap: unsigned(files, "cap")?,
                folder_cap: unsigned(files, "folderCap")?,
            }),
        };
        let dreams = array(value, "dreams")?
            .iter()
            .map(|dream| {
                if string(dream, "bot")? != bot_id {
                    return Err("Dreams 的 Bot 身份不匹配。".into());
                }
                let files = match dream.get("files") {
                    None => Vec::new(),
                    Some(Value::Array(files)) => files
                        .iter()
                        .map(|file| {
                            Ok(DreamFile {
                                name: string(file, "name")?,
                                shared: boolean(file, "shared")?,
                                version: integer(file, "version")?,
                            })
                        })
                        .collect::<Result<Vec<_>, String>>()?,
                    _ => return Err("Dreams 文件列表格式无效。".into()),
                };
                Ok(Dream {
                    id: integer(dream, "id")?,
                    at: integer(dream, "at")?,
                    undone: boolean(dream, "undone")?,
                    added: changes(dream, "added")?,
                    archived: changes(dream, "archived")?,
                    files,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let project = match value.get("projectMemory") {
            None | Some(Value::Null) => None,
            Some(project) => Some(ProjectMemory {
                path: string(project, "path")?,
                text: string(project, "text")?,
            }),
        };
        Ok(Self {
            shared: boolean(value, "shared")?,
            yours: parse_layer(&value["yours"], None)?,
            bot: parse_layer(&value["bot"], Some(bot_id))?,
            files,
            dreams,
            project,
            memory_rev: unsigned(value, "memoryRev")?,
        })
    }
}

impl FileDetail {
    fn parse(
        value: &Value,
        target: &FileTarget,
        listed_version: i64,
        listed_hash: &str,
    ) -> Result<Self, String> {
        if string(value, "file")? != target.file || boolean(value, "shared")? != target.shared {
            return Err("Memory 笔记响应的文件或层身份不匹配。".into());
        }
        let content = nullable_string(value, "content")?;
        let hash = nullable_string(value, "hash")?;
        match (&content, &hash) {
            (Some(content), Some(hash)) => {
                if format!("{:x}", Sha256::digest(content.as_bytes())) != *hash {
                    return Err("Memory 笔记内容与 Host hash 不匹配。".into());
                }
                if hash != listed_hash {
                    return Err("笔记已在列表加载后变化；请刷新 Memory 后重新打开。".into());
                }
            }
            (None, None) => {}
            _ => return Err("Memory 笔记内容与删除状态不一致。".into()),
        }
        let values = array(value, "versions")?;
        if values.len() > 20 {
            return Err("Memory 笔记版本列表超过官方接口的 20 条上限。".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut versions = values
            .iter()
            .map(|version| {
                check_owner(
                    version,
                    "bot",
                    (!target.shared).then_some(target.bot_id.as_str()),
                )?;
                if string(version, "name")? != target.file {
                    return Err("Memory 历史版本的文件身份不匹配。".into());
                }
                let id = integer(version, "id")?;
                if !ids.insert(id) {
                    return Err("Memory 历史版本序号重复。".into());
                }
                Ok(Version {
                    id,
                    content: nullable_string(version, "content")?,
                    author: string(version, "author")?,
                    author_bot: nullable_string(version, "authorBot")?,
                    cause: string(version, "cause")?,
                    at: integer(version, "at")?,
                    rev: unsigned(version, "rev")?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        versions.sort_by(|left, right| right.id.cmp(&left.id));
        if content.is_some()
            && !versions
                .iter()
                .any(|version| version.id == listed_version && version.content == content)
        {
            return Err("笔记当前版本与列表版本不一致；请刷新 Memory。".into());
        }
        Ok(Self {
            target: target.clone(),
            content,
            hash,
            path: string(value, "path")?,
            versions,
        })
    }
}

fn parse_layer(value: &Value, owner: Option<&str>) -> Result<Layer, String> {
    let entries = array(value, "entries")?
        .iter()
        .map(|entry| {
            check_owner(entry, "bot", owner)?;
            Ok(Entry {
                text: string(entry, "text")?,
                author: string(entry, "author")?,
                author_bot: nullable_string(entry, "authorBot")?,
                updated_at: integer(entry, "updatedAt")?,
                state: string(entry, "state")?,
                evidence: array(entry, "evidence")?
                    .iter()
                    .map(|value| {
                        value
                            .as_str()
                            .map(str::to_owned)
                            .ok_or_else(|| "Memory 来源格式无效。".into())
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Layer {
        entries,
        used: unsigned(value, "used")?,
        cap: unsigned(value, "cap")?,
    })
}

fn parse_notes(value: &Value, owner: Option<&str>) -> Result<NoteLayer, String> {
    let mut names = std::collections::BTreeSet::new();
    let files = array(value, "files")?
        .iter()
        .map(|file| {
            check_owner(file, "bot", owner)?;
            let name = string(file, "name")?;
            if name.is_empty() || !names.insert(name.clone()) {
                return Err("Memory 笔记名称为空或重复。".into());
            }
            Ok(Note {
                name,
                description: nullable_string(file, "description")?,
                tokens: unsigned(file, "tokens")?,
                deleted: boolean(file, "deleted")?,
                version: integer(file, "version")?,
                hash: string(file, "hash")?,
                updated_at: integer(file, "updatedAt")?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(NoteLayer {
        files,
        folder: string(value, "folder")?,
    })
}

fn changes(value: &Value, key: &str) -> Result<Vec<String>, String> {
    array(value, key)?
        .iter()
        .map(|change| string(change, "text"))
        .collect()
}

fn check_owner(value: &Value, key: &str, expected: Option<&str>) -> Result<(), String> {
    if nullable_string(value, key)?.as_deref() != expected {
        return Err("Memory 内容所属 Bot 或共享层不匹配。".into());
    }
    Ok(())
}

fn string(value: &Value, key: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("Memory 响应缺少文本字段 {key}；请检查 Host 版本。"))
}

fn nullable_string(value: &Value, key: &str) -> Result<Option<String>, String> {
    match value.get(key) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        _ => Err(format!("Memory 响应字段 {key} 格式无效。")),
    }
}

fn unsigned(value: &Value, key: &str) -> Result<u64, String> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("Memory 响应字段 {key} 不是有效非负数。"))
}

fn integer(value: &Value, key: &str) -> Result<i64, String> {
    value
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("Memory 响应字段 {key} 不是有效整数。"))
}

fn boolean(value: &Value, key: &str) -> Result<bool, String> {
    value
        .get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("Memory 响应字段 {key} 不是有效开关。"))
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("Memory 响应缺少列表 {key}；请升级 Host 后重试。"))
}

#[cfg(test)]
#[path = "memory_model_tests.rs"]
mod tests;
