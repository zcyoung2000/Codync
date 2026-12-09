use super::{Client, Config, Message, Runtime, Snapshot, ThreadSelection, json, read_token};
use serde_json::Value;
use std::{
    cell::Cell,
    collections::BTreeMap,
    io::Read as _,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const CHUNK: usize = 384 * 1024;
pub const MAX_FILE: usize = 20 * 1024 * 1024;
const MAX_RESPONSE: usize = 4 * CHUNK / 3 + 4096;
const MAX_REQUESTS: usize = 8;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const LIBRARY_TARGET_CAPACITY: usize = 16;
const LIBRARY_TARGET_TTL: Duration = Duration::from_secs(60);

#[cfg(test)]
#[path = "shared_file_worker_tests.rs"]
mod worker_tests;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SharedFile {
    pub id: String,
    pub name: String,
    pub size: usize,
    pub sha256: String,
}

impl SharedFile {
    pub fn parse(value: &Value) -> Option<Self> {
        let id = value["id"].as_str()?;
        uuid::Uuid::parse_str(id).ok()?;
        let name = value["name"].as_str()?;
        let size = usize::try_from(value["size"].as_u64()?).ok()?;
        let digest = value["sha256"].as_str()?;
        if name.is_empty()
            || name.len() > 200
            || matches!(name, "." | "..")
            || name.contains(['/', '\\', ':'])
            || name.chars().any(char::is_control)
            || size > MAX_FILE
            || digest.len() != 64
            || !digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return None;
        }
        Some(Self {
            id: id.into(),
            name: name.into(),
            size,
            sha256: digest.into(),
        })
    }

    pub fn key(&self, entry: &str) -> String {
        format!("shared:{entry}:{}", self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Target {
    owner_bot: String,
    entry_id: String,
    generation: u64,
    thread: Option<ThreadSelection>,
    origin: TargetOrigin,
    library_updates: Option<(String, u64)>,
    file: SharedFile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TargetOrigin {
    LoadedMain,
    LoadedThread,
    Library,
}

fn identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn files(message: &Message) -> Vec<SharedFile> {
    if message.kind != "agent"
        || message.data["final"] != true
        || message.data["removed"] == true
        || message.data["author"] != message.bot_id
        || !identity(&message.bot_id)
        || !identity(&message.id)
    {
        return Vec::new();
    }
    let Some(rows) = message.data["files"]
        .as_array()
        .filter(|rows| rows.len() <= 32)
    else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(SharedFile::parse)
        .filter(|file| rows.iter().filter(|row| row["id"] == file.id).count() == 1)
        .collect()
}

impl Target {
    pub fn resolve(snapshot: &Snapshot, entry: &str, file: &str) -> Option<Self> {
        if !snapshot.online || snapshot.selected_thread.is_some() {
            return None;
        }
        let message = snapshot
            .messages
            .iter()
            .find(|message| message.id == entry)?;
        if snapshot.selected_bot.as_deref() != Some(&message.bot_id)
            || !snapshot.bots.iter().any(|bot| bot.id == message.bot_id)
        {
            return None;
        }
        Some(Self {
            owner_bot: message.bot_id.clone(),
            entry_id: entry.into(),
            generation: snapshot.history_request_generation,
            thread: None,
            origin: TargetOrigin::LoadedMain,
            library_updates: None,
            file: files(message).into_iter().find(|item| item.id == file)?,
        })
    }

    pub fn resolve_thread(snapshot: &Snapshot, entry: &str, file: &str) -> Option<Self> {
        if !snapshot.online {
            return None;
        }
        let selection = snapshot.selected_thread.clone()?;
        if !identity(&selection.bot_id)
            || !identity(&selection.task_id)
            || !identity(&selection.thread_id)
            || !snapshot.bots.iter().any(|bot| bot.id == selection.bot_id)
        {
            return None;
        }
        let message = snapshot
            .thread_messages
            .iter()
            .find(|message| message.id == entry)?;
        if message.bot_id != selection.thread_id {
            return None;
        }
        Some(Self {
            owner_bot: message.bot_id.clone(),
            entry_id: entry.into(),
            generation: 0,
            thread: Some(selection),
            origin: TargetOrigin::LoadedThread,
            library_updates: None,
            file: files(message).into_iter().find(|item| item.id == file)?,
        })
    }

    pub fn resolve_library(snapshot: &Snapshot, entry: &str, file: SharedFile) -> Option<Self> {
        let owner_bot = snapshot.selected_bot.as_ref()?;
        if !snapshot.online
            || snapshot.selected_thread.is_some()
            || !identity(entry)
            || !snapshot.bots.iter().any(|bot| &bot.id == owner_bot)
        {
            return None;
        }
        let library_updates = Some((
            snapshot.library_updates["session"].as_str()?.to_owned(),
            snapshot.library_updates["through"].as_u64()?,
        ));
        Some(Self {
            owner_bot: owner_bot.clone(),
            entry_id: entry.into(),
            generation: snapshot.history_request_generation,
            thread: None,
            origin: TargetOrigin::Library,
            library_updates,
            file,
        })
    }

    pub fn current(&self, snapshot: &Snapshot) -> bool {
        match self.origin {
            TargetOrigin::LoadedMain => {
                Self::resolve(snapshot, &self.entry_id, &self.file.id).as_ref() == Some(self)
            }
            TargetOrigin::LoadedThread => match &self.thread {
                Some(selection) if snapshot.selected_thread.as_ref() == Some(selection) => {
                    Self::resolve_thread(snapshot, &self.entry_id, &self.file.id).as_ref()
                        == Some(self)
                }
                _ => false,
            },
            TargetOrigin::Library => {
                snapshot.online
                    && snapshot.selected_thread.is_none()
                    && snapshot.selected_bot.as_deref() == Some(self.owner_bot.as_str())
                    && snapshot.history_request_generation == self.generation
                    && snapshot.bots.iter().any(|bot| bot.id == self.owner_bot)
                    && self
                        .library_updates
                        .as_ref()
                        .is_some_and(|(session, through)| {
                            snapshot.library_updates["session"].as_str() == Some(session.as_str())
                                && snapshot.library_updates["through"].as_u64() == Some(*through)
                        })
            }
        }
    }

    pub fn owner_bot(&self) -> &str {
        &self.owner_bot
    }
    pub fn entry_id(&self) -> &str {
        &self.entry_id
    }
    pub fn file(&self) -> &SharedFile {
        &self.file
    }
}

pub struct Chunk {
    pub target: Target,
    pub offset: usize,
    pub value: Value,
}

pub struct Pending {
    receiver: mpsc::Receiver<Result<Chunk, String>>,
    ticket: Cell<Option<Arc<Ticket>>>,
    finished: Cell<bool>,
}

impl Pending {
    pub fn poll(&self) -> Option<Result<Chunk, String>> {
        if self.finished.get() {
            return None;
        }
        let result = match self.receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("文件读取已结束；未自动重试".into()),
        };
        self.finished.set(true);
        self.ticket.take();
        Some(result)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket.take() {
            ticket.cancelled.store(true, Ordering::Release);
        }
    }
}

struct Budget {
    outstanding: AtomicUsize,
    closed: AtomicBool,
}

struct Ticket {
    budget: Arc<Budget>,
    cancelled: AtomicBool,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.budget.outstanding.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Request {
    target: Target,
    offset: usize,
    reply: mpsc::SyncSender<Result<Chunk, String>>,
    ticket: Arc<Ticket>,
    deadline: Instant,
}

struct Service {
    context: Option<(Config, Arc<Mutex<Snapshot>>)>,
    sender: Option<mpsc::SyncSender<Request>>,
    worker: Option<JoinHandle<()>>,
}

type LibraryTargetKey = (String, u64, String, String);

struct CachedLibraryTarget {
    target: Target,
    expires_at: Instant,
}

pub(super) struct Worker {
    service: Mutex<Service>,
    budget: Arc<Budget>,
    library_targets: Mutex<BTreeMap<LibraryTargetKey, CachedLibraryTarget>>,
    timeout: Duration,
}

impl Worker {
    pub(super) fn new(config: Config, state: Arc<Mutex<Snapshot>>) -> Self {
        Self {
            service: Mutex::new(Service {
                context: Some((config, state)),
                sender: None,
                worker: None,
            }),
            budget: Arc::new(Budget {
                outstanding: AtomicUsize::new(0),
                closed: AtomicBool::new(false),
            }),
            library_targets: Mutex::new(BTreeMap::new()),
            timeout: REQUEST_TIMEOUT,
        }
    }

    #[cfg(test)]
    pub(super) fn disabled() -> Self {
        Self {
            service: Mutex::new(Service {
                context: None,
                sender: None,
                worker: None,
            }),
            budget: Arc::new(Budget {
                outstanding: AtomicUsize::new(0),
                closed: AtomicBool::new(true),
            }),
            library_targets: Mutex::new(BTreeMap::new()),
            timeout: REQUEST_TIMEOUT,
        }
    }

    fn cache_library_target(&self, snapshot: &Snapshot, target: Target) -> Result<(), String> {
        if target.origin != TargetOrigin::Library || !target.current(snapshot) {
            return Err("Library file target changed before authorization was retained".into());
        }
        let key = (
            target.owner_bot.clone(),
            target.generation,
            target.entry_id.clone(),
            target.file.id.clone(),
        );
        let now = Instant::now();
        let mut cache = self.library_targets.lock().expect("Library target cache");
        cache.retain(|_, cached| cached.expires_at > now);
        if cache.len() >= LIBRARY_TARGET_CAPACITY && !cache.contains_key(&key) {
            if let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, cached)| cached.expires_at)
                .map(|(key, _)| key.clone())
            {
                cache.remove(&oldest);
            }
        }
        cache.insert(
            key,
            CachedLibraryTarget {
                target,
                expires_at: now + LIBRARY_TARGET_TTL,
            },
        );
        Ok(())
    }

    fn cached_library_target(
        &self,
        snapshot: &Snapshot,
        owner_bot: &str,
        entry_id: &str,
        file_id: &str,
    ) -> Option<Target> {
        let key = (
            owner_bot.to_owned(),
            snapshot.history_request_generation,
            entry_id.to_owned(),
            file_id.to_owned(),
        );
        let now = Instant::now();
        let mut cache = self.library_targets.lock().expect("Library target cache");
        cache.retain(|_, cached| cached.expires_at > now && cached.target.current(snapshot));
        cache.get(&key).map(|cached| cached.target.clone())
    }

    fn submit(&self, target: Target, offset: usize) -> Result<Pending, String> {
        let mut service = self.service.lock().expect("shared file worker");
        if self.budget.closed.load(Ordering::Acquire) {
            return Err("文件读取服务已关闭；未读取".into());
        }
        if self
            .budget
            .outstanding
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < MAX_REQUESTS).then_some(count + 1)
            })
            .is_err()
        {
            return Err("文件读取容量已满；请完成或取消已有读取，未自动重试".into());
        }
        let ticket = Arc::new(Ticket {
            budget: self.budget.clone(),
            cancelled: AtomicBool::new(false),
        });
        if service.sender.is_none() {
            let (config, state) = service.context.take().ok_or("文件读取服务不可用")?;
            let (sender, receiver) = mpsc::sync_channel::<Request>(MAX_REQUESTS);
            let worker = thread::Builder::new()
                .name("codync-nsh-shared-files".into())
                .spawn(move || {
                    while let Ok(request) = receiver.recv() {
                        if request.ticket.cancelled.load(Ordering::Acquire) {
                            continue;
                        }
                        execute(&config, &state, request);
                    }
                })
                .map_err(|_| "文件读取服务无法启动")?;
            service.sender = Some(sender);
            service.worker = Some(worker);
        }
        let (reply, receiver) = mpsc::sync_channel(1);
        service
            .sender
            .as_ref()
            .expect("shared file sender")
            .try_send(Request {
                target,
                offset,
                reply,
                ticket: ticket.clone(),
                deadline: Instant::now() + self.timeout,
            })
            .map_err(|_| "文件读取服务不可用；未自动重试")?;
        Ok(Pending {
            receiver,
            ticket: Cell::new(Some(ticket)),
            finished: Cell::new(false),
        })
    }

    pub(super) fn close(&self) {
        self.budget.closed.store(true, Ordering::Release);
        self.library_targets
            .lock()
            .expect("Library target cache")
            .clear();
        let worker = {
            let mut service = self.service.lock().expect("shared file worker");
            service.context.take();
            service.sender.take();
            service.worker.take()
        };
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.close();
    }
}

impl Runtime {
    pub(crate) fn cached_library_file_target(
        &self,
        snapshot: &Snapshot,
        entry_id: &str,
        file_id: &str,
    ) -> Option<Target> {
        self.0.shared_file_worker.cached_library_target(
            snapshot,
            snapshot.selected_bot.as_deref()?,
            entry_id,
            file_id,
        )
    }

    pub(crate) fn cache_library_file_target(&self, target: Target) -> Result<(), String> {
        let snapshot = self.snapshot();
        self.0
            .shared_file_worker
            .cache_library_target(&snapshot, target)
    }

    pub fn read_shared_file(&self, target: Target, offset: usize) -> Result<Pending, String> {
        let snapshot = self.snapshot();
        if !target.current(&snapshot)
            || offset > target.file.size
            || (offset != 0 && !offset.is_multiple_of(CHUNK))
        {
            return Err("Agent 文件目标已变化、离线或偏移无效；未读取".into());
        }
        if target.origin == TargetOrigin::Library
            && self
                .cached_library_file_target(&snapshot, &target.entry_id, &target.file.id)
                .as_ref()
                != Some(&target)
        {
            return Err("Library 文件授权已过期或失效；请从 offset 0 重新读取".into());
        }
        self.0.shared_file_worker.submit(target, offset)
    }
}

fn execute(config: &Config, state: &Arc<Mutex<Snapshot>>, request: Request) {
    if request.ticket.budget.closed.load(Ordering::Acquire) {
        let _ = request
            .reply
            .send(Err("文件读取服务已关闭；未自动重试".into()));
        return;
    }
    let Some(token) = read_token(config) else {
        let _ = request
            .reply
            .send(Err("读取 Agent 文件前请先连接 Host".into()));
        return;
    };
    respond(config, state, request, &token);
}

fn respond(config: &Config, state: &Arc<Mutex<Snapshot>>, request: Request, token: &str) {
    let result = (|| {
        if !request
            .target
            .current(&state.lock().expect("shared file state"))
        {
            return Err("Agent 文件目标已变化或离线；未读取".into());
        }
        let remaining = request
            .deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or("Agent 文件读取排队超时；未自动重试")?;
        let value = read_chunk(config, token, &request.target, request.offset, remaining)?;
        if request.ticket.budget.closed.load(Ordering::Acquire)
            || request.ticket.cancelled.load(Ordering::Acquire)
        {
            return Err("文件读取已取消或关闭；已丢弃迟到结果".into());
        }
        if !request
            .target
            .current(&state.lock().expect("shared file state"))
        {
            return Err("Agent 文件目标已变化；已丢弃迟到结果".into());
        }
        Ok(Chunk {
            target: request.target,
            offset: request.offset,
            value,
        })
    })();
    let _ = request.reply.send(result);
}

fn read_chunk(
    config: &Config,
    token: &str,
    target: &Target,
    offset: usize,
    timeout: Duration,
) -> Result<Value, String> {
    let endpoint = super::remote::endpoint(&config.base_url).map_err(|_| "文件读取地址无效")?;
    if !super::remote::loopback(&endpoint) {
        return Err("Agent 文件仅通过已连接的本机 Host 读取".into());
    }
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3).min(timeout))
        .timeout(timeout)
        .build()
        .map_err(|_| "文件读取 HTTP 初始化失败")?;
    let response = client
        .post(
            endpoint
                .join("api/readFile")
                .map_err(|_| "文件读取地址无效")?,
        )
        .bearer_auth(token)
        .json(&json!({"entryId":target.entry_id,"fileId":target.file.id,"offset":offset}))
        .send()
        .map_err(|_| "Agent 文件读取失败；请核对连接，不自动重试")?;
    if !response.status().is_success() {
        return Err(format!(
            "Agent 文件读取失败：HTTP {}",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE as u64)
    {
        return Err("Agent 文件响应超出分块预算".into());
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Agent 文件响应不完整")?;
    if bytes.len() > MAX_RESPONSE {
        return Err("Agent 文件响应超出分块预算".into());
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "Agent 文件响应格式无效")?;
    if value["size"].as_u64() != Some(target.file.size as u64)
        || value["data"]
            .as_str()
            .is_none_or(|data| data.len() > 4 * CHUNK / 3)
    {
        return Err("Agent 文件大小或分块元数据无效".into());
    }
    Ok(value)
}
