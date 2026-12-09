//! Codync host integration for the NSH client.
//!
//! This is deliberately a Rust integration boundary rather than a translation of the
//! Electron bridge. It speaks the official host's existing loopback API and SSE wire
//! protocol, so the Rust codync-host remains the source of truth.

#[cfg(test)]
mod bot_action_tests;
pub mod bot_config_read;
#[cfg(test)]
mod bot_config_read_tests;
pub mod bridge;
mod host_launch;
pub mod main_history;
#[cfg(test)]
mod main_history_tests;
pub mod memory_reads;
pub mod reaction_actions;
pub mod remote;
pub mod routine_webhooks;
#[cfg(test)]
mod send_receipt_runtime_tests;
pub mod send_receipts;
pub mod shared_files;
#[cfg(test)]
mod shared_files_tests;
pub mod thread_actions;
pub use remote::lifecycle::HostBind;
pub use remote::runtime::{RemoteOperation, RemoteRuntime, RemoteSnapshot};

use base64::Engine as _;
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command as ProcessCommand, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct BotSummary {
    pub id: String,
    pub name: String,
    pub backend: String,
    pub status: String,
    pub activity: String,
    pub unread: i64,
    /// Full official bot config/settings payload from the Host roster event.
    pub config: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ThreadSelection {
    pub bot_id: String,
    pub task_id: String,
    pub thread_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub id: String,
    pub bot_id: String,
    pub seq: i64,
    pub rev: Option<i64>,
    pub kind: String,
    pub text: String,
    pub status: String,
    /// Complete Host entry payload: decisions, approval options, files, reactions and thread metadata.
    pub data: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UploadFile {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub host_status: String,
    pub host_version: String,
    pub computer_id: Option<String>,
    pub computer_name: Option<String>,
    pub computer_identity_generation: u64,
    /// Only true for the child spawned by this Runtime; an existing service is never owned.
    pub host_owned: bool,
    /// None means an external/unknown Host. Phone mode is an explicit, session-only choice.
    pub host_bind: Option<HostBind>,
    /// Produced by the independent account/Cloud/Channel worker; credentials never enter this state.
    pub remote: RemoteSnapshot,
    pub revision: i64,
    pub library_updates: Value,
    pub catch_up_remaining: i64,
    pub pending_revision: i64,
    pub online: bool,
    pub bots: Vec<BotSummary>,
    pub selected_bot: Option<String>,
    pub history_request_generation: u64,
    pub main_history: main_history::MainHistory,
    pub main_history_updates: main_history::UpdateJournal,
    pub messages: Vec<Message>,
    /// All selected-chat entries, including live ACP/tool updates, for the Trace drawer.
    pub trace_messages: Vec<Message>,
    pub selected_thread: Option<ThreadSelection>,
    pub thread_messages: Vec<Message>,
    pub thread_history_removed: Option<BTreeSet<String>>,
    pub thread_title: String,
    pub thread_status: String,
    pub task_attention: Option<thread_actions::TaskAttention>,
    pub task_attention_actions: BTreeMap<String, u64>,
    pub send_result_id: u64,
    pub send_succeeded: bool,
    /// Per-request send outcomes remain available until the UI acknowledges them.
    pub send_results: BTreeMap<u64, bool>,
    pub send_receipts: BTreeMap<u64, SendReceipt>,
    pub api_action_result_id: u64,
    pub api_action_result_label: String,
    pub api_action_receipts: BTreeMap<u64, ApiActionReceipt>,
    pub api_action_reservations: BTreeSet<u64>,
    pub bot_config_reads: BTreeMap<u64, Result<bot_config_read::Observation, String>>,
    /// Prevents concurrent reads and rotations for the same saved Routine.
    pub routine_webhook_operations_pending: BTreeSet<(String, String)>,
    pub routine_webhook_rotation_uncertain: BTreeSet<(String, String)>,
    pub reaction_actions: reaction_actions::Channel,
    pub notice: String,
    /// Whether the last accepted user message has reached a final agent reply.
    pub response_state: String,
    pub response_bot_id: Option<String>,
    pub response_after_seq: i64,
    /// JSON payloads fetched from the official Host API for the non-chat desktop pages.
    /// The UI renders these as typed domain panels incrementally instead of duplicating Host logic.
    pub page_data: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiActionReceipt {
    pub id: u64,
    pub label: String,
    pub target_bot_id: Option<String>,
    pub outcome: ApiActionOutcome,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiActionOutcome {
    Succeeded,
    Rejected,
    NotSent,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendOutcome {
    Sending,
    Sent,
    NotSent,
    Rejected,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendReceipt {
    pub id: u64,
    pub bot_id: String,
    pub nonce: String,
    pub entry_id: Option<String>,
    pub outcome: SendOutcome,
}

pub const MAX_TRACKED_API_ACTIONS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiActionAdmissionError {
    CapacityReached,
}

impl ApiActionAdmissionError {
    pub fn message(self) -> &'static str {
        match self {
            Self::CapacityReached => {
                "待确认操作过多；已有结果尚未确认。本次请求未发送，草稿已保留。"
            }
        }
    }
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            host_status: "正在连接 Codync Host…".into(),
            host_version: String::new(),
            computer_id: None,
            computer_name: None,
            computer_identity_generation: 0,
            host_owned: false,
            host_bind: None,
            remote: RemoteSnapshot::default(),
            revision: 0,
            library_updates: json!({"session": uuid::Uuid::new_v4().to_string(), "through": 0, "records": []}),
            catch_up_remaining: 0,
            pending_revision: 0,
            online: false,
            bots: Vec::new(),
            selected_bot: None,
            history_request_generation: 0,
            main_history: main_history::MainHistory::default(),
            main_history_updates: main_history::UpdateJournal::default(),
            messages: Vec::new(),
            trace_messages: Vec::new(),
            selected_thread: None,
            thread_messages: Vec::new(),
            thread_history_removed: None,
            thread_title: String::new(),
            thread_status: String::new(),
            task_attention: None,
            task_attention_actions: BTreeMap::new(),
            send_result_id: 0,
            send_succeeded: false,
            send_results: BTreeMap::new(),
            send_receipts: BTreeMap::new(),
            api_action_result_id: 0,
            api_action_result_label: String::new(),
            api_action_receipts: BTreeMap::new(),
            api_action_reservations: BTreeSet::new(),
            bot_config_reads: BTreeMap::new(),
            routine_webhook_operations_pending: BTreeSet::new(),
            routine_webhook_rotation_uncertain: BTreeSet::new(),
            reaction_actions: reaction_actions::Channel::default(),
            notice: "使用官方 Rust codync-host；可通过环境变量覆盖地址和 Token。".into(),
            response_state: "idle".into(),
            response_bot_id: None,
            response_after_seq: 0,
            page_data: BTreeMap::new(),
        }
    }
}

#[derive(Clone)]
struct Config {
    base_url: String,
    port: u16,
    host_bin: String,
    token_path: PathBuf,
}

impl Config {
    fn from_env() -> Self {
        let port = env::var("CODYNC_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(19_222);
        let base_url =
            env::var("CODYNC_URL").unwrap_or_else(|_| format!("http://127.0.0.1:{port}"));
        let token_path = env::var("CODYNC_TOKEN_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                env::var_os("CODYNC_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| dirs_home().join(".codync"))
                    .join("token")
            });
        Self {
            base_url,
            port,
            host_bin: host_launch::binary(&dirs_home())
                .to_string_lossy()
                .into_owned(),
            token_path,
        }
    }
}

fn dirs_home() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[derive(Clone)]
pub struct Runtime(Arc<RuntimeCore>);

struct RuntimeCore {
    state: Arc<Mutex<Snapshot>>,
    commands: mpsc::Sender<Command>,
    shared_file_worker: shared_files::Worker,
    next_send_id: AtomicU64,
    next_api_action_id: AtomicU64,
    remote: RemoteRuntime,
    host_process: Arc<HostProcess>,
    shutdown: Arc<std::sync::atomic::AtomicBool>,
    send_receipt_store: Arc<Mutex<send_receipts::Store>>,
    memory_read_permits: Arc<AtomicUsize>,
    routine_webhook_permits: Arc<AtomicUsize>,
}

struct RoutineWebhookOperationGuard {
    state: Arc<Mutex<Snapshot>>,
    target: Option<(String, String)>,
    rotating: bool,
    uncertain: bool,
}

impl RoutineWebhookOperationGuard {
    fn new(state: Arc<Mutex<Snapshot>>, target: Option<(String, String)>, rotating: bool) -> Self {
        Self {
            state,
            target,
            rotating,
            uncertain: true,
        }
    }

    fn resolve(&mut self, uncertain: bool) {
        self.uncertain = uncertain;
    }
}

impl Drop for RoutineWebhookOperationGuard {
    fn drop(&mut self) {
        let Some(target) = self.target.take() else {
            return;
        };
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.routine_webhook_operations_pending.remove(&target);
        if self.rotating && self.uncertain {
            state.routine_webhook_rotation_uncertain.insert(target);
        }
    }
}

#[cfg(test)]
fn test_send_receipt_store() -> Arc<Mutex<send_receipts::Store>> {
    let path = std::env::temp_dir().join(format!(
        "codync-nsh-test-receipts-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock")
            .as_nanos()
    ));
    Arc::new(Mutex::new(send_receipts::Store::open(path).0))
}

struct HostProcess(Mutex<Option<Child>>);

enum Command {
    Refresh,
    Select(String),
    Send {
        id: u64,
        text: String,
        files: Vec<UploadFile>,
        options: Value,
    },
    SaveUpload {
        bot_id: String,
        upload_id: String,
        name: String,
        destination: PathBuf,
    },
    PreviewUpload {
        bot_id: String,
        upload_id: String,
        name: String,
    },
    LoadPage {
        page: String,
        body: Value,
    },
    LoadOlder(main_history::OlderRequest),
    LoadThread(ThreadSelection),
    LoadThreadAttention(ThreadSelection),
    ThreadAttentionAction {
        id: u64,
        target: ThreadSelection,
        method: String,
        body: Value,
    },
    SendThread {
        id: u64,
        text: String,
        files: Vec<UploadFile>,
        thread: ThreadSelection,
    },
    SendPrepared {
        id: u64,
        text: String,
        thread: Option<ThreadSelection>,
        options: Value,
    },
    StartThread {
        bot_id: Option<String>,
        text: String,
    },
    AcknowledgeSend(u64),
    Api {
        method: String,
        body: Value,
        label: String,
    },
    TrackedApi {
        id: u64,
        method: String,
        body: Value,
        label: String,
    },
    AcknowledgeApiAction(u64),
    Reaction(reaction_actions::Request),
    AcknowledgeReaction(u64),
    ReadBotConfiguration {
        id: u64,
        bot_id: String,
    },
    ReadMemory {
        request: memory_reads::Request,
        reply: mpsc::Sender<memory_reads::Reply>,
        slot: Arc<memory_reads::Slot>,
    },
    RoutineWebhook {
        request: routine_webhooks::Request,
        reply: mpsc::Sender<routine_webhooks::Reply>,
        slot: Arc<routine_webhooks::Slot>,
    },
    StartHost,
    SetHostBind(HostBind),
    StopHost,
    Shutdown,
}

impl Drop for RuntimeCore {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.remote.close();
        let _ = self.commands.send(Command::Shutdown);
        self.shared_file_worker.close();
        terminate_owned_host(&self.host_process);
    }
}

impl Runtime {
    pub fn start() -> Self {
        Self::start_with_config(Config::from_env(), send_receipts::storage_path())
    }

    fn start_with_config(config: Config, receipt_path: PathBuf) -> Self {
        let (send_receipt_store, send_receipts, receipt_error) =
            send_receipts::Store::open(receipt_path);
        let next_send_id = send_receipt_store.next_id();
        let send_receipt_store = Arc::new(Mutex::new(send_receipt_store));
        let notice = receipt_error
            .map(|error| format!("无法使用本地发送回执；本次不会发送消息。{error}"))
            .unwrap_or_default();
        let initial = Snapshot {
            send_receipts,
            notice,
            ..Snapshot::default()
        };
        let state = Arc::new(Mutex::new(initial));
        let (commands, receiver) = mpsc::channel();
        let remote = RemoteRuntime::configured(config.base_url.clone(), config.token_path.clone());
        let host_process = Arc::new(HostProcess(Mutex::new(None)));
        let shutdown = Arc::new(std::sync::atomic::AtomicBool::new(false));

        {
            let state = Arc::clone(&state);
            let config = config.clone();
            let host_process = Arc::clone(&host_process);
            let send_receipt_store = Arc::clone(&send_receipt_store);
            let command_shutdown = Arc::clone(&shutdown);
            thread::Builder::new()
                .name("codync-nsh-commands".into())
                .spawn(move || {
                    command_loop_guarded(
                        config,
                        state,
                        host_process,
                        receiver,
                        send_receipt_store,
                        Some(command_shutdown),
                    )
                })
                .expect("start Codync NSH command worker");
        }
        {
            let state = Arc::clone(&state);
            let config = config.clone();
            let commands = commands.clone();
            let shutdown = Arc::clone(&shutdown);
            let send_receipt_store = Arc::clone(&send_receipt_store);
            thread::Builder::new()
                .name("codync-nsh-events".into())
                .spawn(move || event_loop(config, state, commands, shutdown, send_receipt_store))
                .expect("start Codync NSH events worker");
        }

        Self(Arc::new(RuntimeCore {
            shared_file_worker: shared_files::Worker::new(config, state.clone()),
            state,
            commands,
            next_send_id: AtomicU64::new(next_send_id),
            next_api_action_id: AtomicU64::new(1),
            remote,
            host_process,
            shutdown,
            send_receipt_store,
            memory_read_permits: Arc::new(AtomicUsize::new(0)),
            routine_webhook_permits: Arc::new(AtomicUsize::new(0)),
        }))
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = self.0.state.lock().expect("Codync NSH state lock").clone();
        snapshot.remote = self.0.remote.snapshot();
        snapshot
    }

    pub fn restore_uncertain_routine_webhook_rotations(
        &self,
        rotations: BTreeSet<(String, String)>,
    ) {
        self.0
            .state
            .lock()
            .expect("Codync NSH state lock")
            .routine_webhook_rotation_uncertain
            .extend(rotations);
    }

    /// Nonblocking account/phone/Cloud/Channel boundary. Submit operations, then consume
    /// snapshot().remote.replies[id] and acknowledge it. Browser and pairing capabilities
    /// are display-only; never log/persist the snapshot's contents.
    pub fn remote(&self) -> &RemoteRuntime {
        &self.0.remote
    }

    pub fn refresh(&self) {
        let _ = self.0.commands.send(Command::Refresh);
    }

    pub fn select(&self, bot_id: String) {
        let _ = self.0.commands.send(Command::Select(bot_id));
    }

    pub fn send(&self, text: String) -> u64 {
        self.send_with_files(text, Vec::new())
    }

    pub fn send_with_files(&self, text: String, files: Vec<UploadFile>) -> u64 {
        self.send_with_reply(text, files, None)
    }

    /// Capture the destination before enqueueing; a later selection cannot redirect a send.
    pub fn send_with_reply(
        &self,
        text: String,
        files: Vec<UploadFile>,
        reply_to: Option<Value>,
    ) -> u64 {
        self.send_with_reply_to(text, files, reply_to, self.snapshot().selected_bot)
    }

    fn send_with_reply_to(
        &self,
        text: String,
        files: Vec<UploadFile>,
        reply_to: Option<Value>,
        bot_id: Option<String>,
    ) -> u64 {
        let id =
            match self
                .0
                .next_send_id
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                    next.checked_add(1)
                }) {
                Ok(id) if id > 0 => id,
                _ => {
                    self.0.state.lock().expect("state lock").notice =
                        "发送请求 ID 已耗尽；本次未发送。".into();
                    return 0;
                }
            };
        let options = json!({"botId": bot_id, "replyTo": reply_to});
        let _ = self.0.commands.send(Command::Send {
            id,
            text,
            files,
            options,
        });
        id
    }

    /// Confirm one persisted Unknown receipt against an exact user entry already loaded from
    /// Host history. This operation never sends or retries a request.
    pub fn confirm_unknown_send(&self, request_id: u64, bot_id: &str, entry_id: &str) -> bool {
        let mut current = self.0.state.lock().expect("Codync NSH state lock");
        let Some(receipt) = current.send_receipts.get(&request_id).cloned() else {
            return false;
        };
        if receipt.outcome != SendOutcome::Unknown || receipt.bot_id != bot_id {
            return false;
        }
        let entry_matches = current
            .messages
            .iter()
            .chain(current.trace_messages.iter())
            .chain(current.thread_messages.iter())
            .any(|message| {
                message.id == entry_id
                    && message.bot_id == bot_id
                    && message.kind == "user"
                    && message.data["removed"] != true
                    && message.data["clientNonce"].as_str() == Some(receipt.nonce.as_str())
            });
        if !entry_matches
            || receipt
                .entry_id
                .as_deref()
                .is_some_and(|existing| existing != entry_id)
        {
            return false;
        }
        let mut candidate = current.send_receipts.clone();
        let receipt = candidate
            .get_mut(&request_id)
            .expect("receipt was checked above");
        receipt.outcome = SendOutcome::Sent;
        receipt.entry_id = Some(entry_id.to_owned());
        let mut store = self
            .0
            .send_receipt_store
            .lock()
            .expect("send receipt store lock");
        if let Err(error) = store.persist(&candidate) {
            current.notice = format!("核对结果未能安全保存；状态保持 Unknown。{error}");
            return false;
        }
        current.send_receipts = candidate;
        current.send_results.insert(request_id, true);
        if current.send_result_id == request_id
            && current.response_state == "unknown"
            && current.response_bot_id.as_deref() == Some(bot_id)
        {
            current.response_state = "thinking".into();
            current.notice = "已通过指定 Host 历史项确认送达；未重发消息。".into();
        }
        true
    }

    pub fn save_upload(
        &self,
        bot_id: String,
        upload_id: String,
        name: String,
        destination: PathBuf,
    ) {
        let _ = self.0.commands.send(Command::SaveUpload {
            bot_id,
            upload_id,
            name,
            destination,
        });
    }

    pub fn preview_upload(&self, bot_id: String, upload_id: String, name: String) {
        let _ = self.0.commands.send(Command::PreviewUpload {
            bot_id,
            upload_id,
            name,
        });
    }

    /// Load a page through the official Host API. The JSON is retained in the snapshot so
    /// the native UI can render typed panels without moving agent business logic out of Host.
    pub fn load_page(&self, page: impl Into<String>, body: Value) {
        let _ = self.0.commands.send(Command::LoadPage {
            page: page.into(),
            body,
        });
    }

    pub fn load_older(&self) -> bool {
        main_history::enqueue(&self.0.state, None, |request| {
            self.0.commands.send(Command::LoadOlder(request)).is_ok()
        })
    }

    pub fn load_older_for(&self, bot_id: &str, generation: u64) -> bool {
        main_history::enqueue(&self.0.state, Some((bot_id, generation)), |request| {
            self.0.commands.send(Command::LoadOlder(request)).is_ok()
        })
    }

    pub fn load_thread(&self, bot_id: String, task_id: String, thread_id: String) {
        let _ = self.0.commands.send(Command::LoadThread(ThreadSelection {
            bot_id,
            task_id,
            thread_id,
        }));
    }

    pub fn send_to_thread(
        &self,
        text: String,
        files: Vec<UploadFile>,
        thread: ThreadSelection,
    ) -> u64 {
        let id =
            match self
                .0
                .next_send_id
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                    next.checked_add(1)
                }) {
                Ok(id) if id > 0 => id,
                _ => {
                    self.0.state.lock().expect("state lock").notice =
                        "发送请求 ID 已耗尽；本次未发送。".into();
                    return 0;
                }
            };
        let _ = self.0.commands.send(Command::SendThread {
            id,
            text,
            files,
            thread,
        });
        id
    }

    fn send_prepared(
        &self,
        text: String,
        uploads: Vec<String>,
        reply: Option<Value>,
        thread: Option<ThreadSelection>,
        owner: String,
    ) -> u64 {
        let Ok(id) = self
            .0
            .next_send_id
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                next.checked_add(1)
            })
        else {
            return 0;
        };
        if id == 0 {
            return 0;
        }
        let options =
            json!({"botId":owner,"stagedUploads":uploads,"replyTo":reply,"prepared":true});
        if let Err(error) = self.0.commands.send(Command::SendPrepared {
            id,
            text,
            thread,
            options,
        }) {
            bridge::cancel_queued(error.0, &self.0.state, &self.0.send_receipt_store);
        }
        id
    }

    pub fn load_thread_attention(&self, target: ThreadSelection) {
        let _ = self.0.commands.send(Command::LoadThreadAttention(target));
    }

    pub fn respond_thread_attention(
        &self,
        target: ThreadSelection,
        method: String,
        body: Value,
    ) -> Result<u64, ApiActionAdmissionError> {
        let id = self.0.next_api_action_id.fetch_add(1, Ordering::Relaxed);
        {
            let mut current = self.0.state.lock().expect("state lock");
            if let Err(error) = reserve_api_action_receipt(&mut current, id) {
                current.notice = error.message().into();
                return Err(error);
            }
        }
        let bot_id = target.bot_id.clone();
        if self
            .0
            .commands
            .send(Command::ThreadAttentionAction {
                id,
                target,
                method,
                body,
            })
            .is_err()
        {
            let mut current = self.0.state.lock().expect("state lock");
            insert_api_action_receipt(
                &mut current,
                id,
                "处理线程待办".into(),
                Some(bot_id),
                ApiActionOutcome::NotSent,
                "处理线程待办未发送，请检查连接。".into(),
            );
        }
        Ok(id)
    }

    pub fn acknowledge_send(&self, id: u64) {
        let _ = self.0.commands.send(Command::AcknowledgeSend(id));
    }

    /// Execute a mutating official Host method and expose only a short result notice.
    pub fn api_action(&self, method: impl Into<String>, body: Value, label: impl Into<String>) {
        let _ = self.0.commands.send(Command::Api {
            method: method.into(),
            body,
            label: label.into(),
        });
    }

    /// Compatibility wrapper; returns `0` when bounded receipt admission is full.
    /// Prefer `try_tracked_api_action` when the caller must handle rejection directly.
    pub fn tracked_api_action(
        &self,
        method: impl Into<String>,
        body: Value,
        label: impl Into<String>,
    ) -> u64 {
        self.try_tracked_api_action(method, body, label)
            .unwrap_or(0)
    }

    pub fn try_tracked_api_action(
        &self,
        method: impl Into<String>,
        body: Value,
        label: impl Into<String>,
    ) -> Result<u64, ApiActionAdmissionError> {
        let id = self.0.next_api_action_id.fetch_add(1, Ordering::Relaxed);
        let method = method.into();
        let label = label.into();
        let target_bot_id = body
            .get("botId")
            .or_else(|| body.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        {
            let mut state = self.0.state.lock().expect("Codync NSH state lock");
            if let Err(error) = reserve_api_action_receipt(&mut state, id) {
                state.notice = error.message().to_owned();
                return Err(error);
            }
        }
        if self
            .0
            .commands
            .send(Command::TrackedApi {
                id,
                method,
                body,
                label: label.clone(),
            })
            .is_err()
        {
            let mut state = self.0.state.lock().expect("Codync NSH state lock");
            let message = "Host 请求未发送；请检查连接后再保存。草稿已保留。".to_owned();
            state.notice = message.clone();
            insert_api_action_receipt(
                &mut state,
                id,
                label,
                target_bot_id,
                ApiActionOutcome::NotSent,
                message,
            );
        }
        Ok(id)
    }

    pub fn acknowledge_api_action(&self, id: u64) {
        let _ = self.0.commands.send(Command::AcknowledgeApiAction(id));
    }

    pub fn request_reaction(
        &self,
        target: reaction_actions::Target,
        operation: reaction_actions::Operation,
        generation: u64,
    ) -> Result<u64, ApiActionAdmissionError> {
        let id = self.0.next_api_action_id.fetch_add(1, Ordering::Relaxed);
        reaction_actions::enqueue(
            &self.0.state,
            reaction_actions::Request {
                id,
                generation,
                target,
                operation,
            },
            |request| self.0.commands.send(Command::Reaction(request)).is_ok(),
        )
    }

    pub fn acknowledge_reaction(&self, id: u64) {
        let _ = self.0.commands.send(Command::AcknowledgeReaction(id));
    }

    pub fn read_bot_configuration(&self, bot_id: String) -> Result<u64, ApiActionAdmissionError> {
        let id = self.0.next_api_action_id.fetch_add(1, Ordering::Relaxed);
        {
            let mut current = self.0.state.lock().expect("state lock");
            reserve_api_action_receipt(&mut current, id)?;
        }
        if self
            .0
            .commands
            .send(Command::ReadBotConfiguration {
                id,
                bot_id: bot_id.clone(),
            })
            .is_err()
        {
            let mut current = self.0.state.lock().expect("state lock");
            current
                .bot_config_reads
                .insert(id, Err("读取命令未发送，请检查连接后重试".into()));
            insert_api_action_receipt(
                &mut current,
                id,
                bot_config_read::LABEL.into(),
                Some(bot_id),
                ApiActionOutcome::NotSent,
                "读取命令未发送".into(),
            );
        }
        Ok(id)
    }

    /// Read Memory through the local Host without using the unscoped page cache.
    /// The request envelope is retained in the returned Pending handle so a
    /// caller can reject a late answer after Bot/selection changes.
    pub fn read_memory(
        &self,
        request: memory_reads::Request,
    ) -> Result<memory_reads::Pending, String> {
        memory_reads::reserve(&self.0.memory_read_permits)?;
        let (reply, receiver) = mpsc::channel();
        let slot = memory_reads::Slot::new(Arc::clone(&self.0.memory_read_permits));
        let pending = memory_reads::Pending::new(request.clone(), receiver, Arc::clone(&slot));
        if self
            .0
            .commands
            .send(Command::ReadMemory {
                request,
                reply,
                slot,
            })
            .is_err()
        {
            return Err("Memory 读取命令未发送，请检查连接。".into());
        }
        Ok(pending)
    }

    /// Read one saved Routine's webhook credentials through a bounded,
    /// identity-bound channel. The result is intentionally not a generic API
    /// receipt because the successful answer contains a secret key.
    pub fn request_routine_webhook(
        &self,
        request: routine_webhooks::Request,
    ) -> Result<routine_webhooks::Pending, String> {
        let mut current = self.0.state.lock().expect("Codync NSH state lock");
        if request.rotate
            && current
                .routine_webhook_rotation_uncertain
                .contains(&(request.bot_id.clone(), request.routine_id.clone()))
        {
            return Err("上一次密钥轮换结果未知；请先重新读取当前凭据，未重复轮换。".into());
        }
        if request.rotate
            && current.routine_webhook_rotation_uncertain.len()
                >= routine_webhooks::MAX_UNCERTAIN_ROTATIONS
        {
            return Err("未确认的密钥轮换数量已达安全上限；请先读取当前凭据再继续。".into());
        }
        if current
            .routine_webhook_operations_pending
            .contains(&(request.bot_id.clone(), request.routine_id.clone()))
        {
            return Err("该 Routine 的 Webhook 操作仍在处理中；请等待终态，未重复提交。".into());
        }
        if !routine_webhooks::eligible(&current, &request) {
            return Err(
                "Webhook 仅对当前在线 Bot 的已保存 webhook/event Routine 开放；未发送请求。".into(),
            );
        }
        routine_webhooks::reserve(&self.0.routine_webhook_permits)?;
        current
            .routine_webhook_operations_pending
            .insert((request.bot_id.clone(), request.routine_id.clone()));
        drop(current);
        let operation_target = Some((request.bot_id.clone(), request.routine_id.clone()));
        let (reply, receiver) = mpsc::channel();
        let slot = routine_webhooks::Slot::new(Arc::clone(&self.0.routine_webhook_permits));
        let pending = routine_webhooks::Pending::new(request.clone(), receiver, Arc::clone(&slot));
        if self
            .0
            .commands
            .send(Command::RoutineWebhook {
                request,
                reply,
                slot,
            })
            .is_err()
        {
            if let Ok(mut current) = self.0.state.lock()
                && let Some(target) = operation_target
            {
                current.routine_webhook_operations_pending.remove(&target);
            }
            return Err("Webhook 凭据请求未发送，请检查连接。".into());
        }
        Ok(pending)
    }

    pub fn request_routine_webhook_for(
        &self,
        bot_id: String,
        routine_id: String,
        rotate: bool,
        selection_generation: u64,
    ) -> Result<routine_webhooks::Pending, String> {
        let request_id = self.0.next_api_action_id.fetch_add(1, Ordering::Relaxed);
        let request = routine_webhooks::Request {
            request_id,
            selection_generation,
            bot_id,
            routine_id,
            rotate,
        };
        self.request_routine_webhook(request)
    }

    /// Create a bot using the official `createBot` wire shape.
    pub fn create_bot(&self, name: String, backend: String) {
        self.api_action(
            "createBot",
            json!({"name": name, "backend": backend, "notify": true}),
            "创建 Bot",
        );
    }

    pub fn delete_bot(&self, bot_id: String) {
        self.api_action("deleteBot", json!({"botId": bot_id}), "删除 Bot");
    }

    pub fn stop_bot(&self, bot_id: String) {
        self.api_action("stop", json!({"botId": bot_id}), "停止 Bot");
    }

    pub fn start_thread(&self, text: String, bot_id: Option<String>) {
        let _ = self.0.commands.send(Command::StartThread { bot_id, text });
    }

    pub fn start_host(&self) {
        let _ = self.0.commands.send(Command::StartHost);
    }

    /// Requires an explicit user decision. Restarts only this Runtime's child; an existing
    /// external service is never stopped. Show remote::lifecycle::PHONE_ACCESS_CONFIRMATION
    /// before enabling PhoneAllInterfaces. The selection is not persisted across app starts.
    pub fn set_host_bind(&self, bind: HostBind) {
        let _ = self.0.commands.send(Command::SetHostBind(bind));
    }

    pub fn stop_host(&self) {
        let _ = self.0.commands.send(Command::StopHost);
    }
}

#[cfg(test)]
fn command_loop(
    config: Config,
    state: Arc<Mutex<Snapshot>>,
    host_process: Arc<HostProcess>,
    receiver: mpsc::Receiver<Command>,
    send_receipt_store: Arc<Mutex<send_receipts::Store>>,
) {
    command_loop_guarded(
        config,
        state,
        host_process,
        receiver,
        send_receipt_store,
        None,
    );
}

fn command_loop_guarded(
    config: Config,
    state: Arc<Mutex<Snapshot>>,
    host_process: Arc<HostProcess>,
    receiver: mpsc::Receiver<Command>,
    send_receipt_store: Arc<Mutex<send_receipts::Store>>,
    shutdown: Option<Arc<std::sync::atomic::AtomicBool>>,
) {
    while let Ok(command) = receiver.recv() {
        if !matches!(command, Command::Shutdown)
            && shutdown
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Acquire))
        {
            bridge::cancel_queued(command, &state, &send_receipt_store);
            continue;
        }
        match command {
            Command::Refresh => refresh(&config, &state),
            Command::Select(bot_id) => {
                select_bot_with_store(&config, &state, bot_id, Some(&send_receipt_store))
            }
            Command::Send {
                id,
                text,
                files,
                options,
            } => send_message_with_store(
                &config,
                &state,
                id,
                text,
                files,
                options,
                &send_receipt_store,
            ),
            Command::SaveUpload {
                bot_id,
                upload_id,
                name,
                destination,
            } => save_upload(&config, &state, bot_id, upload_id, name, destination),
            Command::PreviewUpload {
                bot_id,
                upload_id,
                name,
            } => {
                let key = format!("preview:{bot_id}:{upload_id}");
                let folder =
                    env::temp_dir().join(format!("codync-nsh-preview-{}", std::process::id()));
                let extension = std::path::Path::new(&name)
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or("bin");
                let path = folder.join(format!("{}.{extension}", uuid::Uuid::new_v4()));
                let result = std::fs::create_dir_all(&folder)
                    .map_err(|error| error.to_string())
                    .and_then(|()| save_upload_inner(&config, &bot_id, &upload_id, &path));
                let mut current = state.lock().expect("state lock");
                match result {
                    Ok(()) => {
                        current
                            .page_data
                            .insert(key, path.to_string_lossy().into_owned());
                    }
                    Err(error) => current.notice = format!("预览附件失败：{error}"),
                }
            }
            Command::LoadPage { page, body } if page == "agentModels" => {
                // Do not offer the previous backend's cached models while discovery is pending.
                state
                    .lock()
                    .expect("state lock")
                    .page_data
                    .remove("agentModels");
                // Agent discovery may start an ACP process; never hold up send/stop/approval commands.
                let config = config.clone();
                let state = state.clone();
                thread::spawn(move || load_page(&config, &state, page, body));
            }
            Command::LoadPage { page, body } => load_page(&config, &state, page, body),
            Command::LoadOlder(request) => main_history::load(&config, &state, request),
            Command::LoadThread(thread) => {
                load_thread_with_store(&config, &state, thread, Some(&send_receipt_store))
            }
            Command::LoadThreadAttention(target) => {
                let config = config.clone();
                let state = state.clone();
                thread::spawn(move || thread_actions::load_attention(&config, &state, target));
            }
            Command::ThreadAttentionAction {
                id,
                target,
                method,
                body,
            } => thread_actions::handle_action(&config, &state, id, target, method, body),
            Command::SendThread {
                id,
                text,
                files,
                thread,
            } => send_thread_message_with_store(
                &config,
                &state,
                id,
                text,
                files,
                thread,
                &send_receipt_store,
            ),
            Command::SendPrepared {
                id,
                text,
                thread,
                options,
            } => {
                if let Some(thread) = thread {
                    send_thread_message_impl(
                        &config,
                        &state,
                        id,
                        text,
                        Vec::new(),
                        thread,
                        Some(&send_receipt_store),
                        options,
                    );
                } else {
                    send_message_with_store(
                        &config,
                        &state,
                        id,
                        text,
                        Vec::new(),
                        options,
                        &send_receipt_store,
                    );
                }
            }
            Command::StartThread { bot_id, text } => start_thread(&config, &state, bot_id, text),
            Command::AcknowledgeSend(id) => {
                let mut current = state.lock().expect("state lock");
                if current.send_receipts.get(&id).is_none_or(|receipt| {
                    !matches!(receipt.outcome, SendOutcome::Sending | SendOutcome::Unknown)
                }) {
                    let mut candidate = current.send_receipts.clone();
                    candidate.remove(&id);
                    let persist = send_receipt_store
                        .lock()
                        .expect("send receipt store lock")
                        .persist(&candidate);
                    if let Err(error) = persist {
                        current.notice = format!("清理已确认发送回执失败：{error}");
                    } else {
                        current.send_results.remove(&id);
                        current.send_receipts = candidate;
                    }
                }
            }
            Command::Api {
                method,
                body,
                label,
            } => api_action(&config, &state, method, body, label, None),
            Command::TrackedApi {
                id,
                method,
                body,
                label,
            } => api_action(&config, &state, method, body, label, Some(id)),
            Command::AcknowledgeApiAction(id) => {
                let mut current = state.lock().expect("state lock");
                current.api_action_receipts.remove(&id);
                current.bot_config_reads.remove(&id);
            }
            Command::Reaction(request) => reaction_actions::execute(&config, &state, request),
            Command::AcknowledgeReaction(id) => {
                let mut current = state.lock().expect("state lock");
                if current
                    .reaction_actions
                    .results
                    .get(&id)
                    .is_some_and(|slot| slot.completion.is_some())
                {
                    current.reaction_actions.results.remove(&id);
                }
            }
            Command::ReadBotConfiguration { id, bot_id } => {
                bot_config_read::execute(&config, &state, id, bot_id)
            }
            Command::ReadMemory {
                request,
                reply,
                slot,
            } => {
                let config = config.clone();
                let failure_reply = reply.clone();
                let failure_request = request.clone();
                if let Err(error) =
                    thread::Builder::new()
                        .name("nsh-memory-read".into())
                        .spawn(move || {
                            let _slot = slot;
                            let _ = reply.send(memory_reads::execute(&config, request));
                        })
                {
                    let _ = failure_reply.send(memory_reads::Reply {
                        request: failure_request,
                        answer: Err(format!("Memory 读取工作线程未启动；请求未发送：{error}")),
                    });
                }
            }
            Command::RoutineWebhook {
                request,
                reply,
                slot,
            } => {
                let config = config.clone();
                let state = state.clone();
                let failure_state = state.clone();
                let failure_reply = reply.clone();
                let failure_request = request.clone();
                let operation_target = Some((request.bot_id.clone(), request.routine_id.clone()));
                let worker = thread::Builder::new()
                    .name("nsh-routine-webhook".into())
                    .spawn(move || {
                    let _worker_slot = slot;
                    let mut rotation_guard = RoutineWebhookOperationGuard::new(
                        Arc::clone(&state),
                        operation_target,
                        request.rotate,
                    );
                    let eligible = {
                        let current = state.lock().expect("state lock");
                        routine_webhooks::eligible(&current, &request)
                    };
                    if !eligible {
                        let result = routine_webhooks::Reply {
                            request,
                            outcome: ApiActionOutcome::NotSent,
                            answer: Err("Webhook 请求尚未发送，Bot、Routine、选择代次或触发器已变化。".into()),
                        };
                        rotation_guard.resolve(false);
                        let _ = reply.send(result);
                        return;
                    }
                    let result = routine_webhooks::execute(&config, request);
                    let mut current = state.lock().expect("state lock");
                    let still_current = routine_webhooks::eligible(&current, &result.request);
                    if !still_current {
                        let known_no_change = result.request.rotate
                            && matches!(
                                result.outcome,
                                ApiActionOutcome::NotSent | ApiActionOutcome::Rejected
                            );
                        current.notice = if known_no_change {
                            "Webhook 轮换未发送或被 Host 拒绝；目标已切换，未自动重试。返回原 Routine 可重新读取。".into()
                        } else if result.request.rotate {
                            "Webhook 密钥轮换结果未知：目标已切换，凭据未展示；请返回该 Routine 重新读取。旧密钥可能已失效。".into()
                        } else {
                            "Webhook 读取结果因目标切换已丢弃；返回该 Routine 后可重新读取。".into()
                        };
                        let rotation_may_have_applied = result.request.rotate
                            && matches!(
                                result.outcome,
                                ApiActionOutcome::Succeeded | ApiActionOutcome::Unknown
                            );
                        rotation_guard.resolve(rotation_may_have_applied);
                        let stale = if known_no_change {
                            result
                        } else {
                            routine_webhooks::Reply {
                                request: result.request,
                                outcome: ApiActionOutcome::Unknown,
                                answer: Err("Webhook 结果已过期；凭据未交给界面。".into()),
                            }
                        };
                        drop(current);
                        let _ = reply.send(stale);
                        return;
                    }
                    rotation_guard.resolve(
                        result.request.rotate && result.outcome == ApiActionOutcome::Unknown,
                    );
                    if result.request.rotate && result.outcome == ApiActionOutcome::Unknown {
                        current.routine_webhook_rotation_uncertain.insert((
                            result.request.bot_id.clone(),
                            result.request.routine_id.clone(),
                        ));
                    } else if result.outcome == ApiActionOutcome::Succeeded {
                        current.routine_webhook_rotation_uncertain.remove(&(
                            result.request.bot_id.clone(),
                            result.request.routine_id.clone(),
                        ));
                    }
                    drop(current);
                    let _ = reply.send(result);
                });
                if let Err(error) = worker {
                    let failure = routine_webhooks::Reply {
                        request: failure_request,
                        outcome: ApiActionOutcome::NotSent,
                        answer: Err(format!("Webhook 读取工作线程未启动；请求未发送：{error}")),
                    };
                    let mut current = failure_state.lock().expect("state lock");
                    current.routine_webhook_operations_pending.remove(&(
                        failure.request.bot_id.clone(),
                        failure.request.routine_id.clone(),
                    ));
                    drop(current);
                    let _ = failure_reply.send(failure);
                }
            }
            Command::StartHost => start_host(&config, &state, &host_process),
            Command::SetHostBind(bind) => change_host_bind(&config, &state, &host_process, bind),
            Command::StopHost => stop_host(&state, &host_process),
            Command::Shutdown => {
                let _ = std::fs::remove_dir_all(
                    env::temp_dir().join(format!("codync-nsh-preview-{}", std::process::id())),
                );
                break;
            }
        }
    }
}

fn event_loop(
    config: Config,
    state: Arc<Mutex<Snapshot>>,
    commands: mpsc::Sender<Command>,
    shutdown: Arc<std::sync::atomic::AtomicBool>,
    send_receipt_store: Arc<Mutex<send_receipts::Store>>,
) {
    if !is_loopback_url(&config.base_url) {
        set_offline(
            &state,
            "Host bearer token 仅允许发送至本机 loopback URL。".into(),
        );
        return;
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(45))
        .build()
        .expect("build Codync HTTP client");
    let hello_client = Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(10))
        .build()
        .ok();
    let mut backoff = Duration::from_secs(1);

    loop {
        if shutdown.load(Ordering::SeqCst) {
            return;
        }
        let token = match read_token(&config) {
            Some(token) => token,
            None => {
                set_offline(
                    &state,
                    format!(
                        "无法读取 Host Token（{}）。请先启动本机 Host，并确认客户端与 Host 使用相同数据目录后刷新；也可指定 CODYNC_TOKEN_FILE。",
                        config.token_path.display()
                    ),
                );
                if wait_or_shutdown(backoff, &shutdown) {
                    return;
                }
                backoff = (backoff * 2).min(Duration::from_secs(20));
                continue;
            }
        };
        let since = state.lock().expect("state lock").revision;
        let url = format!("{}/events?since={since}&client=desktop", config.base_url);
        let response = client.get(url).bearer_auth(&token).send();
        let response = match response {
            Ok(response) if response.status().is_success() => response,
            Ok(response) => {
                set_offline(
                    &state,
                    if matches!(response.status().as_u16(), 401 | 403) {
                        format!(
                            "Host 认证失败：HTTP {}。请确认客户端与 Host 使用相同数据目录和 Token 后刷新；不会自动修改凭据。",
                            response.status()
                        )
                    } else {
                        format!(
                            "Host 连接失败：HTTP {}。请检查本机 Host 状态后刷新。",
                            response.status()
                        )
                    },
                );
                if wait_or_shutdown(backoff, &shutdown) {
                    return;
                }
                backoff = (backoff * 2).min(Duration::from_secs(20));
                continue;
            }
            Err(error) => {
                set_offline(
                    &state,
                    format!("Host 未连接：{error}。请先启动本机 Host，再刷新。"),
                );
                if wait_or_shutdown(backoff, &shutdown) {
                    return;
                }
                backoff = (backoff * 2).min(Duration::from_secs(20));
                continue;
            }
        };

        set_online(&state, None);
        backoff = Duration::from_secs(1);
        if let Some(selected) = state
            .lock()
            .ok()
            .and_then(|current| current.selected_thread.clone())
        {
            let _ = commands.send(Command::LoadThread(selected));
        }
        let reader = BufReader::new(response);
        let mut reconnect = false;
        for line in reader.lines() {
            if shutdown.load(Ordering::SeqCst) {
                break;
            }
            match line {
                Ok(line) if line.starts_with("data:") => {
                    let data = line.trim_start_matches("data:").trim();
                    if let Ok(event) = serde_json::from_str::<Value>(data) {
                        reconnect =
                            apply_event_with_store(&state, &event, Some(&send_receipt_store))
                                || reconnect;
                        if event["type"] == "hello"
                            && let Some(client) = hello_client.as_ref()
                        {
                            let identity = {
                                let current = state.lock().expect("Codync NSH state lock");
                                current.computer_id.clone().map(|id| {
                                    (current.computer_identity_generation, id)
                                })
                            };
                            if let Some((generation, computer_id)) = identity
                                && !shutdown.load(Ordering::SeqCst)
                                && let Ok(hello) =
                                    api_call(client, &config, &token, "hello", json!({}))
                                && !shutdown.load(Ordering::SeqCst)
                            {
                                let mut current =
                                    state.lock().expect("Codync NSH state lock");
                                apply_computer_hello(
                                    &mut current,
                                    generation,
                                    Some(&computer_id),
                                    &hello,
                                );
                            }
                        }
                        if event["type"] == "resync" {
                            break;
                        }
                        if let Some(bot_id) = first_bot_to_select(&state) {
                            let _ = commands.send(Command::Select(bot_id));
                        }
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    set_offline(&state, format!("事件流读取失败：{error}"));
                    break;
                }
            }
        }
        if shutdown.load(Ordering::SeqCst) {
            return;
        }
        if !reconnect {
            set_offline(&state, "事件流已断开，正在重连…".into());
        }
        if wait_or_shutdown(backoff, &shutdown) {
            return;
        }
        backoff = (backoff * 2).min(Duration::from_secs(20));
    }
}

fn wait_or_shutdown(duration: Duration, shutdown: &std::sync::atomic::AtomicBool) -> bool {
    let deadline = std::time::Instant::now() + duration;
    while std::time::Instant::now() < deadline {
        if shutdown.load(Ordering::SeqCst) {
            return true;
        }
        thread::sleep(
            Duration::from_millis(100)
                .min(deadline.saturating_duration_since(std::time::Instant::now())),
        );
    }
    shutdown.load(Ordering::SeqCst)
}

fn refresh(config: &Config, state: &Arc<Mutex<Snapshot>>) {
    if !is_loopback_url(&config.base_url) {
        set_offline(
            state,
            "Host API 仅允许本机 loopback 连接；远程请通过本机 SSH 端口转发。".into(),
        );
        return;
    }
    let client = match Client::builder().timeout(Duration::from_secs(10)).build() {
        Ok(client) => client,
        Err(error) => {
            set_offline(state, format!("HTTP 客户端初始化失败：{error}"));
            return;
        }
    };
    let identity_generation = state
        .lock()
        .expect("Codync NSH state lock")
        .computer_identity_generation;
    match client.get(format!("{}/health", config.base_url)).send() {
        Ok(response) if response.status().is_success() => {
            let version = response
                .json::<Value>()
                .ok()
                .and_then(|v| v["version"].as_str().map(str::to_owned))
                .unwrap_or_default();
            if let Some(token) = read_token(config) {
                match api_call(&client, config, &token, "hello", json!({})) {
                    Ok(hello) => {
                        let mut current = state.lock().expect("state lock");
                        current.online = true;
                        current.host_status = "Host 已连接".into();
                        current.host_version = hello["version"]
                            .as_str()
                            .or(Some(version.as_str()))
                            .unwrap_or_default()
                            .to_owned();
                        apply_computer_hello(&mut current, identity_generation, None, &hello);
                    }
                    Err(error) => set_offline(
                        state,
                        format!(
                            "Host Token 无效或 API 不可用：{error}。请确认客户端与 Host 使用相同数据目录和 Token 后刷新；不会自动修改凭据。"
                        ),
                    ),
                }
            } else {
                set_offline(
                    state,
                    format!(
                        "Host 正在运行，但无法读取 Token（{}）。请确认客户端与 Host 使用相同数据目录后刷新，或指定 CODYNC_TOKEN_FILE。",
                        config.token_path.display()
                    ),
                );
            }
        }
        Ok(response) => set_offline(state, format!("Host 尚未就绪：HTTP {}", response.status())),
        Err(error) => set_offline(
            state,
            format!("Host 未运行：{error}。请先启动本机 Host，再刷新。"),
        ),
    }
}

fn select_bot(config: &Config, state: &Arc<Mutex<Snapshot>>, bot_id: String) {
    select_bot_with_store(config, state, bot_id, None);
}

fn select_bot_with_store(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    bot_id: String,
    send_receipt_store: Option<&Arc<Mutex<send_receipts::Store>>>,
) {
    let token = match read_token(config) {
        Some(token) => token,
        None => {
            set_offline(state, "选择 Bot 前请先启动 Host。".into());
            return;
        }
    };
    select_bot_with_token_inner(config, state, bot_id, &token, send_receipt_store);
}

#[cfg(test)]
fn select_bot_with_token(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    bot_id: String,
    token: &str,
) {
    select_bot_with_token_inner(config, state, bot_id, token, None);
}

fn select_bot_with_token_inner(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    bot_id: String,
    token: &str,
    send_receipt_store: Option<&Arc<Mutex<send_receipts::Store>>>,
) {
    let client = match Client::builder().timeout(Duration::from_secs(20)).build() {
        Ok(client) => client,
        Err(error) => {
            set_offline(state, error.to_string());
            return;
        }
    };
    let (request_generation, previous, same_bot_reload) = {
        let mut current = state.lock().expect("state lock");
        current.history_request_generation = current.history_request_generation.wrapping_add(1);
        let request_generation = current.history_request_generation;
        let same_bot_reload = current.selected_bot.as_deref() == Some(bot_id.as_str());
        let previous = (
            current.selected_bot.take(),
            current.selected_thread.take(),
            std::mem::take(&mut current.messages),
            std::mem::take(&mut current.trace_messages),
            std::mem::take(&mut current.response_state),
            current.response_bot_id.take(),
            std::mem::take(&mut current.response_after_seq),
            std::mem::take(&mut current.main_history),
        );
        current.selected_bot = Some(bot_id.clone());
        current.main_history =
            main_history::MainHistory::initial(bot_id.clone(), request_generation);
        current.thread_history_removed = None;
        if same_bot_reload && previous.1.is_none() {
            current.response_state = previous.4.clone();
            current.response_bot_id = previous.5.clone();
            current.response_after_seq = previous.6;
        } else {
            current.response_state = "idle".into();
            current.response_bot_id = None;
            current.response_after_seq = 0;
        }
        current.notice = format!("正在加载 {} 的聊天历史…", bot_name(&current.bots, &bot_id));
        (request_generation, previous, same_bot_reload)
    };
    match api_call(
        &client,
        config,
        token,
        "history",
        json!({"botId": bot_id, "beforeSeq": i64::MAX, "limit": 200}),
    )
    .and_then(|answer| {
        main_history::page_boundary(&answer, &bot_id, i64::MAX)?;
        Ok(answer)
    }) {
        Ok(answer) => {
            let mut traces = Vec::new();
            for trace in answer["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(trace_message_from_entry)
            {
                upsert_message_locked(&mut traces, trace);
            }
            let mut messages = Vec::new();
            for message in answer["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(message_from_entry)
            {
                upsert_message_locked(&mut messages, message);
            }
            let mut current = state.lock().expect("state lock");
            if current.selected_bot.as_deref() != Some(bot_id.as_str())
                || current.history_request_generation != request_generation
            {
                return;
            }
            let mut receipt_updated = false;
            for entry in answer["entries"].as_array().into_iter().flatten() {
                if confirm_send_entry(&mut current, entry) {
                    receipt_updated = true;
                }
            }
            if receipt_updated {
                persist_send_receipts(&mut current, send_receipt_store);
            }
            let live = std::mem::take(&mut current.messages);
            let mut merged = messages;
            for message in live {
                upsert_message_locked(&mut merged, message);
            }
            merged.retain(|message| {
                let history_removed = answer["entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|entry| entry["id"] == message.id && entry["data"]["removed"] == true);
                let live_restored = current
                    .trace_messages
                    .iter()
                    .any(|entry| entry.id == message.id && entry.data["removed"] != true);
                (!history_removed || live_restored)
                    && !current.main_history.removed(&message.id)
                    && !current
                        .trace_messages
                        .iter()
                        .any(|trace| trace.id == message.id && trace.data["removed"] == true)
            });
            merged.sort_by_key(|message| message.seq);
            current.messages = merged;
            for message in traces {
                if !current
                    .trace_messages
                    .iter()
                    .any(|live| live.id == message.id)
                {
                    current.trace_messages.push(message);
                }
            }
            current.trace_messages.sort_by_key(|message| message.seq);
            current.main_history.finish_initial(&answer);
            current.notice = format!(
                "{} · 已加载最近聊天记录",
                bot_name(
                    &current.bots,
                    current.selected_bot.as_deref().unwrap_or_default()
                )
            );
        }
        Err(error) => {
            let mut current = state.lock().expect("state lock");
            if current.selected_bot.as_deref() == Some(bot_id.as_str())
                && current.history_request_generation == request_generation
            {
                let (
                    selected_bot,
                    selected_thread,
                    mut messages,
                    mut trace_messages,
                    response_state,
                    response_bot_id,
                    response_after_seq,
                    mut main_history,
                ) = previous;
                if same_bot_reload {
                    for message in std::mem::take(&mut current.messages) {
                        upsert_message_locked(&mut messages, message);
                    }
                    for message in std::mem::take(&mut current.trace_messages) {
                        upsert_message_locked(&mut trace_messages, message);
                    }
                    messages.retain(|message| {
                        !trace_messages
                            .iter()
                            .any(|trace| trace.id == message.id && trace.data["removed"] == true)
                    });
                    messages.sort_by_key(|message| message.seq);
                    trace_messages.sort_by_key(|message| message.seq);
                }
                main_history.restore_after_selection(
                    &current.main_history,
                    same_bot_reload,
                    request_generation,
                );
                messages.retain(|message| !main_history.removed(&message.id));
                current.selected_bot = selected_bot;
                let preserve_live_response = same_bot_reload && selected_thread.is_none();
                current.selected_thread = selected_thread;
                current.messages = messages;
                current.trace_messages = trace_messages;
                current.main_history = main_history;
                if !preserve_live_response {
                    current.response_state = response_state;
                    current.response_bot_id = response_bot_id;
                    current.response_after_seq = response_after_seq;
                }
                current.online = false;
                current.host_status = "Host 未连接".into();
                current.notice = format!("读取聊天历史失败：{error}");
            }
        }
    }
}

fn start_thread(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    bot_id: Option<String>,
    text: String,
) {
    let mut body = json!({"text": text, "setup": Value::Null});
    if let Some(bot_id) = &bot_id {
        body["botId"] = json!(bot_id);
    }
    api_action(
        config,
        state,
        "startThread".into(),
        body,
        "创建工作线程".into(),
        None,
    );
}

fn validate_started_thread(
    answer: &Value,
    requested_bot: Option<&str>,
) -> Result<(), ApiCallError> {
    let owner = answer["botId"].as_str().filter(|id| !id.is_empty());
    let task = answer["taskId"].as_str().filter(|id| !id.is_empty());
    if owner.is_none() || task.is_none() || requested_bot.is_some_and(|id| Some(id) != owner) {
        return Err(ApiCallError {
            outcome: ApiActionOutcome::Unknown,
            message: "Host 返回的线程任务或目标 Bot 身份不完整/不匹配，请先核对线程列表。".into(),
        });
    }
    Ok(())
}

fn sync_started_thread(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    owner_bot: String,
    task_id: String,
) {
    {
        let mut current = state.lock().expect("state lock");
        current.notice = "线程任务已提交，正在同步线程与 transcript…".into();
    }

    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        let selection = {
            let current = state.lock().expect("state lock");
            current
                .bots
                .iter()
                .find(|bot| bot.id == owner_bot)
                .and_then(|bot| bot.config["work"].as_array())
                .and_then(|work| work.iter().find(|task| task["id"] == task_id))
                .and_then(|task| task["thread"].as_str())
                .filter(|thread_id| !thread_id.is_empty())
                .map(|thread_id| ThreadSelection {
                    bot_id: owner_bot.clone(),
                    task_id: task_id.clone(),
                    thread_id: thread_id.to_owned(),
                })
        };
        if let Some(selection) = selection {
            {
                let mut current = state.lock().expect("state lock");
                current.selected_thread = Some(selection.clone());
                current.thread_messages.clear();
                current.thread_title = "加载中…".into();
            }
            load_thread(config, state, selection);
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let mut current = state.lock().expect("state lock");
    current.notice =
        format!("线程任务已提交（{task_id}），Host 尚未发布 thread ID；可在列表同步后打开。");
}

#[cfg(test)]
fn send_message(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    request_id: u64,
    text: String,
    files: Vec<UploadFile>,
    options: Value,
) {
    send_message_impl(config, state, request_id, text, files, options, None);
}

fn send_message_with_store(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    request_id: u64,
    text: String,
    files: Vec<UploadFile>,
    options: Value,
    send_receipt_store: &Arc<Mutex<send_receipts::Store>>,
) {
    send_message_impl(
        config,
        state,
        request_id,
        text,
        files,
        options,
        Some(send_receipt_store),
    );
}

fn send_message_impl(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    request_id: u64,
    text: String,
    files: Vec<UploadFile>,
    options: Value,
    send_receipt_store: Option<&Arc<Mutex<send_receipts::Store>>>,
) {
    let response_bot_id = options["botId"].as_str().map(str::to_owned);
    let nonce = format!("nsh-{}", uuid::Uuid::new_v4());
    let tracks_current_response = {
        let mut current = state.lock().expect("state lock");
        current.send_receipts.insert(
            request_id,
            SendReceipt {
                id: request_id,
                bot_id: response_bot_id.clone().unwrap_or_default(),
                nonce,
                entry_id: None,
                outcome: SendOutcome::Sending,
            },
        );
        current.send_result_id = request_id;
        let persist_error = send_receipt_store.and_then(|store| {
            store
                .lock()
                .expect("send receipt store lock")
                .persist(&current.send_receipts)
                .err()
        });
        if let Some(error) = persist_error {
            if let Some(receipt) = current.send_receipts.get_mut(&request_id) {
                receipt.outcome = SendOutcome::NotSent;
            }
            current.send_succeeded = false;
            current.send_results.insert(request_id, false);
            current.notice = format!("本次消息未发送：无法安全保存发送回执。{error}");
            return;
        }
        let tracks_current_response = response_bot_id
            .as_deref()
            .is_some_and(|bot_id| current.selected_bot.as_deref() == Some(bot_id));
        if tracks_current_response {
            current.response_state = "sending".into();
            current.response_bot_id = response_bot_id.clone();
            current.response_after_seq = current
                .messages
                .iter()
                .map(|message| message.seq)
                .max()
                .unwrap_or_default();
        }
        tracks_current_response
    };
    let result = send_message_inner(
        config,
        state,
        &text,
        request_id,
        files,
        None,
        options,
        send_receipt_store,
    );
    let mut current = state.lock().expect("state lock");
    let result = if result.is_err()
        && current
            .send_receipts
            .get(&request_id)
            .is_some_and(|receipt| receipt.outcome == SendOutcome::Sent)
    {
        Ok(None)
    } else {
        result
    };
    current.send_result_id = request_id;
    let tracks_current_response = tracks_current_response
        && response_bot_id.as_deref().is_some_and(|bot_id| {
            current.selected_bot.as_deref() == Some(bot_id)
                && current.response_bot_id.as_deref() == Some(bot_id)
        });
    match result {
        Ok(message) => {
            if let Some(receipt) = current.send_receipts.get_mut(&request_id) {
                receipt.outcome = SendOutcome::Sent;
                if let Some(message) = &message {
                    receipt.entry_id = Some(message.id.clone());
                }
            }
            if let Some(message) = message {
                if tracks_current_response
                    && response_bot_id.as_deref() == Some(message.bot_id.as_str())
                {
                    current.response_after_seq = current.response_after_seq.max(message.seq);
                }
                if current.selected_bot.as_deref() == Some(message.bot_id.as_str())
                    && !current.messages.iter().any(|live| live.id == message.id)
                    && !current
                        .trace_messages
                        .iter()
                        .any(|live| live.id == message.id)
                {
                    upsert_message_locked(&mut current.messages, message);
                }
            }
            current.send_succeeded = true;
            current.send_results.insert(request_id, true);
            if tracks_current_response {
                if current.response_state != "replied" {
                    current.response_state = "thinking".into();
                }
                current.notice = if current.response_state == "replied" {
                    "Bot 已完成回复".into()
                } else {
                    "消息已送达 Host，等待 Bot 完成回复…".into()
                };
            }
        }
        Err(error) => {
            current.send_succeeded = false;
            let outcome = if let Some(receipt) = current.send_receipts.get_mut(&request_id) {
                if receipt.outcome == SendOutcome::Sending {
                    receipt.outcome = SendOutcome::NotSent;
                }
                receipt.outcome
            } else {
                SendOutcome::NotSent
            };
            if outcome != SendOutcome::Unknown {
                current.send_results.insert(request_id, false);
            }
            if tracks_current_response {
                if outcome == SendOutcome::Unknown {
                    current.response_state = "unknown".into();
                    current.notice =
                        format!("送达结果未知；请重连并核对历史，不要重复发送原消息。{error}");
                } else {
                    current.response_state = "failed".into();
                    current.notice = format!("发送失败：{error}");
                }
            }
        }
    }
    persist_send_receipts(&mut current, send_receipt_store);
}

#[allow(clippy::too_many_arguments)]
fn send_message_inner(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    text: &str,
    request_id: u64,
    files: Vec<UploadFile>,
    thread: Option<ThreadSelection>,
    options: Value,
    send_receipt_store: Option<&Arc<Mutex<send_receipts::Store>>>,
) -> Result<Option<Message>, String> {
    let text = text.trim();
    if text.is_empty()
        && files.is_empty()
        && options["stagedUploads"]
            .as_array()
            .is_none_or(Vec::is_empty)
    {
        return Err("消息和附件不能同时为空".into());
    }
    let owner_bot_id = match &thread {
        Some(thread) => thread.bot_id.clone(),
        None => options["botId"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "请先选择一个 Bot".to_owned())?,
    };
    if options["prepared"] == true
        && let Some(target) = &thread
    {
        let snapshot = state.lock().expect("state lock");
        let task = thread_actions::task(&snapshot, target)
            .ok_or("thread association changed before send")?;
        if task["talk"] != true
            || options["stagedUploads"]
                .as_array()
                .is_some_and(|ids| !ids.is_empty())
                && task["talkFiles"] != true
        {
            return Err("Host no longer grants writing or files to this thread".into());
        }
    }
    let token = read_token(config).ok_or_else(|| "发送消息前请先启动 Host".to_owned())?;
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let nonce = state
        .lock()
        .expect("state lock")
        .send_receipts
        .get(&request_id)
        .map(|receipt| receipt.nonce.clone())
        .unwrap_or_else(|| format!("nsh-{}", uuid::Uuid::new_v4()));
    let mut upload_ids = Vec::with_capacity(files.len());
    if let Some(staged) = options["stagedUploads"].as_array() {
        upload_ids.extend(staged.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    for upload in files {
        upload_ids.push(upload_file(
            &client,
            config,
            &token,
            &owner_bot_id,
            upload,
            thread.as_ref().map(|selected| selected.task_id.as_str()),
        )?);
    }
    let mut body = json!({"botId": owner_bot_id, "text": text, "clientNonce": nonce, "attachments": upload_ids});
    if let Some(thread) = &thread {
        body["taskId"] = json!(thread.task_id);
    }
    if let Some(reply) = options.get("replyTo").filter(|value| !value.is_null()) {
        // send takes an entry ID; the Host validates and builds the stored quote.
        body["replyTo"] = reply["id"].clone();
        if reply["part"] == true {
            body["replyPart"] = reply["text"].clone();
        }
    }
    let answer = api_call_classified(&client, config, &token, "send", body).map_err(|error| {
        if let Some(receipt) = state
            .lock()
            .expect("state lock")
            .send_receipts
            .get_mut(&request_id)
            && receipt.outcome != SendOutcome::Sent
        {
            receipt.outcome = match error.outcome {
                ApiActionOutcome::NotSent => SendOutcome::NotSent,
                ApiActionOutcome::Rejected => SendOutcome::Rejected,
                _ => SendOutcome::Unknown,
            };
        }
        let mut current = state.lock().expect("state lock");
        persist_send_receipts(&mut current, send_receipt_store);
        error.message
    })?;
    let message = answer.get("entry").and_then(message_from_entry);
    if options["prepared"] == true
        && message.as_ref().is_none_or(|message| {
            message.bot_id
                != thread
                    .as_ref()
                    .map(|thread| thread.thread_id.as_str())
                    .unwrap_or(&owner_bot_id)
                || message.kind != "user"
                || message.data["clientNonce"] != nonce
        })
    {
        let mut current = state.lock().expect("state lock");
        if let Some(receipt) = current.send_receipts.get_mut(&request_id)
            && receipt.outcome != SendOutcome::Sent
        {
            receipt.outcome = SendOutcome::Unknown;
        }
        persist_send_receipts(&mut current, send_receipt_store);
        return Err(
            "Host send response did not prove this request's entry; do not retry automatically"
                .into(),
        );
    }
    if let (Some(thread), Some(message)) = (thread, message.as_ref()) {
        let mut current = state.lock().expect("state lock");
        if current.selected_thread.as_ref() == Some(&thread) {
            upsert_message_locked(&mut current.thread_messages, message.clone());
        }
    }
    Ok(message)
}

fn upload_file(
    client: &Client,
    config: &Config,
    token: &str,
    bot_id: &str,
    upload: UploadFile,
    task_id: Option<&str>,
) -> Result<String, String> {
    const CHUNK: usize = 384 * 1024;
    const MAX_FILE: u64 = 100 * 1024 * 1024;
    let metadata =
        std::fs::metadata(&upload.path).map_err(|error| format!("读取附件信息失败：{error}"))?;
    if !metadata.is_file() {
        return Err(format!("附件不是普通文件：{}", upload.name));
    }
    if metadata.len() > MAX_FILE {
        return Err(format!("附件超过 Host 的 100 MiB 限制：{}", upload.name));
    }
    let mut file = File::open(&upload.path).map_err(|error| format!("打开附件失败：{error}"))?;
    let upload_id = uuid::Uuid::new_v4().to_string();
    let mut offset = 0_u64;
    let mut buffer = vec![0_u8; CHUNK];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| format!("读取附件失败：{error}"))?;
        let end = offset + count as u64;
        if end > MAX_FILE {
            return Err(format!("附件超过 Host 的 100 MiB 限制：{}", upload.name));
        }
        let done = count == 0 || end >= metadata.len();
        let mut body = json!({
            "botId": bot_id,
            "uploadId": upload_id,
            "name": upload.name,
            "data": base64::engine::general_purpose::STANDARD.encode(&buffer[..count]),
            "offset": offset,
            "done": done
        });
        if let Some(task_id) = task_id {
            body["taskId"] = json!(task_id);
        }
        api_call(client, config, token, "upload", body)?;
        offset = end;
        if done {
            break;
        }
    }
    Ok(upload_id)
}

fn save_upload(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    bot_id: String,
    upload_id: String,
    name: String,
    destination: PathBuf,
) {
    let result = save_upload_inner(config, &bot_id, &upload_id, &destination);
    let mut current = state.lock().expect("state lock");
    current.notice = match result {
        Ok(()) => format!("附件已保存：{}", destination.display()),
        Err(error) => format!("保存附件失败：{error}"),
    };
    let _ = name;
}

fn save_upload_inner(
    config: &Config,
    bot_id: &str,
    upload_id: &str,
    destination: &std::path::Path,
) -> Result<(), String> {
    let token = read_token(config).ok_or_else(|| "保存附件前请先连接 Host".to_owned())?;
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let mut output =
        File::create(destination).map_err(|error| format!("创建目标文件失败：{error}"))?;
    let mut offset = 0_u64;
    let result = (|| {
        loop {
            let answer = api_call(
                &client,
                config,
                &token,
                "readUpload",
                json!({"botId": bot_id, "uploadId": upload_id, "offset": offset}),
            )?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(answer["data"].as_str().unwrap_or_default())
                .map_err(|error| format!("Host 附件数据无效：{error}"))?;
            if bytes.is_empty() {
                break;
            }
            output
                .write_all(&bytes)
                .map_err(|error| format!("写入目标文件失败：{error}"))?;
            offset += bytes.len() as u64;
            if offset >= answer["size"].as_u64().unwrap_or(offset) {
                break;
            }
        }
        output
            .flush()
            .map_err(|error| format!("刷新目标文件失败：{error}"))
    })();
    if result.is_err() {
        drop(output);
        let _ = std::fs::remove_file(destination);
    }
    result
}

fn load_thread(config: &Config, state: &Arc<Mutex<Snapshot>>, thread: ThreadSelection) {
    load_thread_with_store(config, state, thread, None);
}

fn load_thread_with_store(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    thread: ThreadSelection,
    send_receipt_store: Option<&Arc<Mutex<send_receipts::Store>>>,
) {
    let Some(token) = read_token(config) else {
        set_offline(state, "加载线程前请先启动 Host。".into());
        return;
    };
    let Ok(client) = Client::builder().timeout(Duration::from_secs(30)).build() else {
        set_offline(state, "HTTP 客户端初始化失败。".into());
        return;
    };
    let previous = {
        let mut current = state.lock().expect("state lock");
        let previous = (
            current.selected_thread.take(),
            std::mem::take(&mut current.thread_messages),
            std::mem::take(&mut current.thread_title),
            std::mem::take(&mut current.thread_status),
        );
        current.selected_thread = Some(thread.clone());
        current.thread_history_removed = Some(BTreeSet::new());
        current.notice = "正在加载线程对话…".into();
        previous
    };
    match api_call(
        &client,
        config,
        &token,
        "threadEntries",
        json!({"botId": thread.bot_id, "threadId": thread.thread_id}),
    ) {
        Ok(answer) => {
            let messages = answer["entries"]
                .as_array()
                .map(|entries| entries.iter().filter_map(message_from_entry).collect())
                .unwrap_or_default();
            let mut current = state.lock().expect("state lock");
            if current.selected_thread.as_ref() != Some(&thread) {
                return;
            }
            let mut receipt_updated = false;
            for entry in answer["entries"].as_array().into_iter().flatten() {
                if confirm_send_entry(&mut current, entry) {
                    receipt_updated = true;
                }
            }
            if receipt_updated {
                persist_send_receipts(&mut current, send_receipt_store);
            }
            current.thread_title = answer["thread"]["title"]
                .as_str()
                .unwrap_or("工作线程")
                .to_owned();
            current.thread_status = answer["thread"]["status"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let live = std::mem::take(&mut current.thread_messages);
            let mut merged = messages;
            for message in live {
                upsert_message_locked(&mut merged, message);
            }
            let removed = current.thread_history_removed.take().unwrap_or_default();
            merged.retain(|message| !removed.contains(&message.id));
            merged.sort_by_key(|message| message.seq);
            current.thread_messages = merged;
            current.notice = "线程对话已加载".into();
        }
        Err(error) => {
            let mut current = state.lock().expect("state lock");
            if current.selected_thread.as_ref() == Some(&thread) {
                let (previous_thread, mut previous_messages, thread_title, thread_status) =
                    previous;
                let mut live_messages = std::mem::take(&mut current.thread_messages);
                let removed = current.thread_history_removed.take().unwrap_or_default();
                if previous_thread.as_ref() == Some(&thread) {
                    previous_messages.retain(|message| !removed.contains(&message.id));
                }
                if live_messages.is_empty() {
                    current.selected_thread = previous_thread;
                    current.thread_messages = previous_messages;
                    current.thread_title = thread_title;
                    current.thread_status = thread_status;
                } else if previous_thread.as_ref() == Some(&thread) {
                    for message in live_messages {
                        upsert_message_locked(&mut previous_messages, message);
                    }
                    previous_messages.sort_by_key(|message| message.seq);
                    current.thread_messages = previous_messages;
                    current.thread_title = thread_title;
                    current.thread_status = thread_status;
                } else {
                    live_messages.sort_by_key(|message| message.seq);
                    current.thread_messages = live_messages;
                }
                current.notice = format!("加载线程失败：{error}");
            }
        }
    }
}

#[cfg(test)]
fn send_thread_message(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    request_id: u64,
    text: String,
    files: Vec<UploadFile>,
    thread: ThreadSelection,
) {
    send_thread_message_impl(
        config,
        state,
        request_id,
        text,
        files,
        thread,
        None,
        Value::Null,
    );
}

fn send_thread_message_with_store(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    request_id: u64,
    text: String,
    files: Vec<UploadFile>,
    thread: ThreadSelection,
    send_receipt_store: &Arc<Mutex<send_receipts::Store>>,
) {
    send_thread_message_impl(
        config,
        state,
        request_id,
        text,
        files,
        thread,
        Some(send_receipt_store),
        Value::Null,
    );
}

#[allow(clippy::too_many_arguments)]
fn send_thread_message_impl(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    request_id: u64,
    text: String,
    files: Vec<UploadFile>,
    thread: ThreadSelection,
    send_receipt_store: Option<&Arc<Mutex<send_receipts::Store>>>,
    options: Value,
) {
    let nonce = format!("nsh-{}", uuid::Uuid::new_v4());
    {
        let mut current = state.lock().expect("state lock");
        current.send_receipts.insert(
            request_id,
            SendReceipt {
                id: request_id,
                bot_id: thread.thread_id.clone(),
                nonce,
                entry_id: None,
                outcome: SendOutcome::Sending,
            },
        );
        let persist_error = send_receipt_store.and_then(|store| {
            store
                .lock()
                .expect("send receipt store lock")
                .persist(&current.send_receipts)
                .err()
        });
        if let Some(error) = persist_error {
            if let Some(receipt) = current.send_receipts.get_mut(&request_id) {
                receipt.outcome = SendOutcome::NotSent;
            }
            current.send_succeeded = false;
            current.send_results.insert(request_id, false);
            current.notice = format!("本次线程消息未发送：无法安全保存发送回执。{error}");
            return;
        }
    }
    let result = send_message_inner(
        config,
        state,
        &text,
        request_id,
        files,
        Some(thread),
        options,
        send_receipt_store,
    );
    let mut current = state.lock().expect("state lock");
    let result = if result.is_err()
        && current
            .send_receipts
            .get(&request_id)
            .is_some_and(|receipt| receipt.outcome == SendOutcome::Sent)
    {
        Ok(None)
    } else {
        result
    };
    current.send_result_id = request_id;
    match result {
        Ok(message) => {
            if let Some(receipt) = current.send_receipts.get_mut(&request_id) {
                receipt.outcome = SendOutcome::Sent;
                if let Some(message) = message {
                    receipt.entry_id = Some(message.id);
                }
            }
            current.send_succeeded = true;
            current.send_results.insert(request_id, true);
            current.notice = "线程消息已发送".into();
        }
        Err(error) => {
            current.send_succeeded = false;
            let outcome = current
                .send_receipts
                .get_mut(&request_id)
                .map(|receipt| {
                    if receipt.outcome == SendOutcome::Sending {
                        receipt.outcome = SendOutcome::NotSent;
                    }
                    receipt.outcome
                })
                .unwrap_or(SendOutcome::NotSent);
            if outcome == SendOutcome::Unknown {
                current.notice =
                    format!("线程消息送达结果未知；请核对线程历史，不要重复发送。{error}");
            } else {
                current.send_results.insert(request_id, false);
                current.notice = format!("线程消息未发送：{error}");
            }
        }
    }
    persist_send_receipts(&mut current, send_receipt_store);
}

fn load_page(config: &Config, state: &Arc<Mutex<Snapshot>>, page: String, body: Value) {
    let requested_body = body.clone();
    let methods = match page.as_str() {
        "threads" => ("olderThreads", body),
        "routines" | "library" | "memory" | "memoryFile" => {
            let bot_id = state
                .lock()
                .ok()
                .and_then(|snapshot| snapshot.selected_bot.clone());
            let Some(bot_id) = bot_id else {
                set_offline(state, format!("加载 {page} 前请先选择一个 Bot。"));
                return;
            };
            let method = match page.as_str() {
                "routines" => "routines",
                "library" => "library",
                "memory" => "memory",
                _ => "memoryFile",
            };
            let mut body = body;
            body["botId"] = json!(bot_id);
            (method, body)
        }
        "workflows" => ("workflows", json!({})),
        "workflow" => ("workflow", body),
        "workflowVersions" => ("workflowVersions", body),
        "workflowVersion" => ("workflowVersion", body),
        "workflowRuns" => ("workflowRuns", body),
        "workflowRun" => ("workflowRun", body),
        "hello" => ("hello", json!({})),
        "agentModels" => ("agentModels", body),
        "usage" => ("usage", json!({})),
        "devices" => ("devices", json!({})),
        "cloud" => ("cloudStatus", json!({})),
        "network" => ("networkView", json!({})),
        "access" => ("accessRequests", json!({})),
        "pairing" => ("pairingRequests", json!({})),
        "screen" => ("screenStatus", json!({})),
        "voice" => ("voiceStatus", json!({})),
        "marketplace" => ("marketConnectors", json!({})),
        "skills" => ("skills", json!({})),
        "logins" => ("credentialLogins", json!({})),
        "updates" => ("hostUpdateStatus", json!({})),
        _ => {
            set_offline(state, format!("未知页面：{page}"));
            return;
        }
    };
    let token = match read_token(config) {
        Some(token) => token,
        None => {
            set_offline(state, format!("加载 {page} 前请先启动 Host。"));
            return;
        }
    };
    let client = match Client::builder().timeout(Duration::from_secs(20)).build() {
        Ok(client) => client,
        Err(error) => {
            set_offline(state, error.to_string());
            return;
        }
    };
    match api_call(&client, config, &token, methods.0, methods.1) {
        Ok(value) => {
            let mut value = value;
            if page == "agentModels" {
                value["_backend"] = requested_body["backend"].clone();
                value["_loginProfile"] = requested_body["loginProfile"].clone();
            }
            let rendered =
                serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
            let mut current = state.lock().expect("state lock");
            if page == "agentModels" {
                let selected = current
                    .bots
                    .iter()
                    .find(|bot| Some(&bot.id) == current.selected_bot.as_ref());
                if selected.is_some_and(|bot| {
                    bot.backend != requested_body["backend"].as_str().unwrap_or_default()
                        || bot.config["loginProfile"] != requested_body["loginProfile"]
                }) {
                    return;
                }
            }
            current.page_data.insert(page.clone(), rendered);
            current.notice = format!("{page} 数据已从官方 Host 刷新");
        }
        Err(error) => {
            let mut current = state.lock().expect("state lock");
            current
                .page_data
                .insert(page.clone(), format!("加载失败：{error}"));
            current.notice = format!("加载 {page} 失败：{error}");
        }
    }
}

fn api_action(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    method: String,
    mut body: Value,
    label: String,
    action_id: Option<u64>,
) {
    if let Some(id) = action_id {
        let mut current = state.lock().expect("state lock");
        if let Err(error) = reserve_api_action_receipt(&mut current, id) {
            current.notice = error.message().to_owned();
            return;
        }
    }
    let mut target_bot_id = body
        .get("botId")
        .or_else(|| body.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    if matches!(method.as_str(), "renameWork" | "dropWork") {
        let mut current = state.lock().expect("state lock");
        if let Err(reason) = thread_actions::validate_lifecycle(&current, &method, &mut body) {
            let message = format!("{label}未发送：{reason}");
            current.notice = message.clone();
            if let Some(id) = action_id {
                insert_api_action_receipt(
                    &mut current,
                    id,
                    label,
                    target_bot_id,
                    ApiActionOutcome::Rejected,
                    message,
                );
            }
            return;
        }
    }
    let permission = if method == "respondPermission" {
        let mut current = state.lock().expect("state lock");
        match permission_action_target(&current, &body) {
            Ok(target) => {
                target_bot_id = Some(target.2.clone());
                Some(target)
            }
            Err(error) => {
                let message = format!("{label}未发送：{error}");
                current.notice = message.clone();
                current.api_action_result_id = current.api_action_result_id.saturating_add(1);
                current.api_action_result_label = label.clone();
                if let Some(id) = action_id {
                    insert_api_action_receipt(
                        &mut current,
                        id,
                        label,
                        target_bot_id,
                        ApiActionOutcome::Rejected,
                        message,
                    );
                }
                return;
            }
        }
    } else {
        None
    };
    let token = match read_token(config) {
        Some(token) => token,
        None => {
            let message = format!("{label} 未发送：请先启动 Host。草稿已保留。");
            set_offline(state, message.clone());
            if let Some(id) = action_id {
                let mut current = state.lock().expect("state lock");
                insert_api_action_receipt(
                    &mut current,
                    id,
                    label,
                    target_bot_id,
                    ApiActionOutcome::NotSent,
                    message,
                );
            }
            return;
        }
    };
    let client = match Client::builder().timeout(Duration::from_secs(60)).build() {
        Ok(client) => client,
        Err(error) => {
            let message = format!("{label} 未发送：{error}。草稿已保留。");
            set_offline(state, message.clone());
            if let Some(id) = action_id {
                let mut current = state.lock().expect("state lock");
                insert_api_action_receipt(
                    &mut current,
                    id,
                    label,
                    target_bot_id,
                    ApiActionOutcome::NotSent,
                    message,
                );
            }
            return;
        }
    };
    let refresh_page = match method.as_str() {
        "saveRoutine" | "setRoutineEnabled" | "runRoutine" | "deleteRoutine"
        | "retryRoutineRun" => Some(("routines", json!({"botId": body["botId"].clone()}))),
        "createWorkflow" | "updateWorkflow" | "setWorkflowEnabled" | "startWorkflowRun"
        | "stopWorkflowRun" | "deleteWorkflow" | "retryWorkflowStep" => {
            Some(("workflows", json!({})))
        }
        _ => None,
    };
    let select_created_bot = method == "createBot";
    let stopped_bot = (method == "stop")
        .then(|| body["botId"].as_str().map(str::to_owned))
        .flatten();
    let lifecycle = matches!(method.as_str(), "renameWork" | "dropWork").then(|| {
        let current = state.lock().expect("state lock");
        let title = thread_actions::task_by_id(
            &current,
            body["botId"].as_str().unwrap_or_default(),
            body["taskId"].as_str().unwrap_or_default(),
        )
        .and_then(|task| task["title"].as_str().map(str::to_owned));
        (body.clone(), title)
    });
    let routine_edit_target = (method == "saveRoutine")
        .then(|| {
            Some((
                body["botId"].as_str()?.to_owned(),
                body["id"].as_str()?.to_owned(),
            ))
        })
        .flatten();
    let answer = api_call_classified(&client, config, &token, &method, body).and_then(|answer| {
        if let Some((bot_id, routine_id)) = &routine_edit_target
            && (answer["routine"]["botId"].as_str() != Some(bot_id.as_str())
                || answer["routine"]["id"].as_str() != Some(routine_id.as_str()))
        {
            return Err(ApiCallError {
                outcome: ApiActionOutcome::Unknown,
                message: "Host 的 Routine 保存响应缺少对应 Bot/Routine 身份；不能确认本次编辑。"
                    .into(),
            });
        }
        if method == "startThread" {
            validate_started_thread(&answer, target_bot_id.as_deref())?;
        }
        if let Some((entry_id, option_id, _)) = &permission {
            confirm_permission_action(
                state,
                entry_id,
                option_id.as_deref(),
                Duration::from_secs(5),
            )?;
        }
        Ok(answer)
    });
    match answer {
        Ok(answer) => {
            if method == "startThread" {
                target_bot_id = answer["botId"].as_str().map(str::to_owned);
            }
            let mut created_bot_id = None;
            let mut current = state.lock().expect("state lock");
            if let Some((body, previous_title)) = &lifecycle {
                thread_actions::project_lifecycle(
                    &mut current,
                    &method,
                    body,
                    previous_title.as_deref(),
                );
            }
            if method != "markRead" {
                current.notice = format!("{label}成功");
            }
            current.api_action_result_id = current.api_action_result_id.saturating_add(1);
            current.api_action_result_label = label.clone();
            if stopped_bot.is_some() && current.response_bot_id == stopped_bot {
                current.response_state = "stopped".into();
                current.response_bot_id = None;
            }
            if let Some(bot) = answer.get("bot").and_then(bot_from_value) {
                created_bot_id = Some(bot.id.clone());
                upsert_bot(&mut current.bots, bot);
                if select_created_bot {
                    current.selected_bot = created_bot_id.clone();
                } else if method != "updateBot" && current.selected_bot.is_none() {
                    current.selected_bot = current.bots.last().map(|bot| bot.id.clone());
                }
            }
            current.online = true;
            if let Some(id) = action_id {
                insert_api_action_receipt(
                    &mut current,
                    id,
                    label.clone(),
                    created_bot_id.clone().or(target_bot_id),
                    ApiActionOutcome::Succeeded,
                    format!("{label}成功"),
                );
            }
            drop(current);
            if method == "startThread" {
                sync_started_thread(
                    config,
                    state,
                    answer["botId"]
                        .as_str()
                        .expect("validated thread owner")
                        .to_owned(),
                    answer["taskId"]
                        .as_str()
                        .expect("validated task identity")
                        .to_owned(),
                );
            } else if let Some(bot_id) = created_bot_id.filter(|_| select_created_bot) {
                select_bot(config, state, bot_id);
            } else if let Some((page, body)) = refresh_page {
                load_page(config, state, page.to_owned(), body);
            }
        }
        Err(error) => {
            let mut current = state.lock().expect("state lock");
            let message = match error.outcome {
                ApiActionOutcome::Unknown if method == "createBot" => format!(
                    "{label}结果未知：请先核对 Bot 列表，再确认未创建后重试。草稿已保留。详情：{}",
                    error.message
                ),
                ApiActionOutcome::Unknown if method == "startThread" => format!(
                    "{label}结果未知：请先核对线程列表，确认未创建后再决定是否重试。描述已保留。详情：{}",
                    error.message
                ),
                ApiActionOutcome::Unknown => {
                    format!(
                        "{label}结果未知：请检查 Host 状态后再决定是否重试。草稿已保留。详情：{}",
                        error.message
                    )
                }
                _ => format!("{label}失败：{}。草稿已保留。", error.message),
            };
            current.notice = message.clone();
            current.api_action_result_id = current.api_action_result_id.saturating_add(1);
            current.api_action_result_label = label.clone();
            if let Some(id) = action_id {
                insert_api_action_receipt(
                    &mut current,
                    id,
                    label,
                    target_bot_id,
                    error.outcome,
                    message,
                );
            }
        }
    }
}

fn permission_message<'a>(snapshot: &'a Snapshot, entry_id: &str) -> Option<&'a Message> {
    snapshot
        .messages
        .iter()
        .chain(&snapshot.thread_messages)
        .chain(
            snapshot
                .task_attention
                .iter()
                .flat_map(|attention| &attention.entries),
        )
        .find(|message| message.id == entry_id && message.kind == "permission")
}

fn permission_action_target(
    snapshot: &Snapshot,
    body: &Value,
) -> Result<(String, Option<String>, String), &'static str> {
    let entry_id = body["entryId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("审批请求 ID 缺失")?;
    let message =
        permission_message(snapshot, entry_id).ok_or("当前会话中没有该审批请求，请刷新后核对")?;
    if message.data["status"] != "pending" || message.data["removed"] == true {
        return Err("该审批请求已处理或已过期，请核对当前待审批项");
    }
    let option_id = if body["optionId"].is_null() {
        None
    } else {
        let option_id = body["optionId"].as_str().ok_or("审批选项无效")?;
        if !message.data["options"]
            .as_array()
            .is_some_and(|options| options.iter().any(|option| option["optionId"] == option_id))
        {
            return Err("该选项不属于此审批请求");
        }
        Some(option_id.to_owned())
    };
    Ok((entry_id.to_owned(), option_id, message.bot_id.clone()))
}

fn confirm_permission_action(
    state: &Arc<Mutex<Snapshot>>,
    entry_id: &str,
    option_id: Option<&str>,
    timeout: Duration,
) -> Result<(), ApiCallError> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        {
            let current = state.lock().expect("state lock");
            if let Some(message) = permission_message(&current, entry_id) {
                let expected_status = if option_id.is_some() {
                    "answered"
                } else {
                    "cancelled"
                };
                if message.data["status"] == expected_status
                    && message.data["selected"].as_str() == option_id
                {
                    return Ok(());
                }
                if message.data["status"] != "pending" || message.data["removed"] == true {
                    return Err(ApiCallError {
                        outcome: ApiActionOutcome::Rejected,
                        message: "审批已过期或被其他决定处理，请核对该请求".into(),
                    });
                }
            }
        }
        if std::time::Instant::now() >= deadline {
            return Err(ApiCallError {
                outcome: ApiActionOutcome::Unknown,
                message: "Host 已接收请求，但尚未确认对应审批结果；请刷新核对，勿重复提交".into(),
            });
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn insert_api_action_receipt(
    snapshot: &mut Snapshot,
    id: u64,
    label: String,
    target_bot_id: Option<String>,
    outcome: ApiActionOutcome,
    message: String,
) {
    snapshot.api_action_reservations.remove(&id);
    debug_assert!(
        snapshot.api_action_receipts.contains_key(&id)
            || snapshot.api_action_receipts.len() < MAX_TRACKED_API_ACTIONS,
        "tracked API action must reserve a receipt slot before execution"
    );
    snapshot.api_action_receipts.insert(
        id,
        ApiActionReceipt {
            id,
            label,
            target_bot_id,
            outcome,
            message,
        },
    );
}

fn reserve_api_action_receipt(
    snapshot: &mut Snapshot,
    id: u64,
) -> Result<(), ApiActionAdmissionError> {
    if snapshot.api_action_receipts.contains_key(&id)
        || snapshot.api_action_reservations.contains(&id)
    {
        return Ok(());
    }
    if snapshot.api_action_receipts.len() + snapshot.api_action_reservations.len()
        >= MAX_TRACKED_API_ACTIONS
    {
        return Err(ApiActionAdmissionError::CapacityReached);
    }
    snapshot.api_action_reservations.insert(id);
    Ok(())
}

fn start_host(config: &Config, state: &Arc<Mutex<Snapshot>>, host_process: &HostProcess) {
    start_host_with_bind(config, state, host_process, HostBind::Loopback);
}

fn change_host_bind(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    host_process: &HostProcess,
    bind: HostBind,
) {
    let owned = {
        let mut managed = host_process.0.lock().expect("Host child process lock");
        match managed.as_mut().map(Child::try_wait) {
            Some(Ok(None)) => true,
            Some(Ok(Some(_))) => {
                *managed = None;
                false
            }
            Some(Err(_)) => {
                state.lock().expect("state lock").notice =
                    "无法确认 Host 子进程状态，未修改监听范围。".into();
                return;
            }
            None => false,
        }
    };
    if owned {
        if state.lock().expect("state lock").host_bind == Some(bind) {
            return;
        }
        stop_host(state, host_process);
    }
    start_host_with_bind(config, state, host_process, bind);
}

fn start_host_with_bind(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    host_process: &HostProcess,
    bind: HostBind,
) {
    if !is_loopback_url(&config.base_url) {
        state.lock().expect("state lock").notice =
            "当前连接的是远程 Host；不能从此客户端在本机启动它。".into();
        return;
    }
    let valid_control = remote::endpoint(&config.base_url).is_ok_and(|url| {
        remote::loopback(&url) && url.port_or_known_default() == Some(config.port)
    });
    if !valid_control {
        state.lock().expect("state lock").notice =
            "Host 启动地址必须是同端口的本机回环 URL。".into();
        return;
    }
    {
        let mut managed = host_process.0.lock().expect("Host child process lock");
        if let Some(child) = managed.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) => *managed = None,
                Ok(None) => {}
                Err(_) => {
                    state.lock().expect("state lock").notice =
                        "无法确认已有子进程状态，未启动另一个 Host。".into();
                    return;
                }
            }
        }
        if managed.is_none() {
            let mut current = state.lock().expect("state lock");
            current.host_owned = false;
            current.host_bind = None;
        }
    }
    if let Ok(client) = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        && let Ok(response) = client.get(format!("{}/health", config.base_url)).send()
        && response.status().is_success()
    {
        refresh(config, state);
        let mut current = state.lock().expect("state lock");
        if current.online {
            current.notice = "Host 已在运行；未安装、重启或接管现有服务。".into();
        }
        return;
    }
    let mut managed = host_process.0.lock().expect("Host child process lock");
    if let Some(child) = managed.as_mut() {
        match child.try_wait() {
            Ok(None) => {
                state.lock().expect("state lock").notice = "本客户端启动的 Host 正在运行。".into();
                return;
            }
            Ok(Some(_)) => *managed = None,
            Err(error) => {
                state.lock().expect("state lock").notice = format!("检查 Host 进程失败：{error}");
                return;
            }
        }
    }
    match ProcessCommand::new(&config.host_bin)
        .arg("serve")
        .arg("--port")
        .arg(config.port.to_string())
        .arg("--bind")
        .arg(bind.address())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => {
            *managed = Some(child);
            let mut current = state.lock().expect("state lock");
            current.host_status = "正在启动 Host…".into();
            current.host_owned = true;
            current.host_bind = Some(bind);
            current.notice = match bind {
                HostBind::Loopback => "已启动仅绑定本机回环地址的 Host；手机直连关闭。".into(),
                HostBind::PhoneAllInterfaces => "已按本次确认启用手机直连（0.0.0.0，所有 IPv4 接口）；手机须配对批准。关闭可恢复回环。".into(),
            };
        }
        Err(error) => set_offline(
            state,
            format!(
                "无法启动 Host：{error}。请安装官方 codync-host，或通过 CODYNC_HOST_BIN 指定已安装的可执行文件。"
            ),
        ),
    }
}

fn stop_host(state: &Arc<Mutex<Snapshot>>, host_process: &HostProcess) {
    let mut managed = host_process.0.lock().expect("Host child process lock");
    let Some(mut child) = managed.take() else {
        let mut current = state.lock().expect("state lock");
        current.host_owned = false;
        current.host_bind = None;
        current.notice = "当前 Host 不是由此客户端启动；为避免中断用户服务，不会停止它。".into();
        return;
    };
    let pid = child.id().to_string();
    {
        let mut current = state.lock().expect("state lock");
        current.host_owned = false;
        current.host_bind = None;
    }
    #[cfg(unix)]
    let terminate = ProcessCommand::new("/bin/kill")
        .args(["-TERM", &pid])
        .status();
    #[cfg(not(unix))]
    let terminate = child.kill();
    if terminate.is_err() {
        let _ = child.kill();
    }
    match child.wait() {
        Ok(status) => set_offline(state, format!("本客户端启动的 Host 已停止（{status}）。")),
        Err(error) => set_offline(state, format!("无法回收 Host 进程：{error}")),
    }
}

fn terminate_owned_host(host_process: &HostProcess) {
    let mut managed = host_process.0.lock().expect("Host child process lock");
    let Some(mut child) = managed.take() else {
        return;
    };
    #[cfg(unix)]
    let terminate = ProcessCommand::new("/bin/kill")
        .args(["-TERM", &child.id().to_string()])
        .status();
    #[cfg(not(unix))]
    let terminate = child.kill();
    if terminate.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
}

fn is_loopback_url(base_url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(base_url) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        ip.is_loopback()
    } else {
        host.eq_ignore_ascii_case("localhost")
    }
}

fn api_call(
    client: &Client,
    config: &Config,
    token: &str,
    method: &str,
    body: Value,
) -> Result<Value, String> {
    api_call_classified(client, config, token, method, body).map_err(|error| error.message)
}

struct ApiCallError {
    outcome: ApiActionOutcome,
    message: String,
}

fn api_call_classified(
    client: &Client,
    config: &Config,
    token: &str,
    method: &str,
    body: Value,
) -> Result<Value, ApiCallError> {
    if !is_loopback_url(&config.base_url) {
        return Err(ApiCallError {
            outcome: ApiActionOutcome::NotSent,
            message: "Host Bearer token 仅允许发送到本机 loopback URL".into(),
        });
    }
    let response = client
        .post(format!("{}/api/{method}", config.base_url))
        .bearer_auth(token)
        .json(&body)
        .send()
        .map_err(|error| ApiCallError {
            outcome: ApiActionOutcome::Unknown,
            message: error.to_string(),
        })?;
    let status = response.status();
    let value = response.json::<Value>().map_err(|error| ApiCallError {
        outcome: ApiActionOutcome::Unknown,
        message: format!("HTTP {status} 响应无法解析：{error}"),
    })?;
    if status.is_success() {
        Ok(value)
    } else {
        Err(ApiCallError {
            outcome: if status.is_client_error() {
                ApiActionOutcome::Rejected
            } else {
                ApiActionOutcome::Unknown
            },
            message: format!(
                "HTTP {status}: {}",
                value["error"]
                    .as_str()
                    .unwrap_or("Host API refused request")
            ),
        })
    }
}

fn read_token(config: &Config) -> Option<String> {
    env::var("CODYNC_TOKEN")
        .ok()
        .or_else(|| std::fs::read_to_string(&config.token_path).ok())
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn project_library_event(snapshot: &mut Snapshot, event: &Value) {
    let reset =
        || json!({"session": uuid::Uuid::new_v4().to_string(), "through": 0, "records": []});
    let kind = event["type"].as_str().unwrap_or_default();
    if matches!(kind, "hello" | "resync") {
        snapshot.library_updates = reset();
        return;
    }
    let mut record = if kind == "artifact" {
        json!({"kind": "artifact", "botId": event["artifact"]["botId"], "artifact": event["artifact"]})
    } else if kind == "entry"
        && (event["entry"]["data"]["files"]
            .as_array()
            .is_some_and(|files| !files.is_empty())
            || event["entry"]["data"]["attachments"]
                .as_array()
                .is_some_and(|files| !files.is_empty())
            || event["entry"]["data"]["removed"] == true)
    {
        json!({"kind": "files", "botId": event["entry"]["botId"]})
    } else {
        return;
    };
    if record.to_string().len() > 4096
        || record["botId"].as_str().is_none_or(|bot| {
            bot.is_empty()
                || bot.len() > 200
                || !bot
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
    {
        snapshot.library_updates = reset();
        return;
    }
    let sequence = match snapshot.library_updates["through"]
        .as_u64()
        .and_then(|sequence| sequence.checked_add(1))
    {
        Some(sequence) if snapshot.library_updates["records"].is_array() => sequence,
        _ => {
            snapshot.library_updates = reset();
            1
        }
    };
    record["sequence"] = sequence.into();
    snapshot.library_updates["through"] = sequence.into();
    if let Some(records) = snapshot.library_updates["records"].as_array_mut() {
        records.push(record);
        let excess = records.len().saturating_sub(128);
        records.drain(..excess).for_each(drop);
    }
}

fn save_page_data(snapshot: &mut Snapshot, page: &str, value: &Value) {
    if let Ok(rendered) = serde_json::to_string_pretty(value) {
        snapshot.page_data.insert(page.to_owned(), rendered);
    }
}

const COMPUTER_NAME_FALLBACK: &str = "This computer";
const COMPUTER_NAME_MAX_BYTES: usize = 4096;
const COMPUTER_ID_MAX_BYTES: usize = 256;

fn computer_id(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= COMPUTER_ID_MAX_BYTES && !id.contains('\0'))
        .map(str::to_owned)
}

fn computer_name(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|name| {
            !name.trim().is_empty() && name.len() <= COMPUTER_NAME_MAX_BYTES && !name.contains('\0')
        })
        .map(str::to_owned)
}

fn apply_computer_hello(
    current: &mut Snapshot,
    expected_generation: u64,
    expected_computer_id: Option<&str>,
    hello: &Value,
) {
    if current.computer_identity_generation != expected_generation {
        return;
    }
    let Some(id) = computer_id(&hello["computerId"]) else {
        return;
    };
    if expected_computer_id.is_some_and(|expected| expected != id) {
        return;
    }
    current.computer_id = Some(id);
    current.computer_name = Some(
        computer_name(&hello["name"]).unwrap_or_else(|| COMPUTER_NAME_FALLBACK.to_owned()),
    );
    current.computer_identity_generation = current.computer_identity_generation.wrapping_add(1);
}

#[cfg(test)]
fn apply_event(state: &Arc<Mutex<Snapshot>>, event: &Value) -> bool {
    apply_event_with_store(state, event, None)
}

fn apply_event_with_store(
    state: &Arc<Mutex<Snapshot>>,
    event: &Value,
    send_receipt_store: Option<&Arc<Mutex<send_receipts::Store>>>,
) -> bool {
    let mut current = state.lock().expect("state lock");
    current.online = true;
    current.host_status = "Host 已连接 · 流式事件中".into();
    project_library_event(&mut current, event);
    match event["type"].as_str().unwrap_or_default() {
        "hello" => {
            current.computer_id = computer_id(&event["computerId"]);
            current.computer_name = current
                .computer_id
                .as_ref()
                .map(|_| COMPUTER_NAME_FALLBACK.to_owned());
            current.computer_identity_generation =
                current.computer_identity_generation.wrapping_add(1);
            current.pending_revision = event["rev"].as_i64().unwrap_or(current.revision);
            current.catch_up_remaining = event["catchUp"].as_i64().unwrap_or(0).max(0);
            save_page_data(&mut current, "usage", &event["usage"]);
            save_page_data(&mut current, "network", &event["network"]);
            save_page_data(&mut current, "screen", &event["screen"]);
            if current.catch_up_remaining == 0 {
                current.revision = current.revision.max(current.pending_revision);
            }
        }
        "bot" if event["bot"]["deleted"] == true => {
            if let Some(id) = event["bot"]["id"].as_str() {
                current.bots.retain(|bot| bot.id != id);
                if current.selected_bot.as_deref() == Some(id) {
                    current.selected_bot = None;
                    current.messages.clear();
                    current.trace_messages.clear();
                    current.selected_thread = None;
                    current.thread_messages.clear();
                    current.thread_history_removed = None;
                    current.thread_title.clear();
                    current.thread_status.clear();
                    current.response_state = "idle".into();
                    current.response_bot_id = None;
                    current.response_after_seq = 0;
                }
            }
        }
        "bot" => {
            if let Some(bot) = bot_from_event(event) {
                if current.response_bot_id.as_deref() == Some(bot.id.as_str())
                    && matches!(bot.status.as_str(), "error" | "failed")
                {
                    current.response_state = "failed".into();
                    current.notice = "Agent 运行失败；请检查 Agent 安装与登录状态。".into();
                }
                upsert_bot(&mut current.bots, bot);
            }
        }
        "botDeleted" => {
            if let Some(id) = event["id"].as_str() {
                current.bots.retain(|bot| bot.id != id);
                if current.selected_bot.as_deref() == Some(id) {
                    current.selected_bot = None;
                    current.messages.clear();
                    current.trace_messages.clear();
                    current.selected_thread = None;
                    current.thread_messages.clear();
                    current.thread_history_removed = None;
                    current.thread_title.clear();
                    current.thread_status.clear();
                    current.response_state = "idle".into();
                    current.response_bot_id = None;
                    current.response_after_seq = 0;
                }
            }
        }
        "entry" if main_history::stale_main_entry(&current, &event["entry"]) => {}
        "entry" => {
            if let Some(entry) = event.get("entry") {
                current.main_history_updates.observe_entry(entry);
            }
            if let Some(entry) = event.get("entry") {
                reaction_actions::observe_event(&mut current, entry);
            }
            if let Some(entry) = event.get("entry") {
                main_history::observe_entry(&mut current, entry);
            }
            if let Some(entry) = event.get("entry") {
                thread_actions::observe_entry(&mut current, entry);
            }
            if let Some(entry) = event.get("entry")
                && confirm_live_send_entry(&mut current, entry)
            {
                persist_send_receipts(&mut current, send_receipt_store);
            }
            if event["entry"]["data"]["removed"] == true
                && let Some(id) = event["entry"]["id"].as_str()
            {
                current.messages.retain(|message| message.id != id);
                current.thread_messages.retain(|message| message.id != id);
            }
            if let Some(message) = event.get("entry").and_then(trace_message_from_entry)
                && current.selected_bot.as_deref() == Some(message.bot_id.as_str())
            {
                upsert_message_locked(&mut current.trace_messages, message);
            }
            if let Some(entry) = event.get("entry")
                && entry["kind"] == "agent"
                && entry["data"]["final"] == true
                && current.response_bot_id.as_deref() == entry["botId"].as_str()
                && entry["seq"].as_i64().unwrap_or_default() > current.response_after_seq
            {
                current.response_state = "replied".into();
                current.notice = "Bot 已完成回复".into();
            }
            if let Some(message) = event.get("entry").and_then(message_from_entry) {
                let selected = current.selected_bot.as_deref();
                if selected == Some(message.bot_id.as_str()) {
                    upsert_message_locked(&mut current.messages, message);
                } else if current
                    .selected_thread
                    .as_ref()
                    .is_some_and(|thread| thread.thread_id == message.bot_id)
                {
                    upsert_message_locked(&mut current.thread_messages, message);
                }
            }
        }
        "threadEntry" => {
            if let Some(entry) = event.get("entry")
                && event["thread"].as_str() == entry["botId"].as_str()
            {
                reaction_actions::observe_event(&mut current, entry);
                if confirm_live_send_entry(&mut current, entry) {
                    persist_send_receipts(&mut current, send_receipt_store);
                }
            }
            let event_thread = event["thread"].as_str();
            if let Some(selected) = current.selected_thread.as_ref()
                && event_thread == Some(selected.thread_id.as_str())
                && let Some(entry) = event.get("entry")
            {
                if entry["data"]["removed"] == true {
                    if let Some(id) = entry["id"].as_str() {
                        current.thread_messages.retain(|message| message.id != id);
                        if let Some(removed) = current.thread_history_removed.as_mut() {
                            removed.insert(id.to_owned());
                        }
                    }
                } else if let Some(message) = message_from_entry(entry) {
                    if let Some(removed) = current.thread_history_removed.as_mut() {
                        removed.remove(&message.id);
                    }
                    upsert_message_locked(&mut current.thread_messages, message);
                    current.thread_messages.sort_by_key(|entry| entry.seq);
                }
            }
        }
        "usage" => save_page_data(&mut current, "usage", &event["usage"]),
        "cloud" => save_page_data(&mut current, "cloud", &event["cloud"]),
        "network" => save_page_data(&mut current, "network", &event["network"]),
        "screen" => save_page_data(&mut current, "screen", &event["screen"]),
        "accessRequests" => save_page_data(&mut current, "access", &event["requests"]),
        "pairingRequests" => save_page_data(&mut current, "pairing", &event["requests"]),
        "artifact" => save_page_data(&mut current, "library", &event["artifact"]),
        "workflow" => save_page_data(&mut current, "workflows", event),
        "name" => {
            if current.computer_id.is_some()
                && let Some(name) = computer_name(&event["name"])
            {
                current.computer_name = Some(name);
                current.computer_identity_generation =
                    current.computer_identity_generation.wrapping_add(1);
            }
        }
        "resync" => return true,
        _ => {}
    }
    let kind = event["type"].as_str().unwrap_or_default();
    if kind != "hello" && current.catch_up_remaining > 0 {
        current.catch_up_remaining -= 1;
        if current.catch_up_remaining == 0 {
            current.revision = current.revision.max(current.pending_revision);
        }
    } else if kind != "hello" {
        let event_revision = event["rev"]
            .as_i64()
            .or_else(|| event["entry"]["rev"].as_i64())
            .or_else(|| event["bot"]["rev"].as_i64());
        if let Some(revision) = event_revision {
            current.revision = current.revision.max(revision);
        }
    }
    false
}

fn persist_send_receipts(
    snapshot: &mut Snapshot,
    store: Option<&Arc<Mutex<send_receipts::Store>>>,
) {
    let Some(store) = store else {
        return;
    };
    if let Err(error) = store
        .lock()
        .expect("send receipt store lock")
        .persist(&snapshot.send_receipts)
    {
        snapshot.notice = format!("本地发送回执未能安全保存；后续状态可能恢复为 Unknown。{error}");
    }
}

fn first_bot_to_select(state: &Arc<Mutex<Snapshot>>) -> Option<String> {
    let mut current = state.lock().expect("state lock");
    if current.selected_bot.is_none() {
        let first = current.bots.first().map(|bot| bot.id.clone());
        current.selected_bot = first.clone();
        return first;
    }
    None
}

fn bot_from_event(event: &Value) -> Option<BotSummary> {
    bot_from_value(event.get("bot")?)
}

fn bot_from_value(bot: &Value) -> Option<BotSummary> {
    Some(BotSummary {
        id: bot["id"].as_str()?.to_owned(),
        name: bot["name"].as_str().unwrap_or("未命名 Bot").to_owned(),
        backend: bot["backend"].as_str().unwrap_or("unknown").to_owned(),
        status: bot["status"].as_str().unwrap_or("idle").to_owned(),
        activity: bot["activity"].as_str().unwrap_or_default().to_owned(),
        unread: bot["unread"].as_i64().unwrap_or(0),
        config: bot.clone(),
    })
}

fn confirm_send_entry(current: &mut Snapshot, entry: &Value) -> bool {
    confirm_send_entry_with_unknown(current, entry, false)
}

fn confirm_live_send_entry(current: &mut Snapshot, entry: &Value) -> bool {
    confirm_send_entry_with_unknown(current, entry, true)
}

fn confirm_send_entry_with_unknown(
    current: &mut Snapshot,
    entry: &Value,
    allow_unknown: bool,
) -> bool {
    if entry["kind"] != "user" {
        return false;
    }
    let (Some(bot_id), Some(nonce), Some(entry_id)) = (
        entry["botId"].as_str(),
        entry["data"]["clientNonce"].as_str(),
        entry["id"].as_str(),
    ) else {
        return false;
    };
    if nonce.is_empty() {
        return false;
    }
    let mut confirmed_request_id = None;
    for receipt in current.send_receipts.values_mut() {
        if receipt.bot_id == bot_id
            && receipt.nonce == nonce
            && (receipt.outcome == SendOutcome::Sending
                || (allow_unknown && receipt.outcome == SendOutcome::Unknown))
            && receipt
                .entry_id
                .as_deref()
                .is_none_or(|existing| existing == entry_id)
        {
            receipt.outcome = SendOutcome::Sent;
            receipt.entry_id = Some(entry_id.to_owned());
            current.send_results.insert(receipt.id, true);
            confirmed_request_id = Some(receipt.id);
        }
    }
    if confirmed_request_id.is_some()
        && matches!(current.response_state.as_str(), "sending" | "unknown")
        && current.response_bot_id.as_deref() == Some(bot_id)
        && confirmed_request_id == Some(current.send_result_id)
    {
        current.response_state = "thinking".into();
        current.notice = "已通过指定 Host 历史项确认送达；未重发消息。".into();
    }
    confirmed_request_id.is_some()
}

fn upsert_bot(bots: &mut Vec<BotSummary>, bot: BotSummary) {
    if let Some(existing) = bots.iter_mut().find(|existing| existing.id == bot.id) {
        *existing = bot;
    } else {
        bots.push(bot);
    }
}

pub(crate) fn message_from_entry(entry: &Value) -> Option<Message> {
    entry_message(entry, true)
}

fn trace_message_from_entry(entry: &Value) -> Option<Message> {
    entry_message(entry, false)
}

fn entry_message(entry: &Value, chat_only: bool) -> Option<Message> {
    let data = entry.get("data").cloned().unwrap_or_else(|| json!({}));
    let kind = entry["kind"].as_str().unwrap_or("notice");
    // Match official Electron's `isChat`: tool traces/agent reasoning are not transcript rows,
    // but permission/decision/notice rows are. Keep accepted-but-unacknowledged user messages
    // out after Host says `removed`.
    let visible = if data["removed"] == true {
        false
    } else {
        match kind {
            "user" | "permission" => true,
            "agent" => data["final"] == true,
            "notice" => {
                data["memory"].is_null()
                    && data["memoryFile"].is_null()
                    && data["compaction"].is_null()
                    && data["handoff"]["status"] != "kept"
            }
            _ => false,
        }
    };
    if chat_only && !visible {
        return None;
    }
    let text = data["text"]
        .as_str()
        .or_else(|| data["output"].as_str())
        .or_else(|| data["detail"].as_str())
        .or_else(|| data["question"].as_str())
        .or_else(|| data["title"].as_str())
        .unwrap_or_default()
        .to_owned();
    if text.is_empty()
        && kind != "permission"
        && data["attachments"].as_array().is_none_or(Vec::is_empty)
        && data["files"].as_array().is_none_or(Vec::is_empty)
    {
        return None;
    }
    Some(Message {
        id: entry["id"].as_str()?.to_owned(),
        bot_id: entry["botId"].as_str().unwrap_or_default().to_owned(),
        seq: entry["seq"].as_i64().unwrap_or(0),
        rev: entry["rev"].as_i64().filter(|rev| *rev >= 0),
        kind: kind.to_owned(),
        text,
        status: data["status"].as_str().unwrap_or_default().to_owned(),
        data,
    })
}

fn upsert_message_locked(messages: &mut Vec<Message>, message: Message) {
    if let Some(existing) = messages
        .iter_mut()
        .find(|existing| existing.id == message.id)
    {
        *existing = message;
    } else {
        messages.push(message);
        messages.sort_by_key(|entry| entry.seq);
    }
}

fn bot_name(bots: &[BotSummary], id: &str) -> String {
    bots.iter()
        .find(|bot| bot.id == id)
        .map(|bot| bot.name.clone())
        .unwrap_or_else(|| "Bot".into())
}

fn set_online(state: &Arc<Mutex<Snapshot>>, notice: Option<String>) {
    let mut current = state.lock().expect("state lock");
    current.online = true;
    current.host_status = "Host 已连接".into();
    if let Some(notice) = notice {
        current.notice = notice;
    }
}

fn set_offline(state: &Arc<Mutex<Snapshot>>, notice: String) {
    let mut current = state.lock().expect("state lock");
    current.online = false;
    current.host_status = "Host 未连接".into();
    current.notice = notice;
}

#[cfg(all(test, unix))]
mod remote_lifecycle_test;

#[cfg(test)]
mod host_smoke_test;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abandoned_webhook_rotation_releases_pending_and_preserves_uncertainty() {
        let target = ("bot-a".to_owned(), "routine-a".to_owned());
        let state = Arc::new(Mutex::new(Snapshot::default()));
        state
            .lock()
            .unwrap()
            .routine_webhook_operations_pending
            .insert(target.clone());
        drop(RoutineWebhookOperationGuard::new(
            Arc::clone(&state),
            Some(target.clone()),
            true,
        ));
        let snapshot = state.lock().unwrap();
        assert!(
            !snapshot
                .routine_webhook_operations_pending
                .contains(&target)
        );
        assert!(
            snapshot
                .routine_webhook_rotation_uncertain
                .contains(&target)
        );
    }

    #[test]
    fn known_webhook_rotation_outcome_releases_pending_without_unknown_lock() {
        let target = ("bot-a".to_owned(), "routine-a".to_owned());
        let state = Arc::new(Mutex::new(Snapshot::default()));
        state
            .lock()
            .unwrap()
            .routine_webhook_operations_pending
            .insert(target.clone());
        let mut guard =
            RoutineWebhookOperationGuard::new(Arc::clone(&state), Some(target.clone()), true);
        guard.resolve(false);
        drop(guard);
        let snapshot = state.lock().unwrap();
        assert!(
            !snapshot
                .routine_webhook_operations_pending
                .contains(&target)
        );
        assert!(
            !snapshot
                .routine_webhook_rotation_uncertain
                .contains(&target)
        );
    }

    #[test]
    fn abandoned_webhook_read_releases_operation_without_rotation_uncertainty() {
        let target = ("bot-a".to_owned(), "routine-a".to_owned());
        let state = Arc::new(Mutex::new(Snapshot::default()));
        state
            .lock()
            .unwrap()
            .routine_webhook_operations_pending
            .insert(target.clone());
        drop(RoutineWebhookOperationGuard::new(
            Arc::clone(&state),
            Some(target.clone()),
            false,
        ));
        let snapshot = state.lock().unwrap();
        assert!(
            !snapshot
                .routine_webhook_operations_pending
                .contains(&target)
        );
        assert!(
            !snapshot
                .routine_webhook_rotation_uncertain
                .contains(&target)
        );
    }

    #[test]
    fn delayed_queue_send_ack_preserves_live_sent_and_withdrawn_entries() {
        for status in ["sent", "cancelled"] {
            let (base_url, requests, server) = delayed_history_fixture(1);
            let token_path =
                env::temp_dir().join(format!("nsh-queue-token-{}", uuid::Uuid::new_v4()));
            std::fs::write(&token_path, "isolated-fixture-token").unwrap();
            let config = Config {
                port: reqwest::Url::parse(&base_url).unwrap().port().unwrap(),
                base_url,
                host_bin: "unused-fixture".into(),
                token_path: token_path.clone(),
            };
            let state = Arc::new(Mutex::new(Snapshot {
                selected_bot: Some("queue-bot".into()),
                ..Snapshot::default()
            }));
            let action_state = state.clone();
            let sending = thread::spawn(move || {
                send_message(
                    &config,
                    &action_state,
                    1,
                    "queued turn".into(),
                    vec![],
                    json!({"botId":"queue-bot"}),
                );
            });
            let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(request.bot_id, "queue-bot");
            let queued = json!({"id":"queue-entry","botId":"queue-bot","seq":1,"kind":"user",
                "data":{"text":"queued turn","status":"queued"}});
            let mut live = queued.clone();
            live["data"]["status"] = json!(status);
            if status == "cancelled" {
                live["data"]["removed"] = json!(true);
            }
            apply_event(&state, &json!({"type":"entry","entry":queued}));
            apply_event(&state, &json!({"type":"entry","entry":live}));
            request
                .respond
                .send((200, json!({"entry":queued})))
                .unwrap();
            sending.join().unwrap();
            server.join().unwrap();
            std::fs::remove_file(token_path).unwrap();
            let current = state.lock().unwrap();
            assert_eq!(current.send_results.get(&1), Some(&true));
            if status == "sent" {
                assert_eq!(current.messages.len(), 1);
                assert_eq!(current.messages[0].status, "sent");
            } else {
                assert!(
                    current.messages.is_empty(),
                    "withdrawn message resurrected by HTTP acknowledgement"
                );
            }
        }
    }

    #[test]
    fn queued_followup_does_not_reorder_delayed_first_final() {
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("queue-bot".into()),
            ..Snapshot::default()
        }));
        for entry in [
            json!({"id":"first","botId":"queue-bot","seq":1,"kind":"user","data":{"text":"first","status":"sent"}}),
            json!({"id":"reply","botId":"queue-bot","seq":2,"kind":"agent","data":{"text":"partial","final":false}}),
            json!({"id":"followup","botId":"queue-bot","seq":3,"kind":"user","data":{"text":"followup","status":"queued"}}),
            json!({"id":"reply","botId":"queue-bot","seq":2,"kind":"agent","data":{"text":"final","final":true}}),
        ] {
            apply_event(&state, &json!({"type":"entry","entry":entry}));
        }
        let current = state.lock().unwrap();
        assert_eq!(
            current
                .messages
                .iter()
                .map(|message| message.id.as_str())
                .collect::<Vec<_>>(),
            vec!["first", "reply", "followup"]
        );
    }

    type DroppedSendRequest = (Value, std::sync::mpsc::Sender<()>);

    fn dropped_send_fixture() -> (
        String,
        std::sync::mpsc::Receiver<DroppedSendRequest>,
        std::thread::JoinHandle<()>,
    ) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            use std::io::{BufRead, BufReader, Read};
            let (stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(stream);
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let (release, wait) = std::sync::mpsc::channel();
            sender
                .send((serde_json::from_slice(&body).unwrap(), release))
                .unwrap();
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            reader.get_ref().shutdown(std::net::Shutdown::Both).unwrap();
        });
        (format!("http://{address}"), receiver, server)
    }

    #[test]
    fn lost_send_ack_preserves_nonce_confirmed_sse_and_final() {
        lost_send_ack_contract(true);
    }

    #[test]
    fn lost_send_ack_stays_unknown_until_a_late_matching_sse_arrives() {
        lost_send_ack_contract(false);
    }

    fn lost_send_ack_contract(with_sse: bool) {
        let (base_url, requests, server) = dropped_send_fixture();
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "fixture-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("delivery-bot".into()),
            ..Snapshot::default()
        }));
        let sending_state = state.clone();
        let sending = thread::spawn(move || {
            send_message(
                &config,
                &sending_state,
                1,
                "unique delivery".into(),
                vec![],
                json!({"botId":"delivery-bot"}),
            )
        });
        let (body, release) = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            body["clientNonce"]
                .as_str()
                .is_some_and(|nonce| !nonce.is_empty())
        );
        if with_sse {
            apply_event(
                &state,
                &json!({"type":"entry","entry":{"id":"delivered-user","botId":"delivery-bot","seq":1,"kind":"user","data":{"text":"unique delivery","status":"sent","clientNonce":body["clientNonce"]}}}),
            );
            apply_event(
                &state,
                &json!({"type":"entry","entry":{"id":"delivered-final","botId":"delivery-bot","seq":2,"kind":"agent","data":{"text":"done","final":true}}}),
            );
        }
        release.send(()).unwrap();
        sending.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        if with_sse {
            assert_eq!(current.send_results.get(&1), Some(&true));
            assert_eq!(current.response_state, "replied");
            assert_eq!(current.messages.len(), 2);
        } else {
            assert_ne!(current.send_results.get(&1), Some(&false));
            assert_ne!(current.response_state, "failed");
            let receipt = &current.send_receipts[&1];
            assert_eq!(receipt.outcome, SendOutcome::Unknown);
            assert_eq!(receipt.nonce, body["clientNonce"]);
            drop(current);
            let mut entry = json!({"id":"late-user","botId":"other-bot","kind":"user","seq":1,"data":{"text":"unique delivery","clientNonce":body["clientNonce"]}});
            apply_event(&state, &json!({"type":"entry","entry":entry}));
            assert_eq!(
                state.lock().unwrap().send_receipts[&1].outcome,
                SendOutcome::Unknown
            );
            entry["botId"] = json!("delivery-bot");
            apply_event(&state, &json!({"type":"entry","entry":entry}));
            let current = state.lock().unwrap();
            assert_eq!(current.send_receipts[&1].outcome, SendOutcome::Sent);
            assert_eq!(
                current.send_receipts[&1].entry_id.as_deref(),
                Some("late-user")
            );
            assert_eq!(current.send_results.get(&1), Some(&true));
        }
    }

    #[test]
    fn delivery_preflight_failure_is_not_sent_and_keeps_nonce() {
        let directory = tempfile::tempdir().unwrap();
        let config = Config {
            base_url: "http://127.0.0.1:1".into(),
            port: 1,
            host_bin: "unused".into(),
            token_path: directory.path().join("absent-token"),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("a".into()),
            ..Snapshot::default()
        }));
        send_message(
            &config,
            &state,
            9,
            "local draft".into(),
            vec![],
            json!({"botId":"a"}),
        );
        let current = state.lock().unwrap();
        assert_eq!(current.send_receipts[&9].outcome, SendOutcome::NotSent);
        assert!(!current.send_receipts[&9].nonce.is_empty());
        assert_eq!(current.send_results.get(&9), Some(&false));
    }

    #[test]
    fn thread_delivery_preflight_retains_classified_retryable_result() {
        let directory = tempfile::tempdir().unwrap();
        let config = Config {
            base_url: "http://127.0.0.1:1".into(),
            port: 1,
            host_bin: "unused".into(),
            token_path: directory.path().join("absent-token"),
        };
        let state = Arc::new(Mutex::new(Snapshot::default()));
        send_thread_message(
            &config,
            &state,
            91,
            "thread draft".into(),
            vec![],
            ThreadSelection {
                bot_id: "thread-bot".into(),
                task_id: "thread-task".into(),
                thread_id: "thread-id".into(),
            },
        );
        let current = state.lock().unwrap();
        let receipt = &current.send_receipts[&91];
        assert_eq!(receipt.outcome, SendOutcome::NotSent);
        assert_eq!(receipt.bot_id, "thread-id");
        assert!(!receipt.nonce.is_empty());
        assert_eq!(current.send_results.get(&91), Some(&false));
    }

    #[test]
    fn thread_delivery_dropped_response_uses_nonce_confirmation() {
        for with_sse in [false, true] {
            let (base_url, requests, server) = dropped_send_fixture();
            let directory = tempfile::tempdir().unwrap();
            let token_path = directory.path().join("token");
            std::fs::write(&token_path, "fixture-token").unwrap();
            let config = Config {
                base_url,
                port: 0,
                host_bin: "fixture".into(),
                token_path,
            };
            let target = ThreadSelection {
                bot_id: "thread-bot".into(),
                task_id: "thread-task".into(),
                thread_id: "thread-id".into(),
            };
            let state = Arc::new(Mutex::new(Snapshot {
                selected_thread: Some(target.clone()),
                ..Snapshot::default()
            }));
            let sending_state = state.clone();
            let sending = thread::spawn(move || {
                send_thread_message(
                    &config,
                    &sending_state,
                    92,
                    "unique thread".into(),
                    vec![],
                    target,
                )
            });
            let (body, release) = requests.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(body["botId"], "thread-bot");
            assert_eq!(body["taskId"], "thread-task");
            let entry = json!({"id":"thread-user","botId":"thread-id","seq":1,"kind":"user","data":{"text":"unique thread","clientNonce":body["clientNonce"]}});
            if with_sse {
                apply_event(
                    &state,
                    &json!({"type":"threadEntry","thread":"thread-id","entry":entry}),
                );
            }
            release.send(()).unwrap();
            sending.join().unwrap();
            server.join().unwrap();
            let current = state.lock().unwrap();
            let receipt = &current.send_receipts[&92];
            assert_eq!(receipt.nonce, body["clientNonce"]);
            if with_sse {
                assert_eq!(receipt.outcome, SendOutcome::Sent);
                assert_eq!(receipt.entry_id.as_deref(), Some("thread-user"));
                assert_eq!(current.send_results.get(&92), Some(&true));
            } else {
                assert_eq!(receipt.outcome, SendOutcome::Unknown);
                assert_ne!(current.send_results.get(&92), Some(&false));
                drop(current);
                apply_event(
                    &state,
                    &json!({"type":"threadEntry","thread":"thread-id","entry":entry}),
                );
                assert_eq!(
                    state.lock().unwrap().send_receipts[&92].outcome,
                    SendOutcome::Sent
                );
            }
        }
    }

    #[test]
    fn thread_history_observation_does_not_auto_confirm_unknown_receipt() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "fixture-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path,
        };
        let target = ThreadSelection {
            bot_id: "bot".into(),
            task_id: "task".into(),
            thread_id: "thread".into(),
        };
        let mut initial = Snapshot {
            selected_bot: Some("bot".into()),
            selected_thread: Some(target.clone()),
            response_state: "unknown".into(),
            response_bot_id: Some("bot".into()),
            send_result_id: 93,
            ..Snapshot::default()
        };
        initial.send_receipts.insert(
            93,
            SendReceipt {
                id: 93,
                bot_id: "thread".into(),
                nonce: "thread-nonce".into(),
                entry_id: None,
                outcome: SendOutcome::Unknown,
            },
        );
        let state = Arc::new(Mutex::new(initial));
        let loading_state = state.clone();
        let loading = thread::spawn(move || load_thread(&config, &loading_state, target));
        let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(request.bot_id, "bot");
        request.respond.send((200, json!({"thread":{"title":"Thread"},"entries":[
            {"id":"wrong-owner","botId":"bot","seq":1,"kind":"user","data":{"text":"wrong lane","clientNonce":"thread-nonce"}},
            {"id":"confirmed-thread","botId":"thread","seq":2,"kind":"user","data":{"text":"sent","clientNonce":"thread-nonce"}}
        ]}))).unwrap();
        loading.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.send_receipts[&93].outcome, SendOutcome::Unknown);
        assert_eq!(current.send_receipts[&93].entry_id, None);
        assert!(current.thread_messages.iter().any(|message| {
            message.id == "confirmed-thread"
                && message.bot_id == "thread"
                && message.data["clientNonce"] == "thread-nonce"
        }));
        assert_eq!(current.response_state, "unknown");
        assert_eq!(current.response_bot_id.as_deref(), Some("bot"));
    }

    #[test]
    fn main_history_observation_does_not_auto_confirm_unknown_receipt() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let config = Config {
            base_url,
            port: 0,
            host_bin: "unused".into(),
            token_path: PathBuf::new(),
        };
        let mut snapshot = Snapshot {
            selected_bot: Some("a".into()),
            response_state: "unknown".into(),
            response_bot_id: Some("a".into()),
            send_result_id: 3,
            ..Snapshot::default()
        };
        snapshot.send_receipts.insert(
            3,
            SendReceipt {
                id: 3,
                bot_id: "a".into(),
                nonce: "known-nonce".into(),
                entry_id: None,
                outcome: SendOutcome::Unknown,
            },
        );
        let state = Arc::new(Mutex::new(snapshot));
        let selection_state = state.clone();
        let selection = thread::spawn(move || {
            select_bot_with_token(&config, &selection_state, "a".into(), "fixture-token")
        });
        requests.recv_timeout(Duration::from_secs(5)).unwrap().respond.send((200, json!({"entries":[
            {"id":"confirmed-user","botId":"a","kind":"user","seq":5,"data":{"text":"submitted","clientNonce":"known-nonce"}},
            {"id":"historical-final","botId":"a","kind":"agent","seq":6,"data":{"text":"old reply","final":true}}
        ]}))).unwrap();
        selection.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.send_receipts[&3].outcome, SendOutcome::Unknown);
        assert_eq!(current.send_receipts[&3].entry_id, None);
        assert!(current.messages.iter().any(|message| {
            message.id == "confirmed-user"
                && message.bot_id == "a"
                && message.data["clientNonce"] == "known-nonce"
        }));
        assert_ne!(current.response_state, "replied");
    }

    #[test]
    fn delivery_http_rejection_is_distinct_from_unknown_transport() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "fixture-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "unused".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("a".into()),
            ..Snapshot::default()
        }));
        let sending_state = state.clone();
        let sending = thread::spawn(move || {
            send_message(
                &config,
                &sending_state,
                1,
                "rejected".into(),
                vec![],
                json!({"botId":"a"}),
            )
        });
        requests
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .respond
            .send((400, json!({"error":"fixture rejected"})))
            .unwrap();
        sending.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.send_receipts[&1].outcome, SendOutcome::Rejected);
        assert_eq!(current.send_results.get(&1), Some(&false));
    }

    struct DelayedHistoryRequest {
        bot_id: String,
        respond: std::sync::mpsc::Sender<(u16, Value)>,
    }

    fn delayed_history_fixture(
        request_count: usize,
    ) -> (
        String,
        std::sync::mpsc::Receiver<DelayedHistoryRequest>,
        std::thread::JoinHandle<()>,
    ) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (request_sender, request_receiver) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let mut handlers = Vec::with_capacity(request_count);
            for _ in 0..request_count {
                let (mut stream, _) = listener.accept().unwrap();
                let request_sender = request_sender.clone();
                handlers.push(std::thread::spawn(move || {
                    use std::io::{BufRead, BufReader, Read, Write};

                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut content_length = 0;
                    loop {
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        if line == "\r\n" || line == "\n" {
                            break;
                        }
                        if let Some((name, value)) = line.split_once(':')
                            && name.eq_ignore_ascii_case("content-length")
                        {
                            content_length = value.trim().parse::<usize>().unwrap();
                        }
                    }
                    let mut request_body = vec![0; content_length];
                    reader.read_exact(&mut request_body).unwrap();
                    let request: Value = serde_json::from_slice(&request_body).unwrap();
                    let (response_sender, response_receiver) = std::sync::mpsc::channel();
                    request_sender
                        .send(DelayedHistoryRequest {
                            bot_id: request["botId"].as_str().unwrap().to_owned(),
                            respond: response_sender,
                        })
                        .unwrap();
                    let (status, response) = response_receiver.recv().unwrap();
                    let response_body = serde_json::to_vec(&response).unwrap();
                    let reason = if status == 200 {
                        "OK"
                    } else {
                        "Service Unavailable"
                    };
                    write!(
                        stream,
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        response_body.len()
                    )
                    .unwrap();
                    stream.write_all(&response_body).unwrap();
                }));
            }
            for handler in handlers {
                handler.join().unwrap();
            }
        });
        (format!("http://127.0.0.1:{port}"), request_receiver, server)
    }

    fn history_entry(id: &str, bot_id: &str, seq: i64, kind: &str, text: &str) -> Value {
        json!({
            "id": id,
            "botId": bot_id,
            "seq": seq,
            "kind": kind,
            "data": {"text": text}
        })
    }

    fn live_message(id: &str, bot_id: &str, seq: i64, kind: &str, text: &str) -> Message {
        Message {
            id: id.into(),
            bot_id: bot_id.into(),
            seq,
            rev: None,
            kind: kind.into(),
            text: text.into(),
            status: "complete".into(),
            data: json!({"text":text}),
        }
    }

    #[test]
    fn failed_history_response_preserves_live_sse_entry_and_reply_state() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("a".into()),
            messages: vec![live_message("a-before", "a", 1, "user", "before")],
            trace_messages: vec![live_message("a-before", "a", 1, "user", "before")],
            response_state: "thinking".into(),
            response_bot_id: Some("a".into()),
            response_after_seq: 1,
            ..Snapshot::default()
        }));
        let selection_state = state.clone();
        let selection = std::thread::spawn(move || {
            select_bot_with_token(&config, &selection_state, "a".into(), "fixture-token");
        });
        let request = requests.recv().unwrap();
        apply_event(
            &state,
            &json!({"type":"entry","entry":{"id":"a-live-final","botId":"a","seq":2,"kind":"agent","data":{"text":"live reply","final":true}}}),
        );
        request
            .respond
            .send((503, json!({"error":"offline"})))
            .unwrap();
        selection.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.selected_bot.as_deref(), Some("a"));
        assert_eq!(current.messages.len(), 2);
        assert_eq!(current.messages[0].id, "a-before");
        assert_eq!(current.messages[1].id, "a-live-final");
        assert_eq!(current.trace_messages.len(), 2);
        assert_eq!(current.response_state, "replied");
        assert_eq!(current.response_bot_id.as_deref(), Some("a"));
        assert!(!current.online);
    }

    #[test]
    fn successful_history_request_merges_live_sse_over_history_and_preserves_reply_state() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("a".into()),
            response_state: "thinking".into(),
            response_bot_id: Some("a".into()),
            response_after_seq: 1,
            ..Snapshot::default()
        }));
        let selection_state = state.clone();
        let selection = std::thread::spawn(move || {
            select_bot_with_token(&config, &selection_state, "a".into(), "fixture-token");
        });
        let request = requests.recv().unwrap();
        apply_event(
            &state,
            &json!({"type":"entry","entry":{"id":"a-live-final","botId":"a","seq":2,"kind":"agent","data":{"text":"live reply","final":true}}}),
        );
        request.respond.send((200, json!({"entries":[
            {"id":"a-live-final","botId":"a","seq":2,"kind":"agent","data":{"text":"stale history reply","final":true}},
            history_entry("a-history", "a", 1, "user", "history")
        ]}))).unwrap();
        selection.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.messages.len(), 2);
        assert_eq!(current.messages[1].text, "live reply");
        assert_eq!(current.response_state, "replied");
        assert_eq!(current.response_bot_id.as_deref(), Some("a"));
    }

    #[test]
    fn failed_same_bot_history_from_thread_restores_thread_without_cross_transcript_merge() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };
        let previous_thread = ThreadSelection {
            bot_id: "a".into(),
            task_id: "task-t".into(),
            thread_id: "thread-t".into(),
        };
        let thread_message = live_message("thread-old", "thread-t", 8, "user", "thread row");
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("a".into()),
            messages: vec![live_message("main-old", "a", 1, "user", "main history")],
            selected_thread: Some(previous_thread.clone()),
            thread_messages: vec![thread_message.clone()],
            ..Snapshot::default()
        }));
        let selection_state = state.clone();
        let selection = std::thread::spawn(move || {
            select_bot_with_token(&config, &selection_state, "a".into(), "fixture-token");
        });
        let request = requests.recv().unwrap();
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"thread-t","entry":history_entry("late-thread", "thread-t", 9, "user", "late thread")}),
        );
        apply_event(
            &state,
            &json!({"type":"entry","entry":history_entry("main-live", "a", 2, "user", "main live")}),
        );
        request
            .respond
            .send((503, json!({"error":"offline"})))
            .unwrap();
        selection.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.selected_thread, Some(previous_thread));
        assert_eq!(current.thread_messages, vec![thread_message]);
        assert_eq!(current.messages.len(), 2);
        assert_eq!(current.messages[0].id, "main-old");
        assert_eq!(current.messages[1].id, "main-live");
        assert!(current.messages.iter().all(|message| message.bot_id == "a"));
    }

    #[test]
    fn historical_final_entry_does_not_complete_current_response() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("a".into()),
            response_state: "thinking".into(),
            response_bot_id: Some("a".into()),
            response_after_seq: 2,
            ..Snapshot::default()
        }));
        let selection_state = state.clone();
        let selection = std::thread::spawn(move || {
            select_bot_with_token(&config, &selection_state, "a".into(), "fixture-token");
        });
        let request = requests.recv().unwrap();
        request.respond.send((200, json!({"entries":[{"id":"old-final","botId":"a","seq":3,"kind":"agent","data":{"text":"historical final","final":true}}]}))).unwrap();
        selection.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.messages.len(), 1);
        assert_eq!(current.response_state, "thinking");
        assert_eq!(current.response_bot_id.as_deref(), Some("a"));
        assert_eq!(current.response_after_seq, 2);
    }

    #[test]
    fn older_history_does_not_restore_messages_after_selected_bot_deletion() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "fixture-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("a".into()),
            bots: vec![BotSummary {
                id: "a".into(),
                name: "Bot A".into(),
                backend: "fixture".into(),
                status: "idle".into(),
                activity: String::new(),
                unread: 0,
                config: json!({"id":"a"}),
            }],
            messages: vec![live_message("a-current", "a", 20, "user", "current")],
            trace_messages: vec![live_message("a-trace", "a", 20, "user", "current")],
            ..Snapshot::default()
        }));
        let request_state = state.clone();
        let request_config = config.clone();
        {
            let mut current = state.lock().unwrap();
            current.main_history = main_history::MainHistory::initial("a".into(), 0);
            current.main_history.finish_initial(
                &json!({"entries":[history_entry("a-current", "a", 20, "user", "current")]}),
            );
        }
        let request = std::thread::spawn(move || {
            main_history::enqueue(&request_state, None, |request| {
                main_history::load(&request_config, &request_state, request);
                true
            });
        });
        let history_request = requests.recv().unwrap();
        assert_eq!(history_request.bot_id, "a");

        apply_event(&state, &json!({"type":"botDeleted","id":"a"}));
        history_request
            .respond
            .send((
                200,
                json!({"entries":[history_entry("a-old", "a", 3, "user", "old history")]}),
            ))
            .unwrap();
        request.join().unwrap();
        server.join().unwrap();

        let current = state.lock().unwrap();
        assert!(current.selected_bot.is_none());
        assert!(current.messages.is_empty());
        assert!(current.trace_messages.is_empty());
    }

    #[test]
    fn history_reload_does_not_restore_a_live_removed_last_message() {
        for status in [200, 503] {
            let (base_url, requests, server) = delayed_history_fixture(1);
            let config = Config {
                base_url,
                port: 0,
                host_bin: "fixture".into(),
                token_path: PathBuf::new(),
            };
            let old = live_message("removed-last", "a", 1, "user", "removed message");
            let state = Arc::new(Mutex::new(Snapshot {
                selected_bot: Some("a".into()),
                messages: vec![old.clone()],
                trace_messages: vec![old],
                ..Snapshot::default()
            }));
            let selection_state = state.clone();
            let selection = std::thread::spawn(move || {
                select_bot_with_token(&config, &selection_state, "a".into(), "fixture-token");
            });
            let request = requests.recv().unwrap();
            apply_event(
                &state,
                &json!({"type":"entry","entry":{"id":"removed-last","botId":"a","seq":1,"kind":"user","data":{"text":"removed message","removed":true}}}),
            );
            request.respond.send((status, json!({"entries":[history_entry("removed-last", "a", 1, "user", "stale history")]}))).unwrap();
            selection.join().unwrap();
            server.join().unwrap();
            let current = state.lock().unwrap();
            assert!(current.messages.is_empty());
            assert!(
                current
                    .trace_messages
                    .iter()
                    .any(|entry| entry.id == "removed-last" && entry.data["removed"] == true)
            );
        }
    }

    fn run_aba_history_race(stale_status: u16, stale_response: Value) -> Snapshot {
        let (base_url, requests, server) = delayed_history_fixture(3);
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("a".into()),
            messages: vec![live_message("a-before", "a", 1, "user", "before")],
            selected_thread: Some(ThreadSelection {
                bot_id: "a".into(),
                task_id: "a-before-task".into(),
                thread_id: "a-before-thread".into(),
            }),
            response_state: "replied".into(),
            response_bot_id: Some("a".into()),
            response_after_seq: 1,
            ..Snapshot::default()
        }));
        let first_state = state.clone();
        let first_config = config.clone();
        let first = std::thread::spawn(move || {
            select_bot_with_token(&first_config, &first_state, "a".into(), "fixture-token");
        });
        let first_request = requests.recv().unwrap();
        assert_eq!(first_request.bot_id, "a");

        let second_state = state.clone();
        let second_config = config.clone();
        let second = std::thread::spawn(move || {
            select_bot_with_token(&second_config, &second_state, "b".into(), "fixture-token");
        });
        let second_request = requests.recv().unwrap();
        assert_eq!(second_request.bot_id, "b");
        second_request
            .respond
            .send((
                200,
                json!({"entries":[history_entry("b-history", "b", 2, "user", "B history")]}),
            ))
            .unwrap();
        second.join().unwrap();

        let third_state = state.clone();
        let third_config = config.clone();
        let third = std::thread::spawn(move || {
            select_bot_with_token(&third_config, &third_state, "a".into(), "fixture-token");
        });
        let third_request = requests.recv().unwrap();
        assert_eq!(third_request.bot_id, "a");
        {
            let mut current = state.lock().unwrap();
            current.selected_thread = Some(ThreadSelection {
                bot_id: "a".into(),
                task_id: "a-r2-task".into(),
                thread_id: "a-r2-thread".into(),
            });
            current.messages = vec![live_message("a-r2-live", "a", 42, "agent", "R2 live")];
            current.trace_messages = vec![live_message("a-r2-trace", "a", 41, "tool", "R2 trace")];
            current.response_state = "streaming".into();
            current.response_bot_id = Some("a".into());
            current.response_after_seq = 40;
            current.notice = "R2 current status".into();
            current.online = true;
            current.host_status = "Host 已连接".into();
        }

        first_request
            .respond
            .send((stale_status, stale_response))
            .unwrap();
        first.join().unwrap();
        let after_stale_reply = state.lock().unwrap().clone();

        third_request
            .respond
            .send((200, json!({"entries":[]})))
            .unwrap();
        third.join().unwrap();
        server.join().unwrap();
        after_stale_reply
    }

    fn assert_r2_state_preserved(snapshot: &Snapshot) {
        assert_eq!(snapshot.selected_bot.as_deref(), Some("a"));
        assert_eq!(
            snapshot.selected_thread.as_ref().unwrap().thread_id,
            "a-r2-thread"
        );
        assert_eq!(
            snapshot.messages,
            vec![live_message("a-r2-live", "a", 42, "agent", "R2 live")]
        );
        assert_eq!(
            snapshot.trace_messages,
            vec![live_message("a-r2-trace", "a", 41, "tool", "R2 trace")]
        );
        assert_eq!(snapshot.response_state, "streaming");
        assert_eq!(snapshot.response_bot_id.as_deref(), Some("a"));
        assert_eq!(snapshot.response_after_seq, 40);
        assert_eq!(snapshot.notice, "R2 current status");
        assert!(snapshot.online);
        assert_eq!(snapshot.host_status, "Host 已连接");
    }

    #[test]
    fn bot_tombstone_removes_roster_selection_and_chat() {
        let state = Arc::new(Mutex::new(Snapshot::default()));
        apply_event(
            &state,
            &json!({"type":"bot","bot":{"id":"b1","name":"Bot"}}),
        );
        state.lock().unwrap().selected_bot = Some("b1".into());
        {
            let mut current = state.lock().unwrap();
            current.selected_thread = Some(ThreadSelection {
                bot_id: "b1".into(),
                task_id: "task-1".into(),
                thread_id: "thread-1".into(),
            });
            current.thread_messages = vec![live_message("thread-entry", "b1", 2, "user", "thread")];
            current.thread_title = "旧线程".into();
            current.thread_status = "working".into();
            current.response_state = "thinking".into();
            current.response_bot_id = Some("b1".into());
            current.response_after_seq = 1;
        }
        apply_event(
            &state,
            &json!({"type":"entry","entry":{"id":"u1","botId":"b1","kind":"user","data":{"text":"hi"}}}),
        );
        apply_event(
            &state,
            &json!({"type":"bot","bot":{"id":"b1","deleted":true}}),
        );
        let current = state.lock().unwrap();
        assert!(current.bots.is_empty());
        assert!(current.selected_bot.is_none());
        assert!(current.messages.is_empty());
        assert!(current.selected_thread.is_none());
        assert!(current.thread_messages.is_empty());
        assert!(current.thread_title.is_empty());
        assert!(current.thread_status.is_empty());
        assert_eq!(current.response_state, "idle");
        assert!(current.response_bot_id.is_none());
        assert_eq!(current.response_after_seq, 0);
    }

    #[test]
    fn bot_deleted_event_clears_selected_thread_and_response_state() {
        let state = Arc::new(Mutex::new(Snapshot::default()));
        apply_event(
            &state,
            &json!({"type":"bot","bot":{"id":"b2","name":"Bot 2"}}),
        );
        {
            let mut current = state.lock().unwrap();
            current.selected_bot = Some("b2".into());
            current.selected_thread = Some(ThreadSelection {
                bot_id: "b2".into(),
                task_id: "task-2".into(),
                thread_id: "thread-2".into(),
            });
            current.thread_messages =
                vec![live_message("thread-entry-2", "b2", 2, "user", "thread")];
            current.response_state = "replied".into();
            current.response_bot_id = Some("b2".into());
            current.response_after_seq = 2;
        }
        apply_event(&state, &json!({"type":"botDeleted","id":"b2"}));
        let current = state.lock().unwrap();
        assert!(current.bots.is_empty());
        assert!(current.selected_bot.is_none());
        assert!(current.selected_thread.is_none());
        assert!(current.thread_messages.is_empty());
        assert_eq!(current.response_state, "idle");
        assert!(current.response_bot_id.is_none());
        assert_eq!(current.response_after_seq, 0);
    }

    #[test]
    fn delayed_send_ack_does_not_restore_response_state_after_bot_deletion() {
        use std::io::{BufRead, BufReader, Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (request_sender, request_receiver) = std::sync::mpsc::channel();
        let (response_sender, response_receiver) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut content_length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    content_length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut request_body = vec![0; content_length];
            reader.read_exact(&mut request_body).unwrap();
            request_sender
                .send(serde_json::from_slice::<Value>(&request_body).unwrap())
                .unwrap();
            let response_body = serde_json::to_vec(&response_receiver.recv().unwrap()).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response_body.len()
            )
            .unwrap();
            stream.write_all(&response_body).unwrap();
        });

        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "isolated-test-token").unwrap();
        let config = Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "fixture".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot {
            bots: vec![BotSummary {
                id: "b1".into(),
                name: "Bot 1".into(),
                backend: "claude".into(),
                status: "working".into(),
                activity: String::new(),
                unread: 0,
                config: json!({"id":"b1","name":"Bot 1"}),
            }],
            selected_bot: Some("b1".into()),
            notice: "正在发送".into(),
            ..Snapshot::default()
        }));
        let send_state = state.clone();
        let send_config = config.clone();
        let send = std::thread::spawn(move || {
            send_message(
                &send_config,
                &send_state,
                71,
                "hello".into(),
                Vec::new(),
                json!({"botId":"b1"}),
            );
        });

        let request = request_receiver.recv().unwrap();
        assert_eq!(request["botId"], "b1");
        apply_event(&state, &json!({"type":"botDeleted","id":"b1"}));
        response_sender
            .send(json!({"entry":history_entry("user-71","b1",71,"user","hello")}))
            .unwrap();
        send.join().unwrap();
        server.join().unwrap();

        let current = state.lock().unwrap();
        assert!(current.selected_bot.is_none());
        assert!(current.bots.is_empty());
        assert!(current.messages.is_empty());
        assert_eq!(current.response_state, "idle");
        assert!(current.response_bot_id.is_none());
        assert_eq!(current.notice, "正在发送");
        assert_eq!(current.send_results.get(&71), Some(&true));
    }

    #[test]
    fn thread_history_load_keeps_live_thread_entries_received_while_loading() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "isolated-test-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path,
        };
        let old_thread = ThreadSelection {
            bot_id: "b1".into(),
            task_id: "old-task".into(),
            thread_id: "old-thread".into(),
        };
        let target_thread = ThreadSelection {
            bot_id: "b1".into(),
            task_id: "target-task".into(),
            thread_id: "target-thread".into(),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            selected_thread: Some(old_thread.clone()),
            thread_messages: vec![live_message("old-entry", "b1", 1, "user", "old thread")],
            thread_title: "Old thread".into(),
            thread_status: "idle".into(),
            response_state: "thinking".into(),
            response_bot_id: Some("b1".into()),
            response_after_seq: 9,
            ..Snapshot::default()
        }));
        let load_state = state.clone();
        let load_config = config.clone();
        let load_selection = target_thread.clone();
        let load = std::thread::spawn(move || {
            load_thread(&load_config, &load_state, load_selection);
        });
        let request = requests.recv().unwrap();
        assert_eq!(request.bot_id, "b1");
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"target-thread","entry":history_entry("live-during-load","b1",11,"user","live entry")}),
        );
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"target-thread","entry":{"id":"thread-history","botId":"b1","seq":10,"kind":"user","data":{"text":"live replacement","status":"streaming"}}}),
        );
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"target-thread","entry":{"id":"thread-final","botId":"target-thread","seq":12,"kind":"agent","data":{"text":"thread reply","final":true}}}),
        );
        request
            .respond
            .send((
                200,
                json!({
                    "thread":{"title":"target thread","status":"working"},
                    "entries":[history_entry("thread-history","b1",10,"user","history entry")]
                }),
            ))
            .unwrap();
        load.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.selected_thread, Some(target_thread));
        assert!(
            current
                .thread_messages
                .iter()
                .any(|message| message.id == "live-during-load")
        );
        assert!(
            !current
                .thread_messages
                .iter()
                .any(|message| message.id == "old-entry")
        );
        let live_replacement = current
            .thread_messages
            .iter()
            .find(|message| message.id == "thread-history")
            .unwrap();
        assert_eq!(live_replacement.text, "live replacement");
        assert_eq!(live_replacement.status, "streaming");
        assert_eq!(current.thread_title, "target thread");
        assert_eq!(current.response_state, "thinking");
        assert_eq!(current.response_bot_id.as_deref(), Some("b1"));
        assert_eq!(current.response_after_seq, 9);
        assert!(current.thread_history_removed.is_none());
    }

    #[test]
    fn failed_thread_history_load_keeps_target_live_entries() {
        assert_failed_thread_live_entries("b1", false);
        assert_failed_thread_live_entries("b1", true);
    }

    #[test]
    fn failed_thread_history_load_keeps_target_entries_without_cross_bot_restore() {
        assert_failed_thread_live_entries("old-bot", false);
    }

    fn assert_failed_thread_live_entries(previous_bot: &str, same_thread: bool) {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "fixture-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path,
        };
        let target = ThreadSelection {
            bot_id: "b1".into(),
            task_id: "task".into(),
            thread_id: "target".into(),
        };
        let previous = if same_thread {
            target.clone()
        } else {
            ThreadSelection {
                bot_id: previous_bot.into(),
                task_id: "old-task".into(),
                thread_id: "old-thread".into(),
            }
        };
        let state = Arc::new(Mutex::new(Snapshot {
            selected_thread: Some(previous),
            thread_messages: vec![live_message(
                "old-entry",
                previous_bot,
                1,
                "user",
                "previous transcript",
            )],
            response_state: "thinking".into(),
            response_bot_id: Some("main-bot".into()),
            response_after_seq: 40,
            ..Snapshot::default()
        }));
        let load_state = state.clone();
        let load_target = target.clone();
        let load = std::thread::spawn(move || load_thread(&config, &load_state, load_target));
        let request = requests.recv().unwrap();
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"target","entry":history_entry("target-live", "target", 12, "user", "live target")}),
        );
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"target","entry":{"id":"target-final","botId":"target","seq":13,"kind":"agent","data":{"text":"thread final","final":true}}}),
        );
        request
            .respond
            .send((503, json!({"error":"offline"})))
            .unwrap();
        load.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.selected_thread, Some(target));
        assert!(
            current
                .thread_messages
                .iter()
                .any(|message| message.id == "target-live")
        );
        assert_eq!(
            current
                .thread_messages
                .iter()
                .any(|message| message.id == "old-entry"),
            same_thread
        );
        assert_eq!(current.response_state, "thinking");
        assert_eq!(current.response_bot_id.as_deref(), Some("main-bot"));
        assert_eq!(current.response_after_seq, 40);
    }

    #[test]
    fn stale_thread_history_failure_does_not_overwrite_different_selection() {
        for replacement_bot in ["b1", "b2"] {
            let (base_url, requests, server) = delayed_history_fixture(2);
            let directory = tempfile::tempdir().unwrap();
            let token_path = directory.path().join("token");
            std::fs::write(&token_path, "fixture-token").unwrap();
            let config = Config {
                base_url,
                port: 0,
                host_bin: "fixture".into(),
                token_path,
            };
            let state = Arc::new(Mutex::new(Snapshot::default()));
            let old_thread = ThreadSelection {
                bot_id: "b1".into(),
                task_id: "old-task".into(),
                thread_id: "old-thread".into(),
            };
            let first_state = state.clone();
            let first_config = config.clone();
            let first =
                std::thread::spawn(move || load_thread(&first_config, &first_state, old_thread));
            let first_request = requests.recv().unwrap();
            let replacement = ThreadSelection {
                bot_id: replacement_bot.into(),
                task_id: "new-task".into(),
                thread_id: "new-thread".into(),
            };
            let second_state = state.clone();
            let second =
                std::thread::spawn(move || load_thread(&config, &second_state, replacement));
            let second_request = requests.recv().unwrap();
            second_request.respond.send((200, json!({"thread":{"title":"Replacement","status":"working"},"entries":[history_entry("new-history", "new-thread", 20, "user", "current history")]}))).unwrap();
            second.join().unwrap();
            apply_event(
                &state,
                &json!({"type":"threadEntry","thread":"new-thread","entry":history_entry("new-live", "new-thread", 21, "user", "current live")}),
            );
            let expected = state.lock().unwrap().clone();
            first_request
                .respond
                .send((503, json!({"error":"stale failure"})))
                .unwrap();
            first.join().unwrap();
            server.join().unwrap();
            assert_eq!(*state.lock().unwrap(), expected);
        }
    }

    #[test]
    fn failed_thread_history_load_restores_previous_thread_state() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "isolated-test-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path,
        };
        let old_thread = ThreadSelection {
            bot_id: "b1".into(),
            task_id: "old-task".into(),
            thread_id: "old-thread".into(),
        };
        let target_thread = ThreadSelection {
            bot_id: "b1".into(),
            task_id: "target-task".into(),
            thread_id: "target-thread".into(),
        };
        let old_message = live_message("old-entry", "b1", 1, "user", "old thread");
        let state = Arc::new(Mutex::new(Snapshot {
            selected_thread: Some(old_thread.clone()),
            thread_messages: vec![old_message.clone()],
            thread_title: "Old thread".into(),
            thread_status: "idle".into(),
            ..Snapshot::default()
        }));
        let load_state = state.clone();
        let load_config = config.clone();
        let load_selection = target_thread.clone();
        let load = std::thread::spawn(move || {
            load_thread(&load_config, &load_state, load_selection);
        });
        let request = requests.recv().unwrap();
        request
            .respond
            .send((503, json!({"error":"temporary offline"})))
            .unwrap();
        load.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.selected_thread, Some(old_thread));
        assert_eq!(current.thread_messages, vec![old_message]);
        assert_eq!(current.thread_title, "Old thread");
        assert_eq!(current.thread_status, "idle");
        assert!(current.notice.contains("加载线程失败"));
    }

    #[test]
    fn invalid_thread_history_request_preserves_existing_chat_and_thread() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "isolated-test-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path,
        };
        let existing = ThreadSelection {
            bot_id: "owner".into(),
            task_id: "existing-task".into(),
            thread_id: "existing-thread".into(),
        };
        let chat = live_message("main-entry", "owner", 3, "user", "main chat");
        let thread_entry = live_message(
            "thread-entry",
            "existing-thread",
            4,
            "user",
            "existing thread",
        );
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("owner".into()),
            selected_thread: Some(existing.clone()),
            messages: vec![chat.clone()],
            trace_messages: vec![chat.clone()],
            thread_messages: vec![thread_entry.clone()],
            thread_title: "Existing thread".into(),
            thread_status: "done".into(),
            response_state: "thinking".into(),
            response_bot_id: Some("owner".into()),
            response_after_seq: 3,
            history_request_generation: 7,
            ..Snapshot::default()
        }));
        let target = ThreadSelection {
            bot_id: "owner".into(),
            task_id: "invalid-task".into(),
            thread_id: "invalid-thread".into(),
        };
        let loading = state.clone();
        let worker = thread::spawn(move || load_thread(&config, &loading, target));
        let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        request
            .respond
            .send((404, json!({"error":"unknown thread"})))
            .unwrap();
        worker.join().unwrap();
        server.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(current.selected_bot.as_deref(), Some("owner"));
        assert_eq!(current.selected_thread, Some(existing));
        assert_eq!(current.messages, vec![chat.clone()]);
        assert_eq!(current.trace_messages, vec![chat]);
        assert_eq!(current.thread_messages, vec![thread_entry]);
        assert_eq!(current.thread_title, "Existing thread");
        assert_eq!(current.thread_status, "done");
        assert_eq!(current.response_state, "thinking");
        assert_eq!(current.response_bot_id.as_deref(), Some("owner"));
        assert_eq!(current.response_after_seq, 3);
        assert_eq!(current.history_request_generation, 7);
        assert!(current.thread_history_removed.is_none());
        assert!(current.online);
        assert!(current.notice.contains("加载线程失败"));
    }

    #[test]
    fn thread_tombstone_removes_only_the_selected_thread_entry() {
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("main-bot".into()),
            selected_thread: Some(ThreadSelection {
                bot_id: "main-bot".into(),
                task_id: "task".into(),
                thread_id: "target-thread".into(),
            }),
            messages: vec![live_message("main-row", "main-bot", 1, "user", "main")],
            thread_messages: vec![live_message(
                "thread-row",
                "target-thread",
                2,
                "user",
                "queued",
            )],
            response_state: "thinking".into(),
            response_bot_id: Some("main-bot".into()),
            response_after_seq: 10,
            ..Snapshot::default()
        }));
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"other-thread","entry":{"id":"thread-row","botId":"other-thread","seq":2,"kind":"user","data":{"text":"queued","removed":true}}}),
        );
        assert_eq!(state.lock().unwrap().thread_messages.len(), 1);
        apply_event(
            &state,
            &json!({"type":"threadEntry","thread":"target-thread","entry":{"id":"thread-row","botId":"target-thread","seq":2,"kind":"user","data":{"text":"queued","removed":true}}}),
        );
        let current = state.lock().unwrap();
        assert!(current.thread_messages.is_empty());
        assert_eq!(current.messages.len(), 1);
        assert_eq!(current.response_state, "thinking");
        assert_eq!(current.response_after_seq, 10);
    }

    #[test]
    fn thread_tombstone_during_history_load_cannot_resurrect_the_last_entry() {
        for (status, same_thread) in [(200, true), (503, true), (200, false), (503, false)] {
            let (base_url, requests, server) = delayed_history_fixture(1);
            let directory = tempfile::tempdir().unwrap();
            let token_path = directory.path().join("token");
            std::fs::write(&token_path, "fixture-token").unwrap();
            let config = Config {
                base_url,
                port: 0,
                host_bin: "fixture".into(),
                token_path,
            };
            let target = ThreadSelection {
                bot_id: "main-bot".into(),
                task_id: "task".into(),
                thread_id: "target-thread".into(),
            };
            let previous = if same_thread {
                target.clone()
            } else {
                ThreadSelection {
                    thread_id: "previous-thread".into(),
                    ..target.clone()
                }
            };
            let previous_messages = vec![live_message(
                if same_thread {
                    "removed-last"
                } else {
                    "previous-row"
                },
                &previous.thread_id,
                2,
                "user",
                "queued",
            )];
            let state = Arc::new(Mutex::new(Snapshot {
                selected_thread: Some(previous.clone()),
                thread_messages: previous_messages.clone(),
                thread_title: "Target thread".into(),
                thread_status: "working".into(),
                response_state: "thinking".into(),
                response_bot_id: Some("main-bot".into()),
                ..Snapshot::default()
            }));
            let load_state = state.clone();
            let load_target = target.clone();
            let load = std::thread::spawn(move || load_thread(&config, &load_state, load_target));
            let request = requests.recv().unwrap();
            apply_event(
                &state,
                &json!({"type":"threadEntry","thread":"target-thread","entry":history_entry("removed-last", "target-thread", 2, "user", "queued")}),
            );
            apply_event(
                &state,
                &json!({"type":"threadEntry","thread":"target-thread","entry":{"id":"removed-last","botId":"target-thread","seq":2,"kind":"user","data":{"text":"queued","removed":true}}}),
            );
            request.respond.send((status, json!({
                "thread":{"title":"Target thread","status":"working"},
                "entries":[history_entry("removed-last", "target-thread", 2, "user", "stale history")]
            }))).unwrap();
            load.join().unwrap();
            server.join().unwrap();
            let current = state.lock().unwrap();
            if status == 503 && !same_thread {
                assert_eq!(current.selected_thread, Some(previous));
                assert_eq!(current.thread_messages, previous_messages);
            } else {
                assert!(current.thread_messages.is_empty(), "history HTTP {status}");
                assert_eq!(current.selected_thread, Some(target));
            }
            assert_eq!(current.response_state, "thinking");
            assert_eq!(current.response_bot_id.as_deref(), Some("main-bot"));
            assert!(current.thread_history_removed.is_none());
        }
    }

    #[test]
    fn history_token_preflight_keeps_current_bot_and_thread_state() {
        let directory = tempfile::tempdir().unwrap();
        let config = Config {
            base_url: "http://127.0.0.1:0".into(),
            port: 0,
            host_bin: "fixture".into(),
            token_path: directory.path().join("missing-token"),
        };
        let selected = ThreadSelection {
            bot_id: "bot".into(),
            task_id: "task".into(),
            thread_id: "thread".into(),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("bot".into()),
            selected_thread: Some(selected.clone()),
            messages: vec![live_message("main", "bot", 1, "user", "main draft")],
            thread_messages: vec![live_message("thread-row", "thread", 2, "user", "thread")],
            response_state: "thinking".into(),
            response_bot_id: Some("bot".into()),
            response_after_seq: 5,
            ..Snapshot::default()
        }));
        let before = state.lock().unwrap().clone();
        select_bot(&config, &state, "other-bot".into());
        load_thread(
            &config,
            &state,
            ThreadSelection {
                thread_id: "other-thread".into(),
                ..selected
            },
        );
        let current = state.lock().unwrap();
        assert_eq!(current.selected_bot, before.selected_bot);
        assert_eq!(current.selected_thread, before.selected_thread);
        assert_eq!(current.messages, before.messages);
        assert_eq!(current.thread_messages, before.thread_messages);
        assert_eq!(current.response_state, before.response_state);
        assert_eq!(current.response_bot_id, before.response_bot_id);
        assert_eq!(current.response_after_seq, before.response_after_seq);
        assert_eq!(
            current.history_request_generation,
            before.history_request_generation
        );
        assert!(current.thread_history_removed.is_none());
        assert!(!current.online);
        assert!(current.notice.contains("加载线程前请先启动 Host"));
    }

    #[test]
    fn parses_bot_and_message_wire_shapes() {
        let bot = bot_from_event(&json!({"bot":{"id":"b1","name":"小助手","backend":"claude","status":"working","activity":"思考"}})).unwrap();
        assert_eq!(bot.id, "b1");
        let msg = message_from_entry(
            &json!({"id":"e1","botId":"b1","kind":"agent","data":{"text":"流式回复","final":true}}),
        )
        .unwrap();
        assert_eq!(msg.text, "流式回复");
    }

    #[test]
    fn routes_live_thread_entries_only_to_the_selected_thread() {
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("bot-1".into()),
            selected_thread: Some(ThreadSelection {
                bot_id: "bot-1".into(),
                task_id: "task-1".into(),
                thread_id: "thread-1".into(),
            }),
            ..Snapshot::default()
        }));
        apply_event(
            &state,
            &json!({
                "type":"threadEntry",
                "rev":8,
                "thread":"thread-1",
                "entry":{"id":"thread-entry-1","botId":"thread-1","seq":3,"kind":"agent","data":{"text":"thread reply","final":true}}
            }),
        );
        let current = state.lock().unwrap();
        assert_eq!(current.thread_messages.len(), 1);
        assert_eq!(current.thread_messages[0].text, "thread reply");
        assert!(current.messages.is_empty());
        drop(current);

        apply_event(
            &state,
            &json!({
                "type":"threadEntry",
                "rev":9,
                "thread":"some-other-thread",
                "entry":{"id":"unrelated","botId":"some-other-thread","seq":4,"kind":"agent","data":{"text":"not selected","final":true}}
            }),
        );
        assert_eq!(state.lock().unwrap().thread_messages.len(), 1);
    }

    #[test]
    fn catch_up_cursor_advances_only_after_all_announced_events() {
        let state = Arc::new(Mutex::new(Snapshot::default()));
        apply_event(&state, &json!({"type":"hello","rev":20,"catchUp":2}));
        apply_event(
            &state,
            &json!({"type":"bot","rev":10,"bot":{"id":"b1","name":"Bot"}}),
        );
        assert_eq!(state.lock().unwrap().revision, 0);
        apply_event(
            &state,
            &json!({"type":"entry","rev":15,"entry":{"id":"e1","botId":"b1","seq":1,"kind":"user","data":{"text":"hi"}}}),
        );
        assert_eq!(state.lock().unwrap().revision, 20);
    }

    #[test]
    fn computer_name_follows_session_identity_and_fences_stale_hello_results() {
        let state = Arc::new(Mutex::new(Snapshot::default()));
        apply_event(
            &state,
            &json!({"type":"hello","rev":1,"catchUp":0,"computerId":"computer-a"}),
        );
        let (generation, revision) = {
            let current = state.lock().unwrap();
            assert_eq!(current.computer_id.as_deref(), Some("computer-a"));
            assert_eq!(current.computer_name.as_deref(), Some(COMPUTER_NAME_FALLBACK));
            (current.computer_identity_generation, current.revision)
        };

        apply_event(&state, &json!({"type":"name","name":"Workshop"}));
        assert_eq!(state.lock().unwrap().computer_name.as_deref(), Some("Workshop"));
        {
            let mut current = state.lock().unwrap();
            apply_computer_hello(
                &mut current,
                generation,
                Some("computer-a"),
                &json!({"computerId":"computer-a","name":"stale name"}),
            );
            assert_eq!(current.computer_name.as_deref(), Some("Workshop"));
            assert_eq!(current.revision, revision);
        }

        apply_event(
            &state,
            &json!({"type":"hello","rev":1,"catchUp":0,"computerId":"computer-b"}),
        );
        let current = state.lock().unwrap();
        assert_eq!(current.computer_id.as_deref(), Some("computer-b"));
        assert_eq!(current.computer_name.as_deref(), Some(COMPUTER_NAME_FALLBACK));
    }

    #[test]
    fn computer_name_rejects_unbounded_or_unowned_name_events() {
        let state = Arc::new(Mutex::new(Snapshot::default()));
        apply_event(&state, &json!({"type":"name","name":"orphan"}));
        assert!(state.lock().unwrap().computer_id.is_none());

        apply_event(
            &state,
            &json!({"type":"hello","rev":1,"catchUp":0,"computerId":"computer-a"}),
        );
        let long_name = "x".repeat(COMPUTER_NAME_MAX_BYTES + 1);
        apply_event(&state, &json!({"type":"name","name":long_name}));
        assert_eq!(
            state.lock().unwrap().computer_name.as_deref(),
            Some(COMPUTER_NAME_FALLBACK)
        );
        apply_event(&state, &json!({"type":"name","name":"Known name"}));
        apply_event(&state, &json!({"type":"name","name":""}));
        assert_eq!(state.lock().unwrap().computer_name.as_deref(), Some("Known name"));
    }

    #[test]
    fn interrupted_catch_up_can_replay_from_the_previous_cursor() {
        let state = Arc::new(Mutex::new(Snapshot {
            revision: 20,
            ..Snapshot::default()
        }));
        apply_event(&state, &json!({"type":"hello","rev":30,"catchUp":2}));
        apply_event(
            &state,
            &json!({"type":"bot","rev":25,"bot":{"id":"b1","name":"Bot"}}),
        );
        assert_eq!(state.lock().unwrap().revision, 20);
        apply_event(&state, &json!({"type":"hello","rev":30,"catchUp":2}));
        assert_eq!(state.lock().unwrap().catch_up_remaining, 2);
        assert_eq!(state.lock().unwrap().revision, 20);
    }

    #[test]
    fn hides_tool_and_partial_agent_entries_but_keeps_final_chat_rows() {
        assert!(
            message_from_entry(
                &json!({"id":"t1","botId":"b1","kind":"thought","data":{"text":"private thought"}})
            )
            .is_none()
        );
        assert!(
            message_from_entry(
                &json!({"id":"tool1","botId":"b1","kind":"tool","data":{"title":"Read file","output":"contents"}})
            )
            .is_none()
        );
        assert!(
            message_from_entry(
                &json!({"id":"n1","botId":"b1","kind":"notice","data":{"memory":{}}})
            )
            .is_none()
        );
        assert!(message_from_entry(&json!({"id":"a1","botId":"b1","seq":2,"kind":"agent","data":{"text":"partial","final":false}})).is_none());
    }

    #[test]
    fn transcript_filter_matches_official_chat_rows_and_omits_agent_trace_entries() {
        for kind in ["thought", "tool", "plan"] {
            assert!(message_from_entry(&json!({"id":"internal","botId":"b1","kind":kind,"data":{"text":"not a chat row"}})).is_none(), "{kind}");
        }
        assert!(message_from_entry(&json!({"id":"partial","botId":"b1","kind":"agent","data":{"text":"unfinished","final":false}})).is_none());
        assert!(message_from_entry(&json!({"id":"removed","botId":"b1","kind":"user","data":{"text":"withdrawn","removed":true}})).is_none());
        assert!(message_from_entry(&json!({"id":"decision","botId":"b1","kind":"notice","data":{"decision":true,"text":"Choose","status":"pending"}})).is_some());
        assert!(message_from_entry(&json!({"id":"approval","botId":"b1","kind":"permission","data":{"status":"pending","title":"Approve"}})).is_some());
        assert!(message_from_entry(&json!({"id":"handoff","botId":"b1","kind":"notice","data":{"text":"kept","handoff":{"status":"kept"}}})).is_none());
    }

    #[test]
    fn streaming_trace_is_retained_and_withdrawn_queue_rows_are_removed() {
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("b1".into()),
            ..Snapshot::default()
        }));
        apply_event(
            &state,
            &json!({"type":"entry","entry":{"id":"u1","botId":"b1","seq":1,"kind":"user","data":{"text":"queued","status":"pending"}}}),
        );
        apply_event(
            &state,
            &json!({"type":"entry","entry":{"id":"a1","botId":"b1","seq":2,"kind":"agent","data":{"text":"chunk one","final":false}}}),
        );
        apply_event(
            &state,
            &json!({"type":"entry","entry":{"id":"a1","botId":"b1","seq":2,"kind":"agent","data":{"text":"chunk one two","final":false}}}),
        );
        {
            let current = state.lock().unwrap();
            assert_eq!(current.messages.len(), 1);
            assert_eq!(current.trace_messages.len(), 2);
            assert_eq!(current.trace_messages[1].text, "chunk one two");
        }
        apply_event(
            &state,
            &json!({"type":"entry","entry":{"id":"u1","botId":"b1","seq":1,"kind":"user","data":{"text":"queued","removed":true}}}),
        );
        let current = state.lock().unwrap();
        assert!(current.messages.is_empty());
        assert_eq!(current.trace_messages[0].data["removed"], true);
    }

    #[test]
    fn final_agent_sse_event_completes_the_response_state() {
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("b1".into()),
            response_state: "thinking".into(),
            response_bot_id: Some("b1".into()),
            response_after_seq: 2,
            ..Snapshot::default()
        }));
        apply_event(
            &state,
            &json!({"type":"entry","rev":3,"entry":{"id":"a1","botId":"b1","seq":3,"kind":"agent","data":{"text":"done","final":true}}}),
        );
        let current = state.lock().unwrap();
        assert_eq!(current.response_state, "replied");
        assert_eq!(current.messages.len(), 1);
        assert_eq!(current.messages[0].text, "done");
    }

    #[test]
    fn only_loopback_host_urls_can_receive_auth_tokens() {
        assert!(is_loopback_url("http://127.0.0.1:19222"));
        assert!(is_loopback_url("http://[::1]:19222"));
        assert!(is_loopback_url("http://localhost:19222"));
        assert!(!is_loopback_url("http://example.com:19222"));
        assert!(!is_loopback_url("http://8.8.8.8:19222"));
    }

    #[test]
    fn upsert_keeps_streaming_message_identity() {
        let mut messages = Vec::new();
        upsert_message_locked(
            &mut messages,
            Message {
                id: "e1".into(),
                bot_id: "b1".into(),
                seq: 1,
                rev: None,
                kind: "agent".into(),
                text: "a".into(),
                status: "".into(),
                data: json!({"text":"a"}),
            },
        );
        upsert_message_locked(
            &mut messages,
            Message {
                id: "e1".into(),
                bot_id: "b1".into(),
                seq: 1,
                rev: None,
                kind: "agent".into(),
                text: "ab".into(),
                status: "".into(),
                data: json!({"text":"ab"}),
            },
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].text, "ab");
    }

    #[test]
    fn failed_history_request_preserves_previous_conversation_snapshot() {
        use std::io::{BufRead, BufReader, Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut content_length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some(value) = line
                    .strip_prefix("content-length:")
                    .or_else(|| line.strip_prefix("Content-Length:"))
                {
                    content_length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut request_body = vec![0; content_length];
            reader.read_exact(&mut request_body).unwrap();
            let body = r#"{"error":"offline fixture"}"#;
            write!(
                stream,
                "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let message = Message {
            id: "old-entry".into(),
            bot_id: "old-bot".into(),
            seq: 7,
            rev: None,
            kind: "user".into(),
            text: "existing conversation".into(),
            status: "complete".into(),
            data: json!({"text":"existing conversation"}),
        };
        let mut snapshot = Snapshot {
            online: true,
            selected_bot: Some("old-bot".into()),
            messages: vec![message.clone()],
            trace_messages: vec![message.clone()],
            selected_thread: Some(ThreadSelection {
                bot_id: "old-bot".into(),
                task_id: "old-task".into(),
                thread_id: "old-thread".into(),
            }),
            response_state: "streaming".into(),
            response_bot_id: Some("old-bot".into()),
            response_after_seq: 6,
            ..Snapshot::default()
        };
        snapshot.notice = "existing status".into();
        let state = Arc::new(Mutex::new(snapshot));
        let config = Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };

        select_bot_with_token(&config, &state, "new-bot".into(), "fixture-token");
        server.join().unwrap();

        let current = state.lock().unwrap();
        assert_eq!(current.messages, vec![message.clone()]);
        assert_eq!(current.trace_messages, vec![message]);
        assert_eq!(current.selected_bot.as_deref(), Some("old-bot"));
        assert_eq!(
            current.selected_thread.as_ref().unwrap().thread_id,
            "old-thread"
        );
        assert_eq!(current.response_state, "streaming");
        assert_eq!(current.response_bot_id.as_deref(), Some("old-bot"));
        assert_eq!(current.response_after_seq, 6);
        assert!(!current.online);
    }

    #[test]
    fn stale_failed_history_request_does_not_overwrite_new_bot_state() {
        use std::io::{BufRead, BufReader, Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (request_tx, request_rx) = std::sync::mpsc::channel();
        let (response_tx, response_rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut content_length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some(value) = line
                    .strip_prefix("content-length:")
                    .or_else(|| line.strip_prefix("Content-Length:"))
                {
                    content_length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut request_body = vec![0; content_length];
            reader.read_exact(&mut request_body).unwrap();
            request_tx.send(()).unwrap();
            response_rx.recv().unwrap();
            let body = r#"{"error":"stale offline fixture"}"#;
            write!(
                stream,
                "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("old-bot".into()),
            notice: "prior status".into(),
            ..Snapshot::default()
        }));
        let config = Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };
        let selection_state = state.clone();
        let selection = std::thread::spawn(move || {
            select_bot_with_token(
                &config,
                &selection_state,
                "pending-bot".into(),
                "fixture-token",
            );
        });

        request_rx.recv().unwrap();
        {
            let mut current = state.lock().unwrap();
            current.selected_bot = Some("new-bot".into());
            current.notice = "new selection status".into();
        }
        response_tx.send(()).unwrap();
        server.join().unwrap();
        selection.join().unwrap();

        let current = state.lock().unwrap();
        assert_eq!(current.selected_bot.as_deref(), Some("new-bot"));
        assert_eq!(current.notice, "new selection status");
        assert!(current.online);
    }

    #[test]
    fn stale_failed_aba_history_request_preserves_reselected_bot_state() {
        let snapshot =
            run_aba_history_race(503, json!({"error":"stale A request failed after A-B-A"}));

        assert_r2_state_preserved(&snapshot);
    }

    #[test]
    fn stale_successful_aba_history_request_does_not_merge_old_entries() {
        let snapshot = run_aba_history_race(
            200,
            json!({
                "entries": [
                    history_entry("a-stale-user", "a", 2, "user", "stale user"),
                    history_entry("a-stale-tool", "a", 3, "tool", "stale trace")
                ]
            }),
        );

        assert_r2_state_preserved(&snapshot);
    }

    #[test]
    fn stale_failed_same_bot_history_request_preserves_newer_state() {
        let (base_url, requests, server) = delayed_history_fixture(2);
        let config = Config {
            base_url,
            port: 0,
            host_bin: "fixture".into(),
            token_path: PathBuf::new(),
        };
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("a".into()),
            messages: vec![live_message("a-before", "a", 1, "user", "before")],
            selected_thread: Some(ThreadSelection {
                bot_id: "a".into(),
                task_id: "a-before-task".into(),
                thread_id: "a-before-thread".into(),
            }),
            response_state: "replied".into(),
            response_bot_id: Some("a".into()),
            response_after_seq: 1,
            ..Snapshot::default()
        }));

        let first_state = state.clone();
        let first_config = config.clone();
        let first = std::thread::spawn(move || {
            select_bot_with_token(&first_config, &first_state, "a".into(), "fixture-token");
        });
        let first_request = requests.recv().unwrap();
        assert_eq!(first_request.bot_id, "a");

        let second_state = state.clone();
        let second_config = config.clone();
        let second = std::thread::spawn(move || {
            select_bot_with_token(&second_config, &second_state, "a".into(), "fixture-token");
        });
        let second_request = requests.recv().unwrap();
        assert_eq!(second_request.bot_id, "a");
        {
            let mut current = state.lock().unwrap();
            current.selected_thread = Some(ThreadSelection {
                bot_id: "a".into(),
                task_id: "a-r2-task".into(),
                thread_id: "a-r2-thread".into(),
            });
            current.messages = vec![live_message("a-r2-live", "a", 42, "agent", "R2 live")];
            current.trace_messages = vec![live_message("a-r2-trace", "a", 41, "tool", "R2 trace")];
            current.response_state = "streaming".into();
            current.response_bot_id = Some("a".into());
            current.response_after_seq = 42;
        }
        second_request
            .respond
            .send((
                200,
                json!({"entries":[history_entry("a-r2-history", "a", 40, "user", "R2 history")]}),
            ))
            .unwrap();
        second.join().unwrap();
        let expected = state.lock().unwrap().clone();

        first_request
            .respond
            .send((503, json!({"error":"stale same-Bot request failed"})))
            .unwrap();
        first.join().unwrap();
        server.join().unwrap();

        let current = state.lock().unwrap();
        assert_eq!(current.selected_bot.as_deref(), Some("a"));
        assert_eq!(
            current.selected_thread.as_ref().unwrap().thread_id,
            "a-r2-thread"
        );
        assert_eq!(current.response_state, "streaming");
        assert_eq!(current.response_bot_id.as_deref(), Some("a"));
        assert_eq!(current.response_after_seq, 42);
        assert_eq!(*current, expected);
    }

    #[test]
    fn tracked_bot_action_preflight_receipt_is_terminal_and_kept_per_id() {
        let directory = tempfile::tempdir().unwrap();
        let config = Config {
            base_url: "http://example.invalid".into(),
            port: 0,
            host_bin: "fixture".into(),
            token_path: directory.path().join("missing-token"),
        };
        let state = Arc::new(Mutex::new(Snapshot::default()));

        api_action(
            &config,
            &state,
            "createBot".into(),
            json!({"name":"QA"}),
            "创建 Bot".into(),
            Some(41),
        );
        api_action(
            &config,
            &state,
            "updateBot".into(),
            json!({"id":"bot-2"}),
            "保存 Bot 设置".into(),
            Some(42),
        );

        let mut current = state.lock().unwrap();
        assert_eq!(current.api_action_receipts.len(), 2);
        assert_eq!(
            current.api_action_receipts[&41].outcome,
            ApiActionOutcome::NotSent
        );
        assert_eq!(current.api_action_receipts[&41].target_bot_id, None);
        assert_eq!(
            current.api_action_receipts[&42].target_bot_id.as_deref(),
            Some("bot-2")
        );
        assert!(current.api_action_receipts[&41].message.contains("未发送"));
        current.api_action_receipts.remove(&41);
        assert!(current.api_action_receipts.contains_key(&42));
    }

    #[test]
    fn permission_action_rejects_stale_unknown_removed_and_foreign_options_without_http() {
        let directory = tempfile::tempdir().unwrap();
        let config = Config {
            base_url: "http://127.0.0.1:1".into(),
            port: 1,
            host_bin: "unused".into(),
            token_path: directory.path().join("missing-token"),
        };
        for (status, entry_id, option_id, removed) in [
            ("answered", "card", "yes", false),
            ("expired", "card", "yes", false),
            ("cancelled", "card", "yes", false),
            ("pending", "unknown", "yes", false),
            ("pending", "card", "foreign-option", false),
            ("pending", "card", "yes", true),
        ] {
            let state = Arc::new(Mutex::new(Snapshot {
                selected_bot: Some("permission-bot".into()),
                ..Snapshot::default()
            }));
            let mut entry = permission_entry("card", status, Value::Null);
            entry["data"]["removed"] = json!(removed);
            apply_event(&state, &json!({"type":"entry","entry":entry}));
            apply_event(
                &state,
                &json!({"type":"entry","entry":permission_entry("other", "pending", Value::Null)}),
            );
            let before = state.lock().unwrap().messages.clone();
            for action_id in [Some(51), None] {
                api_action(
                    &config,
                    &state,
                    "respondPermission".into(),
                    json!({"entryId":entry_id,"optionId":option_id}),
                    "审批".into(),
                    action_id,
                );
                let current = state.lock().unwrap();
                assert_eq!(current.messages, before);
                assert!(current.notice.contains("未发送"));
                assert!(!current.notice.contains("成功"));
                assert_eq!(
                    current.api_action_receipts[&51].outcome,
                    ApiActionOutcome::Rejected
                );
            }
        }
    }

    #[test]
    fn tracked_thread_creation_requires_matching_host_identity() {
        for answer in [
            json!({"botId":"target"}),
            json!({"botId":"other","taskId":"task"}),
        ] {
            let (base_url, requests, server) = delayed_history_fixture(1);
            let directory = tempfile::tempdir().unwrap();
            let token_path = directory.path().join("token");
            std::fs::write(&token_path, "fixture-token").unwrap();
            let config = Config {
                base_url,
                port: 0,
                host_bin: "unused".into(),
                token_path,
            };
            let state = Arc::new(Mutex::new(Snapshot::default()));
            let action_state = state.clone();
            let action = std::thread::spawn(move || {
                api_action(
                    &config,
                    &action_state,
                    "startThread".into(),
                    json!({"botId":"target","text":"work","setup":null}),
                    "创建工作线程".into(),
                    Some(81),
                );
            });
            let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(request.bot_id, "target");
            request.respond.send((200, answer)).unwrap();
            server.join().unwrap();
            action.join().unwrap();
            let current = state.lock().unwrap();
            let receipt = &current.api_action_receipts[&81];
            assert_eq!(receipt.outcome, ApiActionOutcome::Unknown);
            assert_eq!(receipt.target_bot_id.as_deref(), Some("target"));
            assert!(current.selected_thread.is_none());
        }
    }

    #[test]
    fn tracked_thread_creation_receipt_precedes_transcript_sync() {
        let (base_url, requests, server) = delayed_history_fixture(2);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "fixture-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "unused".into(),
            token_path,
        };
        let mut snapshot = Snapshot::default();
        snapshot.bots.push(BotSummary {
            id: "target".into(),
            name: "Target".into(),
            backend: "custom".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({"work":[{"id":"task","thread":"thread-target"}]}),
        });
        let state = Arc::new(Mutex::new(snapshot));
        let action_state = state.clone();
        let action = std::thread::spawn(move || {
            api_action(
                &config,
                &action_state,
                "startThread".into(),
                json!({"botId":"target","text":"work","setup":null}),
                "创建工作线程".into(),
                Some(82),
            );
        });
        let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(request.bot_id, "target");
        request
            .respond
            .send((200, json!({"botId":"target","taskId":"task"})))
            .unwrap();
        let history = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(history.bot_id, "target");
        {
            let current = state.lock().unwrap();
            let receipt = &current.api_action_receipts[&82];
            assert_eq!(receipt.outcome, ApiActionOutcome::Succeeded);
            assert_eq!(receipt.target_bot_id.as_deref(), Some("target"));
            assert_eq!(
                current.selected_thread.as_ref().unwrap().thread_id,
                "thread-target"
            );
        }
        history
            .respond
            .send((503, json!({"error":"transcript temporarily offline"})))
            .unwrap();
        server.join().unwrap();
        action.join().unwrap();
        assert_eq!(
            state.lock().unwrap().api_action_receipts[&82].outcome,
            ApiActionOutcome::Succeeded
        );
    }

    fn permission_entry(id: &str, status: &str, selected: Value) -> Value {
        json!({"id":id,"botId":"permission-bot","seq":1,"kind":"permission","data":{
            "title":"Inert fixture","status":status,"selected":selected,
            "options":[{"optionId":"yes","kind":"allow_once"},{"optionId":"no","kind":"reject_once"}]}})
    }

    #[test]
    fn permission_action_http_success_requires_matching_sse_decision() {
        let (base_url, requests, server) = delayed_history_fixture(1);
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "fixture-token").unwrap();
        let config = Config {
            base_url,
            port: 0,
            host_bin: "unused".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("permission-bot".into()),
            ..Snapshot::default()
        }));
        apply_event(
            &state,
            &json!({"type":"entry","entry":permission_entry("card", "pending", Value::Null)}),
        );
        let action_state = state.clone();
        let action = std::thread::spawn(move || {
            api_action(
                &config,
                &action_state,
                "respondPermission".into(),
                json!({"entryId":"card","botId":"permission-bot","optionId":"no"}),
                "拒绝一次".into(),
                Some(61),
            )
        });
        let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(request.bot_id, "permission-bot");
        request.respond.send((200, json!({}))).unwrap();
        server.join().unwrap();
        assert!(!state.lock().unwrap().api_action_receipts.contains_key(&61));
        apply_event(
            &state,
            &json!({"type":"entry","entry":permission_entry("card", "answered", json!("no"))}),
        );
        action.join().unwrap();
        let current = state.lock().unwrap();
        assert_eq!(
            current.api_action_receipts[&61].outcome,
            ApiActionOutcome::Succeeded
        );
        assert_eq!(
            current.api_action_receipts[&61].target_bot_id.as_deref(),
            Some("permission-bot")
        );
    }

    #[test]
    fn permission_action_confirmation_does_not_accept_other_card_or_wrong_decision() {
        let state = Arc::new(Mutex::new(Snapshot {
            selected_bot: Some("permission-bot".into()),
            ..Snapshot::default()
        }));
        apply_event(
            &state,
            &json!({"type":"entry","entry":permission_entry("card", "pending", Value::Null)}),
        );
        apply_event(
            &state,
            &json!({"type":"entry","entry":permission_entry("other", "answered", json!("yes"))}),
        );
        assert_eq!(
            confirm_permission_action(&state, "card", Some("yes"), Duration::ZERO)
                .err()
                .unwrap()
                .outcome,
            ApiActionOutcome::Unknown
        );
        apply_event(
            &state,
            &json!({"type":"entry","entry":permission_entry("card", "answered", json!("no"))}),
        );
        assert_eq!(
            confirm_permission_action(&state, "card", Some("yes"), Duration::ZERO)
                .err()
                .unwrap()
                .outcome,
            ApiActionOutcome::Rejected
        );
        assert!(confirm_permission_action(&state, "card", Some("no"), Duration::ZERO).is_ok());
        apply_event(
            &state,
            &json!({"type":"entry","entry":permission_entry("card", "cancelled", Value::Null)}),
        );
        assert!(confirm_permission_action(&state, "card", None, Duration::ZERO).is_ok());
        assert!(
            permission_action_target(
                &state.lock().unwrap(),
                &json!({"entryId":"card","optionId":"yes"})
            )
            .is_err()
        );
    }

    #[test]
    fn abandoned_receipts_are_bounded_and_new_actions_are_rejected_without_eviction() {
        let mut snapshot = Snapshot::default();
        for id in 1..=MAX_TRACKED_API_ACTIONS as u64 {
            reserve_api_action_receipt(&mut snapshot, id).unwrap();
            insert_api_action_receipt(
                &mut snapshot,
                id,
                "QA action".into(),
                None,
                ApiActionOutcome::Rejected,
                format!("terminal outcome {id}"),
            );
        }

        assert_eq!(snapshot.api_action_receipts.len(), MAX_TRACKED_API_ACTIONS);
        assert!(snapshot.api_action_reservations.is_empty());
        assert_eq!(
            reserve_api_action_receipt(&mut snapshot, MAX_TRACKED_API_ACTIONS as u64 + 1),
            Err(ApiActionAdmissionError::CapacityReached)
        );
        assert_eq!(snapshot.api_action_receipts.len(), MAX_TRACKED_API_ACTIONS);
        for id in 1..=MAX_TRACKED_API_ACTIONS as u64 {
            assert_eq!(
                snapshot.api_action_receipts[&id].message,
                format!("terminal outcome {id}")
            );
        }
        snapshot.api_action_receipts.remove(&1);
        reserve_api_action_receipt(&mut snapshot, MAX_TRACKED_API_ACTIONS as u64 + 1).unwrap();
        assert!(
            ApiActionAdmissionError::CapacityReached
                .message()
                .contains("本次请求未发送")
        );
    }

    #[test]
    fn active_receipt_reservation_keeps_its_terminal_slot_at_capacity() {
        let mut snapshot = Snapshot::default();
        for id in 1..MAX_TRACKED_API_ACTIONS as u64 {
            insert_api_action_receipt(
                &mut snapshot,
                id,
                "abandoned action".into(),
                None,
                ApiActionOutcome::Unknown,
                "结果未知".into(),
            );
        }
        let active_id = MAX_TRACKED_API_ACTIONS as u64 + 20;
        reserve_api_action_receipt(&mut snapshot, active_id).unwrap();

        assert_eq!(
            reserve_api_action_receipt(&mut snapshot, active_id + 1),
            Err(ApiActionAdmissionError::CapacityReached)
        );
        assert!(snapshot.api_action_reservations.contains(&active_id));
        assert_eq!(
            snapshot.api_action_receipts.len(),
            MAX_TRACKED_API_ACTIONS - 1
        );

        insert_api_action_receipt(
            &mut snapshot,
            active_id,
            "active action".into(),
            Some("target-bot".into()),
            ApiActionOutcome::Succeeded,
            "terminal success".into(),
        );
        assert_eq!(snapshot.api_action_receipts.len(), MAX_TRACKED_API_ACTIONS);
        assert!(!snapshot.api_action_reservations.contains(&active_id));
        assert_eq!(
            snapshot.api_action_receipts[&active_id].outcome,
            ApiActionOutcome::Succeeded
        );
    }

    #[test]
    fn tracked_api_admission_rejects_without_queuing_and_closed_queue_retains_not_sent() {
        let mut snapshot = Snapshot::default();
        for id in 1..=MAX_TRACKED_API_ACTIONS as u64 {
            insert_api_action_receipt(
                &mut snapshot,
                id,
                "abandoned".into(),
                None,
                ApiActionOutcome::Unknown,
                "结果未知".into(),
            );
        }
        let state = Arc::new(Mutex::new(snapshot));
        let (commands, receiver) = mpsc::channel();
        let remote = RemoteRuntime::new(
            remote::host::LocalHost::new(
                "http://127.0.0.1:1",
                remote::secrets::Secret::new("fixture-token"),
            )
            .unwrap(),
            Arc::new(remote::secrets::MemorySecrets::default()),
        );
        let runtime = Runtime(Arc::new(RuntimeCore {
            shared_file_worker: shared_files::Worker::disabled(),
            state: state.clone(),
            commands,
            next_send_id: AtomicU64::new(1),
            next_api_action_id: AtomicU64::new(MAX_TRACKED_API_ACTIONS as u64 + 1),
            memory_read_permits: Arc::new(AtomicUsize::new(0)),
            routine_webhook_permits: Arc::new(AtomicUsize::new(0)),
            remote,
            host_process: Arc::new(HostProcess(Mutex::new(None))),
            shutdown: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            send_receipt_store: Arc::new(Mutex::new(
                send_receipts::Store::open(
                    env::temp_dir().join(format!("nsh-receipts-{}.json", uuid::Uuid::new_v4())),
                )
                .0,
            )),
        }));
        assert_eq!(
            runtime.try_tracked_api_action("createBot", json!({"name":"QA"}), "创建 Bot"),
            Err(ApiActionAdmissionError::CapacityReached)
        );
        assert!(matches!(
            receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        assert_eq!(
            state.lock().unwrap().api_action_receipts.len(),
            MAX_TRACKED_API_ACTIONS
        );

        state.lock().unwrap().api_action_receipts.remove(&1);
        drop(receiver);
        let id = runtime
            .try_tracked_api_action("createBot", json!({"name":"QA"}), "创建 Bot")
            .unwrap();
        {
            let current = state.lock().unwrap();
            assert_eq!(
                current.api_action_receipts[&id].outcome,
                ApiActionOutcome::NotSent
            );
            assert!(current.api_action_reservations.is_empty());
            assert_eq!(current.api_action_receipts.len(), MAX_TRACKED_API_ACTIONS);
        }
        runtime.remote().close_and_join();
    }

    #[test]
    fn tracked_create_transport_failure_is_unknown_not_silently_retryable() {
        use std::io::{BufRead, BufReader, Read};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut content_length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some(value) = line
                    .strip_prefix("content-length:")
                    .or_else(|| line.strip_prefix("Content-Length:"))
                {
                    content_length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut request_body = vec![0; content_length];
            reader.read_exact(&mut request_body).unwrap();
            drop(reader);
        });
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "isolated-test-token").unwrap();
        let config = Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "fixture".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot::default()));

        api_action(
            &config,
            &state,
            "createBot".into(),
            json!({"name":"isolated QA"}),
            "创建 Bot".into(),
            Some(51),
        );
        server.join().unwrap();

        let current = state.lock().unwrap();
        let receipt = &current.api_action_receipts[&51];
        assert_eq!(receipt.outcome, ApiActionOutcome::Unknown);
        assert!(receipt.message.contains("结果未知"));
        assert!(receipt.message.contains("核对 Bot 列表"));
        assert!(receipt.message.contains("草稿已保留"));
    }

    #[test]
    fn tracked_bot_rejection_returns_a_definite_editable_failure() {
        use std::io::{BufRead, BufReader, Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut content_length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some(value) = line
                    .strip_prefix("content-length:")
                    .or_else(|| line.strip_prefix("Content-Length:"))
                {
                    content_length = value.trim().parse::<usize>().unwrap();
                }
            }
            let mut request_body = vec![0; content_length];
            reader.read_exact(&mut request_body).unwrap();
            let body = r#"{"error":"invalid Bot configuration"}"#;
            write!(
                stream,
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "isolated-test-token").unwrap();
        let config = Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "fixture".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot::default()));

        api_action(
            &config,
            &state,
            "updateBot".into(),
            json!({"id":"bot-edit"}),
            "保存 Bot 设置".into(),
            Some(61),
        );
        server.join().unwrap();

        let current = state.lock().unwrap();
        let receipt = &current.api_action_receipts[&61];
        assert_eq!(receipt.outcome, ApiActionOutcome::Rejected);
        assert_eq!(receipt.target_bot_id.as_deref(), Some("bot-edit"));
        assert!(receipt.message.contains("invalid Bot configuration"));
        assert!(receipt.message.contains("草稿已保留"));
    }
}
