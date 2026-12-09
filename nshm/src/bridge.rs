use crate::{Config, Runtime, Snapshot, json, reaction_actions, send_receipts, thread_actions};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

mod chat;
#[cfg(test)]
mod chat_tests;
mod features;
mod library;
mod memory;
mod projection;
mod reads;
#[cfg(test)]
mod tests;
mod thread_model;
mod uploads;

#[cfg(test)]
mod pending_read_cancellation_tests {
    use super::*;

    #[test]
    fn cancellable_wait_releases_an_unanswered_read_permit() {
        let shared = Arc::new(Shared {
            id: "session".into(),
            closed: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            next_id: AtomicU64::new(1),
            read_count: AtomicUsize::new(1),
            runtime: Mutex::new(None),
            cache: Mutex::new(Value::Null),
            results: Mutex::new(BTreeMap::new()),
            admission: Mutex::new(()),
            selecting: AtomicBool::new(false),
            uploads: Mutex::new(BTreeMap::new()),
        });
        let permit = Arc::new(ReadPermit {
            shared: shared.clone(),
            cancelled: AtomicBool::new(false),
        });
        let (_reply, receiver) = mpsc::sync_channel(1);
        let pending = PendingRead {
            receiver,
            _permit: permit.clone(),
            generation: 0,
            context: Value::Null,
            scoped: false,
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        let notifier = thread::spawn(move || {
            thread::sleep(Duration::from_millis(10));
            signal.store(true, Ordering::Release);
        });

        let result = pending.wait_cancellable(|| cancelled.load(Ordering::Acquire));
        notifier.join().unwrap();
        assert!(result.unwrap_err().contains("consumer cancelled"));
        drop(permit);
        assert_eq!(shared.read_count.load(Ordering::Acquire), 0);
    }
}

const COMMAND_CAPACITY: usize = 64;
const READ_CAPACITY: usize = 8;
const INPUT_LIMIT: usize = 64 * 1024;
const POLL_LIMIT: usize = 2 * 1024 * 1024;

struct Shared {
    id: String,
    closed: AtomicBool,
    generation: AtomicU64,
    next_id: AtomicU64,
    read_count: AtomicUsize,
    runtime: Mutex<Option<(Runtime, Config)>>,
    cache: Mutex<Value>,
    results: Mutex<BTreeMap<u64, Value>>,
    admission: Mutex<()>,
    selecting: AtomicBool,
    uploads: Mutex<BTreeMap<String, uploads::Stage>>,
}

struct Core {
    shared: Arc<Shared>,
    commands: mpsc::SyncSender<Job>,
    actions: mpsc::SyncSender<Job>,
    reads: mpsc::SyncSender<reads::Job>,
    uploads: mpsc::SyncSender<uploads::Job>,
}

#[derive(Clone)]
pub struct Session(Arc<Core>);

struct Job {
    id: u64,
    name: String,
    payload: Value,
    generation: u64,
    context: Option<Value>,
    deadline: Instant,
    one_shot_reply: Option<mpsc::SyncSender<Value>>,
}

pub struct PendingOneShot {
    receiver: mpsc::Receiver<Value>,
    shared: Arc<Shared>,
    id: u64,
    generation: u64,
    context: Value,
}

type PendingSelection = Option<Selection>;

struct Selection {
    generation: u64,
    bot: String,
    history_before: u64,
    thread: Option<crate::ThreadSelection>,
    creation: Option<(u64, Option<crate::ThreadSelection>)>,
    deadline: Instant,
}

pub struct PendingRead {
    receiver: mpsc::Receiver<Value>,
    _permit: Arc<ReadPermit>,
    generation: u64,
    context: Value,
    scoped: bool,
}

struct ReadPermit {
    shared: Arc<Shared>,
    cancelled: AtomicBool,
}

impl Drop for ReadPermit {
    fn drop(&mut self) {
        self.shared.read_count.fetch_sub(1, Ordering::AcqRel);
    }
}

impl PendingRead {
    pub fn wait(self) -> Result<Value, String> {
        self.wait_inner(None)
    }

    pub fn wait_cancellable(self, cancelled: impl Fn() -> bool) -> Result<Value, String> {
        self.wait_inner(Some(&cancelled))
    }

    fn wait_inner(self, cancelled: Option<&dyn Fn() -> bool>) -> Result<Value, String> {
        let deadline = Instant::now() + Duration::from_secs(25);
        let value = loop {
            if cancelled.is_some_and(|cancelled| cancelled()) {
                return Err("native read consumer cancelled; no retry".into());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("native read ended or timed out; no retry".into());
            }
            match self
                .receiver
                .recv_timeout(remaining.min(Duration::from_millis(25)))
            {
                Ok(value) => break value,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("native read ended or timed out; no retry".into());
                }
            }
        };
        if self._permit.shared.closed.load(Ordering::Acquire)
            || self._permit.shared.generation.load(Ordering::Acquire) != self.generation
        {
            return Err("Session closed or selection changed before consuming read".into());
        }
        let context = self
            ._permit
            .shared
            .runtime
            .lock()
            .expect("bridge runtime")
            .as_ref()
            .map(|(runtime, _)| features::current_context(&runtime.snapshot(), self.scoped));
        if context.as_ref() != Some(&self.context) {
            return Err("Runtime selection changed before consuming read".into());
        }
        Ok(value)
    }
}

impl Drop for PendingRead {
    fn drop(&mut self) {
        self._permit.cancelled.store(true, Ordering::Release);
    }
}

impl PendingOneShot {
    pub fn wait(self) -> Result<Value, String> {
        let mut value = self.receiver
            .recv_timeout(Duration::from_secs(100))
            .map_err(|_| "one-shot Connector action ended or timed out; no retry".to_owned())?;
        let _admission = self.shared.admission.lock().expect("bridge admission");
        let current = self.shared
            .runtime
            .lock()
            .expect("bridge runtime")
            .as_ref()
            .map(|(runtime, _)| features::current_context(&runtime.snapshot(), false));
        if self.shared.closed.load(Ordering::Acquire)
            || self.shared.generation.load(Ordering::Acquire) != self.generation
            || current.as_ref() != Some(&self.context)
        {
            value = features::retained_one_shot_result(&value, false);
            value["error"] = json!({"code":"stale_scope","message":"The one-shot response was discarded after the Session or selection changed"});
        }
        self.shared.results.lock().expect("bridge commands")
            .insert(self.id, features::retained_one_shot_result(&value, true));
        Ok(value)
    }
}

impl Drop for PendingOneShot {
    fn drop(&mut self) {
        if let Ok(mut results) = self.shared.results.lock()
            && let Some(receipt) = results.get_mut(&self.id)
            && receipt["awaitingConsumer"] == true
        {
            *receipt = features::retained_one_shot_result(receipt, false);
        }
    }
}

pub struct PendingRoutineWebhook {
    pending: crate::routine_webhooks::Pending,
    shared: Arc<Shared>,
    generation: u64,
    context: Value,
}

impl PendingRoutineWebhook {
    pub fn wait(self) -> Result<Value, String> {
        let reply = self.pending.wait();
        let current = self
            .shared
            .runtime
            .lock()
            .expect("bridge runtime")
            .as_ref()
            .map(|(runtime, _)| features::current_context(&runtime.snapshot(), true));
        let stale = self.shared.closed.load(Ordering::Acquire)
            || self.shared.generation.load(Ordering::Acquire) != self.generation
            || current.as_ref() != Some(&self.context);
        let mut value = json!({
            "sessionId": self.shared.id,
            "requestId": reply.request.request_id.to_string(),
            "generation": self.generation.to_string(),
            "selectionGeneration": reply.request.selection_generation.to_string(),
            "botId": reply.request.bot_id,
            "routineId": reply.request.routine_id,
            "rotate": reply.request.rotate,
            "outcome": match reply.outcome {
                crate::ApiActionOutcome::Succeeded => "succeeded",
                crate::ApiActionOutcome::Rejected => "failed",
                crate::ApiActionOutcome::NotSent => "notSent",
                crate::ApiActionOutcome::Unknown => "unknown",
            },
        });
        if stale {
            if matches!(reply.outcome, crate::ApiActionOutcome::Succeeded | crate::ApiActionOutcome::Unknown) {
                value["outcome"] = "unknown".into();
            }
            value["error"] = "Routine changed or Session closed before the one-shot credential was consumed".into();
        } else {
            match reply.answer {
                Ok(answer) if reply.outcome == crate::ApiActionOutcome::Succeeded => {
                    value["value"] = answer;
                }
                Ok(_) => {
                    value["outcome"] = "unknown".into();
                    value["error"] = "Host credential response was incomplete".into();
                }
                Err(message) => {
                    value["error"] = message.into();
                }
            }
        }
        Ok(value)
    }
}

impl Session {
    pub fn new() -> Result<Self, String> {
        let shared = Arc::new(Shared {
            id: uuid::Uuid::new_v4().to_string(),
            closed: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            next_id: AtomicU64::new(1),
            read_count: AtomicUsize::new(0),
            runtime: Mutex::new(None),
            cache: Mutex::new(Value::Null),
            results: Mutex::new(BTreeMap::new()),
            admission: Mutex::new(()),
            selecting: AtomicBool::new(false),
            uploads: Mutex::new(BTreeMap::new()),
        });
        *shared.cache.lock().expect("bridge cache") = projection::project(&shared, None);
        let (commands, receiver) = mpsc::sync_channel(COMMAND_CAPACITY);
        let (reads, read_receiver) = mpsc::sync_channel(READ_CAPACITY);
        let (actions, action_receiver) = mpsc::sync_channel(COMMAND_CAPACITY);
        let (uploads, upload_receiver) = mpsc::sync_channel(4);
        let uploading = shared.clone();
        thread::Builder::new()
            .name("codync-tsx-uploads".into())
            .spawn(move || uploads::run(uploading, upload_receiver))
            .map_err(|_| "cannot start upload worker")?;
        let reading = shared.clone();
        thread::Builder::new()
            .name("codync-tsx-reads".into())
            .spawn(move || reads::run(reading, read_receiver))
            .map_err(|_| {
                shared.closed.store(true, Ordering::Release);
                "cannot start native read worker"
            })?;
        let acting = shared.clone();
        if thread::Builder::new()
            .name("codync-tsx-actions".into())
            .spawn(move || features::run(acting, action_receiver))
            .is_err()
        {
            shared.closed.store(true, Ordering::Release);
            return Err("cannot start native action worker".into());
        }
        let processing = shared.clone();
        if thread::Builder::new()
            .name("codync-tsx-session".into())
            .spawn(move || run(processing, receiver))
            .is_err()
        {
            shared.closed.store(true, Ordering::Release);
            return Err("cannot start native session worker".into());
        }
        Ok(Self(Arc::new(Core {
            shared,
            commands,
            actions,
            reads,
            uploads,
        })))
    }

    pub fn poll(&self) -> Value {
        let shared = &self.0.shared;
        let mut value = match shared.cache.try_lock() {
            Ok(cache) => cache.clone(),
            Err(_) => {
                return json!({"contract":1,"sessionId":shared.id,"busy":true,"closed":shared.closed.load(Ordering::Acquire),"generation":shared.generation.load(Ordering::Acquire).to_string()});
            }
        };
        value["closed"] = shared.closed.load(Ordering::Acquire).into();
        value["generation"] = shared.generation.load(Ordering::Acquire).to_string().into();
        value["selecting"] = shared.selecting.load(Ordering::Acquire).into();
        if let Ok(results) = shared.results.try_lock() {
            value["commands"] = Value::Object(
                results
                    .iter()
                    .map(|(id, result)| (id.to_string(), result.clone()))
                    .collect(),
            );
        }
        if serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() > POLL_LIMIT) {
            return json!({"contract":1,"sessionId":shared.id,"closed":shared.closed.load(Ordering::Acquire),
                "generation":shared.generation.load(Ordering::Acquire).to_string(),"error":{"code":"projection_budget","message":"Retained results exceed poll budget; no Unknown receipt was evicted"}});
        }
        value
    }

    pub fn command(&self, name: String, payload: Value) -> Value {
        match self.submit(name, payload) {
            Ok(id) => json!({"ok":true,"requestId":id.to_string()}),
            Err(message) => failure("admission", &message),
        }
    }

    pub fn connector_oauth(&self, method: String, input: Value) -> Result<PendingOneShot, String> {
        if method != "connectorSignIn" {
            return Err("unsupported one-shot Connector action".into());
        }
        let mut body = input;
        let generation = numeric(&body, "generation")?;
        body.as_object_mut()
            .ok_or("payload must be an object")?
            .remove("generation");
        features::validate_ephemeral_action(&method, &body)?;
        let shared = &self.0.shared;
        let _admission = shared.admission.lock().expect("bridge admission");
        if shared.closed.load(Ordering::Acquire)
            || generation != shared.generation.load(Ordering::Acquire)
            || shared.selecting.load(Ordering::Acquire)
        {
            return Err("Session or selection changed before Connector sign-in".into());
        }
        let context = {
            let cache = shared.cache.lock().expect("bridge cache");
            features::context(&cache["snapshot"], false)
        };
        if context["online"] != true {
            return Err("Connect to the local Host before Connector sign-in".into());
        }
        let mut results = shared.results.lock().expect("bridge commands");
        if results.len() >= COMMAND_CAPACITY {
            return Err("command capacity reached; acknowledge completed results".into());
        }
        let scope = features::scope(&method, &body);
        if results.values().any(|value| {
            value["scope"] == scope
                && (value["pending"] == true || value["outcome"] == "unknown")
        }) {
            return Err("Connector OAuth scope has a pending or Unknown action; no retry".into());
        }
        let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply, receiver) = mpsc::sync_channel(1);
        let job = Job {
            id,
            name: "api".into(),
            payload: json!({"method":method,"body":body,"label":"Connector sign-in"}),
            generation,
            context: Some(context.clone()),
            deadline: Instant::now() + Duration::from_secs(30),
            one_shot_reply: Some(reply),
        };
        let mut pending = command_identity(&job);
        pending["sessionId"] = shared.id.clone().into();
        pending["requestId"] = id.to_string().into();
        results.insert(id, pending);
        if self.0.actions.try_send(job).is_err() {
            results.remove(&id);
            return Err("native action queue full or closed".into());
        }
        Ok(PendingOneShot {
            receiver,
            shared: shared.clone(),
            id,
            generation,
            context,
        })
    }

    pub fn routine_webhook(&self, body: Value) -> Result<PendingRoutineWebhook, String> {
        exact(&body, &["generation", "botId", "id", "rotate"])?;
        let generation = numeric(&body, "generation")?;
        let bot_id = string(&body, "botId")?;
        let routine_id = string(&body, "id")?;
        let rotate = body["rotate"].as_bool().ok_or("rotate must be boolean")?;
        let shared = &self.0.shared;
        let _admission = shared.admission.lock().expect("bridge admission");
        if shared.closed.load(Ordering::Acquire)
            || generation != shared.generation.load(Ordering::Acquire)
            || shared.selecting.load(Ordering::Acquire)
        {
            return Err("Session or selection changed before Webhook access".into());
        }
        let (runtime, _) = shared
            .runtime
            .lock()
            .expect("bridge runtime")
            .as_ref()
            .cloned()
            .ok_or("Connect to the local Host before Webhook access")?;
        let snapshot = runtime.snapshot();
        let context = features::current_context(&snapshot, true);
        if context["online"] != true
            || context["selectedBot"] != bot_id
            || snapshot.selected_thread.is_some()
        {
            return Err("Webhook access requires the online main chat for its selected Bot".into());
        }
        let request_id = shared.next_id.fetch_add(1, Ordering::Relaxed);
        let selection_generation = snapshot.history_request_generation;
        let pending = runtime.request_routine_webhook(crate::routine_webhooks::Request {
            request_id,
            selection_generation,
            bot_id,
            routine_id,
            rotate,
        })?;
        Ok(PendingRoutineWebhook {
            pending,
            shared: shared.clone(),
            generation,
            context,
        })
    }

    fn submit(&self, name: String, payload: Value) -> Result<u64, String> {
        validate_command(&name, &payload)?;
        let shared = &self.0.shared;
        let _admission = shared.admission.lock().expect("bridge admission");
        if shared.closed.load(Ordering::Acquire) {
            return Err("Session closed".into());
        }
        if name == "ackCommand" {
            let id = numeric(&payload, "id")?;
            let mut results = shared.results.lock().expect("bridge commands");
            if results
                .get(&id)
                .is_none_or(|value| value["pending"] == true || value["outcome"] == "unknown")
            {
                return Err("command is pending or absent".into());
            }
            results.remove(&id);
            return Ok(id);
        }
        let scoped = name != "api"
            || features::bot_scoped(
                payload["method"].as_str().unwrap_or_default(),
                &payload["body"],
            );
        if payload.get("generation").is_some()
            && (numeric(&payload, "generation")? != shared.generation.load(Ordering::Acquire)
                || scoped && shared.selecting.load(Ordering::Acquire))
        {
            return Err("selection changed or still loading; command not admitted".into());
        }
        let mut results = shared.results.lock().expect("bridge commands");
        if results.len() >= COMMAND_CAPACITY {
            return Err("command capacity reached; acknowledge completed results".into());
        }
        if name == "api" {
            let identity = features::scope(
                payload["method"].as_str().expect("validated method"),
                &payload["body"],
            );
            if results.values().any(|value| {
                value["scope"] == identity
                    && (value["pending"] == true || value["outcome"] == "unknown")
            }) {
                return Err(
                    "this scope has a pending or Unknown action; no automatic retry".into(),
                );
            }
        }
        let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
        let changes_selection = matches!(name.as_str(), "select" | "loadThread" | "startThread");
        let generation = shared
            .generation
            .load(Ordering::Acquire)
            .checked_add(u64::from(changes_selection))
            .ok_or("selection generation exhausted")?;
        let context = payload.get("generation").map(|_| {
            features::context(
                &shared.cache.lock().expect("bridge cache")["snapshot"],
                scoped,
            )
        });
        let timeout = if name == "api" && payload["method"] == "updateConnector" {
            Duration::from_secs(100)
        } else {
            Duration::from_secs(20)
        };
        let job = Job {
            id,
            name,
            payload,
            generation,
            context,
            deadline: Instant::now() + timeout,
            one_shot_reply: None,
        };
        let mut pending = command_identity(&job);
        pending["sessionId"] = shared.id.clone().into();
        pending["requestId"] = id.to_string().into();
        let sender = if job.name == "api" {
            &self.0.actions
        } else {
            &self.0.commands
        };
        sender
            .try_send(job)
            .map_err(|_| "native command queue full or closed")?;
        if changes_selection {
            shared.generation.store(generation, Ordering::Release);
            shared.selecting.store(true, Ordering::Release);
        }
        results.insert(id, pending);
        Ok(id)
    }

    pub fn read(&self, method: String, body: Value) -> Result<PendingRead, String> {
        reads::validate(&method, &body)?;
        let shared = &self.0.shared;
        let _admission = shared.admission.lock().expect("bridge admission");
        if shared.closed.load(Ordering::Acquire) {
            return Err("Session closed".into());
        }
        let scoped = features::bot_scoped(&method, &body);
        if numeric(&body, "generation")? != shared.generation.load(Ordering::Acquire)
            || scoped && shared.selecting.load(Ordering::Acquire)
        {
            return Err("selection changed or still loading".into());
        }
        shared
            .read_count
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < READ_CAPACITY).then_some(count + 1)
            })
            .map_err(|_| "native read capacity reached")?;
        let context = {
            let cache = shared.cache.lock().expect("bridge cache");
            features::context(&cache["snapshot"], scoped)
        };
        if context["online"] != true || scoped && context["selectedBot"] != body["botId"] {
            shared.read_count.fetch_sub(1, Ordering::AcqRel);
            return Err("cached selection unavailable or offline; no read admitted".into());
        }
        let permit = Arc::new(ReadPermit {
            shared: shared.clone(),
            cancelled: AtomicBool::new(false),
        });
        let (reply, receiver) = mpsc::sync_channel(1);
        let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
        self.0
            .reads
            .try_send(reads::Job {
                id,
                method,
                body,
                reply,
                _permit: permit.clone(),
                deadline: Instant::now() + Duration::from_secs(20),
                context: context.clone(),
            })
            .map_err(|_| "native read queue full or closed")?;
        Ok(PendingRead {
            receiver,
            _permit: permit,
            generation: shared.generation.load(Ordering::Acquire),
            context,
            scoped,
        })
    }

    pub fn check_main_context(
        &self,
        session_id: &str,
        generation: &str,
        bot_id: &str,
        expected: &Value,
    ) -> Result<(), String> {
        let shared = &self.0.shared;
        validate_main_context(shared, session_id, generation, bot_id, expected)
    }

    pub fn with_main_context<T>(
        &self,
        session_id: &str,
        generation: &str,
        bot_id: &str,
        expected: &Value,
        action: impl FnOnce() -> T,
    ) -> Result<T, String> {
        let shared = &self.0.shared;
        let _admission = shared
            .admission
            .lock()
            .map_err(|_| "bridge admission unavailable")?;
        validate_main_context(shared, session_id, generation, bot_id, expected)?;
        Ok(action())
    }

    pub fn close(&self) {
        let _admission = self.0.shared.admission.lock().expect("bridge admission");
        self.0.shared.closed.store(true, Ordering::Release);
    }

    pub fn upload_chunk(&self, body: Value, bytes: Vec<u8>) -> Result<PendingRead, String> {
        uploads::submit(self, body, bytes)
    }
}

fn validate_main_context(
    shared: &Shared,
    session_id: &str,
    generation: &str,
    bot_id: &str,
    expected: &Value,
) -> Result<(), String> {
    if shared.closed.load(Ordering::Acquire)
        || session_id != shared.id
        || shared.generation.load(Ordering::Acquire)
            != generation
                .parse::<u64>()
                .map_err(|_| "invalid Session generation")?
        || shared.selecting.load(Ordering::Acquire)
    {
        return Err("Session closed or selection changed".into());
    }
    let current = shared
        .runtime
        .lock()
        .expect("bridge runtime")
        .as_ref()
        .map(|(runtime, _)| features::current_context(&runtime.snapshot(), true))
        .ok_or("Runtime unavailable")?;
    if &current != expected
        || current["online"] != true
        || current["selectedBot"] != bot_id
        || !current["selectedThread"].is_null()
    {
        return Err("main-chat Session context changed".into());
    }
    Ok(())
}

impl Drop for Core {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
    }
}

fn failure(code: &str, message: &str) -> Value {
    json!({"ok":false,"error":{"code":code,"message":message}})
}

fn command_identity(job: &Job) -> Value {
    let mut identity = json!({"pending":true,"command":job.name,"generation":job.generation.to_string(),
        "botId":job.payload["botId"],"context":job.context});
    if job.name == "api" {
        let action = features::action_identity(job);
        identity["method"] = action["method"].clone();
        identity["scope"] = action["scope"].clone();
        identity["target"] = action["target"].clone();
        identity["botId"] = job.payload["body"]
            .get("botId")
            .or_else(|| (job.payload["method"] == "updateBot").then(|| &job.payload["body"]["id"]))
            .cloned()
            .unwrap_or(Value::Null);
    }
    identity
}

pub(super) fn cancel_queued(
    command: crate::Command,
    state: &Arc<Mutex<Snapshot>>,
    store: &Arc<Mutex<send_receipts::Store>>,
) {
    let mut current = state.lock().expect("bridge shutdown state");
    match command {
        crate::Command::Send { id, options, .. } => cancel_send(
            &mut current,
            store,
            id,
            options["botId"].as_str().unwrap_or_default().to_owned(),
        ),
        crate::Command::SendThread { id, thread, .. } => {
            cancel_send(&mut current, store, id, thread.thread_id)
        }
        crate::Command::SendPrepared {
            id,
            options,
            thread,
            ..
        } => cancel_send(
            &mut current,
            store,
            id,
            thread
                .map(|thread| thread.thread_id)
                .unwrap_or_else(|| options["botId"].as_str().unwrap_or_default().into()),
        ),
        crate::Command::TrackedApi {
            id, body, label, ..
        } => {
            if !current.api_action_receipts.contains_key(&id) {
                crate::insert_api_action_receipt(
                    &mut current,
                    id,
                    label,
                    body["botId"].as_str().map(str::to_owned),
                    crate::ApiActionOutcome::NotSent,
                    "Session closed before Host dispatch".into(),
                );
            }
        }
        crate::Command::Reaction(request) => {
            if let Some(slot) = current.reaction_actions.results.get_mut(&request.id)
                && slot.completion.is_none()
            {
                slot.completion = Some(reaction_actions::Completion {
                    outcome: crate::ApiActionOutcome::NotSent,
                    observation: None,
                    detail: "Session closed before Host dispatch".into(),
                });
            }
        }
        _ => {}
    }
}

fn cancel_send(
    current: &mut Snapshot,
    store: &Arc<Mutex<send_receipts::Store>>,
    id: u64,
    bot_id: String,
) {
    if current.send_receipts.contains_key(&id) {
        return;
    }
    current.send_receipts.insert(
        id,
        crate::SendReceipt {
            id,
            bot_id,
            nonce: format!("nsh-{}", uuid::Uuid::new_v4()),
            entry_id: None,
            outcome: crate::SendOutcome::NotSent,
        },
    );
    current.send_results.insert(id, false);
    if let Err(error) = store
        .lock()
        .expect("bridge shutdown receipts")
        .persist(&current.send_receipts)
    {
        current.notice =
            format!("Session closed; cancelled send receipt could not be persisted: {error}");
    }
}

fn exact(body: &Value, allowed: &[&str]) -> Result<(), String> {
    let object = body.as_object().ok_or("payload must be an object")?;
    if serde_json::to_vec(body).map_err(|_| "invalid JSON")?.len() > INPUT_LIMIT
        || object.keys().any(|key| !allowed.contains(&key.as_str()))
    {
        return Err("unexpected payload keys or input budget exceeded".into());
    }
    Ok(())
}

fn string(body: &Value, key: &str) -> Result<String, String> {
    body[key]
        .as_str()
        .filter(|text| !text.is_empty() && text.len() <= 512 && !text.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| format!("invalid {key}"))
}

fn numeric(body: &Value, key: &str) -> Result<u64, String> {
    body[key]
        .as_str()
        .filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| format!("{key} must be a decimal string"))
}

fn selection_context(snapshot: &Value) -> Value {
    json!({"online":snapshot["online"],"historyGeneration":snapshot["historyGeneration"],
        "selectedBot":snapshot["selectedBot"],"selectedThread":snapshot["selectedThread"]})
}

fn runtime_context(snapshot: &Snapshot) -> Value {
    json!({"online":snapshot.online,"historyGeneration":snapshot.history_request_generation.to_string(),
        "selectedBot":snapshot.selected_bot,"selectedThread":snapshot.selected_thread.as_ref().map(|thread|
            json!({"botId":thread.bot_id,"taskId":thread.task_id,"threadId":thread.thread_id}))})
}

fn validate_command(name: &str, body: &Value) -> Result<(), String> {
    if name == "api" {
        exact(body, &["generation", "method", "body", "label"])?;
        numeric(body, "generation")?;
        string(body, "label")?;
        return features::validate_action(&string(body, "method")?, &body["body"]);
    }
    let allowed: &[&str] = match name {
        "connect" | "refresh" => &[],
        "select" => &["botId"],
        "loadThread" => &["botId", "taskId", "threadId"],
        "loadOlder" | "stop" => &["botId", "generation"],
        "send" => {
            exact(body, &["botId", "generation", "text", "files", "reply"])?;
            string(body, "botId")?;
            numeric(body, "generation")?;
            if body["text"]
                .as_str()
                .is_none_or(|text| text.len() > 32 * 1024)
            {
                return Err("invalid message text".into());
            }
            if let Some(files) = body.get("files") {
                let files = files
                    .as_array()
                    .filter(|files| files.len() <= 8)
                    .ok_or("invalid attachment list")?;
                for id in files {
                    uuid::Uuid::parse_str(id.as_str().ok_or("invalid upload ID")?)
                        .map_err(|_| "invalid upload ID")?;
                }
            }
            if body["text"].as_str().unwrap_or_default().trim().is_empty()
                && body["files"].as_array().is_none_or(Vec::is_empty)
            {
                return Err("empty message".into());
            }
            return Ok(());
        }
        "beginUpload" => return uploads::validate_begin(body),
        "dropUpload" => &["botId", "generation", "uploadId"],
        "startThread" => &["botId", "generation", "text"],
        "reaction" => &["botId", "generation", "entryId", "seq", "emoji"],
        "readReaction" => &["botId", "generation", "entryId", "seq"],
        "confirmUnknownSend" => &["botId", "generation", "entryId", "id"],
        "ackSend" | "ackApi" | "ackReaction" | "ackCommand" => &["id"],
        _ => return Err("unsupported command".into()),
    };
    exact(body, allowed)?;
    for key in allowed {
        match *key {
            "generation" | "id" => {
                numeric(body, key)?;
            }
            "seq" => {
                body[key].as_i64().ok_or("seq must be an integer")?;
            }
            "text" => {
                if body[key]
                    .as_str()
                    .is_none_or(|text| text.trim().is_empty() || text.len() > 32 * 1024)
                {
                    return Err("invalid message text".into());
                }
            }
            _ => {
                string(body, key)?;
            }
        }
    }
    Ok(())
}

fn run(shared: Arc<Shared>, receiver: mpsc::Receiver<Job>) {
    let mut pending_selection: PendingSelection = None;
    while !shared.closed.load(Ordering::Acquire) {
        match receiver.recv_timeout(Duration::from_millis(25)) {
            Ok(job) => {
                drop(shared.admission.lock().expect("bridge admission"));
                let mut result = execute(&shared, &job, &mut pending_selection)
                    .unwrap_or_else(|message| failure("command", &message));
                let identity = command_identity(&job);
                for key in ["command", "generation", "botId", "context"] {
                    result[key] = identity[key].clone();
                }
                result["pending"] = false.into();
                if result["ok"] == false
                    && job.generation == shared.generation.load(Ordering::Acquire)
                    && matches!(job.name.as_str(), "select" | "loadThread" | "startThread")
                {
                    shared.selecting.store(false, Ordering::Release);
                }
                shared
                    .results
                    .lock()
                    .expect("bridge commands")
                    .insert(job.id, result);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let snapshot = shared
            .runtime
            .lock()
            .expect("bridge runtime")
            .as_ref()
            .map(|(runtime, _)| runtime.snapshot());
        if let (Some(selection), Some(snapshot)) = (&pending_selection, &snapshot) {
            let ready = if let Some((id, previous)) = &selection.creation {
                snapshot.api_action_receipts.get(id).is_some_and(|receipt| {
                    receipt.outcome != crate::ApiActionOutcome::Succeeded
                        || (snapshot.selected_thread.as_ref().is_some_and(|thread| {
                            thread.bot_id == selection.bot && Some(thread) != previous.as_ref()
                        }) && snapshot.thread_history_removed.is_none())
                })
            } else {
                match &selection.thread {
                    Some(target) => {
                        snapshot.selected_thread.as_ref() == Some(target)
                            && snapshot.thread_history_removed.is_none()
                    }
                    None => {
                        snapshot.selected_bot.as_deref() == Some(selection.bot.as_str())
                            && snapshot.history_request_generation != selection.history_before
                            && !snapshot.main_history.initial_loading
                    }
                }
            };
            if ready
                || Instant::now() >= selection.deadline
                || !snapshot.online
                || !snapshot.bots.iter().any(|row| row.id == selection.bot)
            {
                if ready && selection.generation == shared.generation.load(Ordering::Acquire) {
                    shared.selecting.store(false, Ordering::Release);
                }
                pending_selection = None;
            }
        }
        let projection = projection::project(&shared, snapshot.as_ref());
        *shared.cache.lock().expect("bridge cache") = projection;
    }
    shared.closed.store(true, Ordering::Release);
    for value in shared.results.lock().expect("bridge commands").values_mut() {
        if value["pending"] == true && value["command"] != "api" {
            value["pending"] = false.into();
            value["ok"] = false.into();
            value["error"] = json!({"code":"closed","message":"Session closed before dispatch"});
        }
    }
    let runtime = shared.runtime.lock().expect("bridge runtime").take();
    if let Some((runtime, _)) = &runtime {
        runtime.0.shutdown.store(true, Ordering::Release);
    }
    let snapshot = runtime.as_ref().map(|(runtime, _)| runtime.snapshot());
    let mut projection = projection::project(&shared, snapshot.as_ref());
    projection["connected"] = false.into();
    *shared.cache.lock().expect("bridge cache") = projection;
    drop(runtime);
}

fn execute(shared: &Shared, job: &Job, pending: &mut PendingSelection) -> Result<Value, String> {
    if shared.closed.load(Ordering::Acquire) {
        return Err("Session closed".into());
    }
    if job.name == "connect" {
        let mut runtime = shared.runtime.lock().expect("bridge runtime");
        if runtime.is_some() {
            return Err("Session already connected; use refresh".into());
        }
        let config = Config::from_env();
        if !crate::is_loopback_url(&config.base_url) {
            return Err("local Runtime requires loopback".into());
        }
        *runtime = Some((
            Runtime::start_with_config(config.clone(), send_receipts::storage_path()),
            config,
        ));
        return Ok(json!({"ok":true,"kind":"runtimeCreated"}));
    }
    let runtime = shared
        .runtime
        .lock()
        .expect("bridge runtime")
        .as_ref()
        .map(|(runtime, _)| runtime.clone())
        .ok_or("connect explicitly first")?;
    let snapshot = runtime.snapshot();
    let body = &job.payload;
    if matches!(job.name.as_str(), "select" | "loadThread" | "startThread")
        && job.generation != shared.generation.load(Ordering::Acquire)
    {
        return Err("superseded selection; not dispatched".into());
    }
    if body.get("generation").is_some() {
        let expected = numeric(body, "generation")?;
        let epoch = if job.name == "startThread" {
            job.generation.saturating_sub(1)
        } else {
            job.generation
        };
        if expected != epoch || job.generation != shared.generation.load(Ordering::Acquire) {
            return Err("selection generation changed; command not sent".into());
        }
        if !snapshot.online || snapshot.selected_bot.as_deref() != body["botId"].as_str() {
            return Err("offline or selected owner changed; command not sent".into());
        }
        if job.context.as_ref() != Some(&runtime_context(&snapshot)) {
            return Err("captured Runtime selection changed; command not sent".into());
        }
        if shared.selecting.load(Ordering::Acquire) && job.name != "startThread" {
            return Err("selection still loading; command not sent".into());
        }
    }
    let accepted = match job.name.as_str() {
        "refresh" => {
            runtime.refresh();
            None
        }
        "select" => {
            let bot = string(body, "botId")?;
            if !snapshot.bots.iter().any(|row| row.id == bot) {
                shared.selecting.store(false, Ordering::Release);
                return Err("unknown roster Bot".into());
            }
            *pending = Some(Selection {
                generation: job.generation,
                bot: bot.clone(),
                history_before: snapshot.history_request_generation,
                thread: None,
                creation: None,
                deadline: Instant::now() + Duration::from_secs(25),
            });
            runtime.select(bot);
            None
        }
        "loadThread" => {
            let target = crate::ThreadSelection {
                bot_id: string(body, "botId")?,
                task_id: string(body, "taskId")?,
                thread_id: string(body, "threadId")?,
            };
            if thread_actions::task(&snapshot, &target).is_none() {
                shared.selecting.store(false, Ordering::Release);
                return Err("task/thread association changed".into());
            }
            if snapshot.selected_thread.as_ref() == Some(&target)
                && snapshot.thread_history_removed.is_none()
            {
                shared.selecting.store(false, Ordering::Release);
                return Ok(json!({"ok":true,"kind":"alreadySelected"}));
            }
            *pending = Some(Selection {
                generation: job.generation,
                bot: target.bot_id.clone(),
                history_before: snapshot.history_request_generation,
                thread: Some(target.clone()),
                creation: None,
                deadline: Instant::now() + Duration::from_secs(25),
            });
            runtime.load_thread(target.bot_id, target.task_id, target.thread_id);
            None
        }
        "loadOlder" => {
            if !runtime.load_older_for(&string(body, "botId")?, snapshot.history_request_generation)
            {
                return Err("history unavailable or already loading".into());
            }
            None
        }
        "send" => {
            let destination = snapshot
                .selected_thread
                .as_ref()
                .map(|thread| thread.thread_id.as_str())
                .or(snapshot.selected_bot.as_deref())
                .ok_or("no selected chat")?;
            if snapshot.send_receipts.values().any(|receipt| {
                receipt.bot_id == destination && receipt.outcome == crate::SendOutcome::Unknown
            }) {
                return Err("this conversation has an Unknown send; verify its exact entry before sending again".into());
            }
            chat::writable(
                &snapshot,
                body["files"]
                    .as_array()
                    .is_some_and(|files| !files.is_empty()),
            )?;
            let reply = chat::reply(&snapshot, &body["reply"])?;
            let text = body["text"].as_str().expect("validated text").to_owned();
            let files = uploads::consume(shared, job, body)?;
            let id = runtime.send_prepared(
                text,
                files,
                reply,
                snapshot.selected_thread.clone(),
                string(body, "botId")?,
            );
            if id == 0 {
                return Err("send admission refused".into());
            }
            Some(id)
        }
        "beginUpload" => return uploads::begin(shared, job, &snapshot),
        "dropUpload" => {
            uploads::discard(shared, job)?;
            None
        }
        "stop" | "startThread" => {
            let method = if job.name == "stop" {
                "stop"
            } else {
                "startThread"
            };
            let mut wire = json!({"botId":body["botId"]});
            if job.name == "startThread" {
                wire["text"] = body["text"].clone();
            } else if let Some(thread) = &snapshot.selected_thread {
                wire["botId"] = thread.thread_id.clone().into();
            }
            let id = runtime
                .try_tracked_api_action(method, wire, method)
                .map_err(|error| error.message())?;
            if job.name == "startThread" {
                *pending = Some(Selection {
                    generation: job.generation,
                    bot: string(body, "botId")?,
                    history_before: snapshot.history_request_generation,
                    thread: None,
                    creation: Some((id, snapshot.selected_thread.clone())),
                    deadline: Instant::now() + Duration::from_secs(40),
                });
            }
            Some(id)
        }
        "reaction" | "readReaction" => {
            let target = reaction_actions::Target {
                bot_id: snapshot
                    .selected_thread
                    .as_ref()
                    .map(|thread| thread.thread_id.clone())
                    .unwrap_or(string(body, "botId")?),
                entry_id: string(body, "entryId")?,
                seq: body["seq"].as_i64().expect("validated seq"),
            };
            let operation = if job.name == "reaction" {
                reaction_actions::Operation::Toggle(string(body, "emoji")?)
            } else {
                reaction_actions::Operation::Read
            };
            Some(
                runtime
                    .request_reaction(target, operation, job.generation)
                    .map_err(|error| error.message())?,
            )
        }
        "ackSend" => {
            let id = numeric(body, "id")?;
            if snapshot.send_receipts.get(&id).is_none_or(|receipt| {
                matches!(
                    receipt.outcome,
                    crate::SendOutcome::Sending | crate::SendOutcome::Unknown
                )
            }) {
                return Err("send absent, pending or Unknown; retained".into());
            }
            runtime.acknowledge_send(id);
            None
        }
        "confirmUnknownSend" => {
            let destination = snapshot
                .selected_thread
                .as_ref()
                .map(|thread| thread.thread_id.as_str())
                .or(snapshot.selected_bot.as_deref())
                .ok_or("selected destination missing")?;
            if !runtime.confirm_unknown_send(
                numeric(body, "id")?,
                destination,
                &string(body, "entryId")?,
            ) {
                return Err(
                    "exact Host entry/nonce confirmation unavailable; Unknown retained; no resend"
                        .into(),
                );
            }
            None
        }
        "ackApi" => {
            let id = numeric(body, "id")?;
            if snapshot.api_action_reservations.contains(&id)
                || snapshot
                    .api_action_receipts
                    .get(&id)
                    .is_none_or(|receipt| receipt.outcome == crate::ApiActionOutcome::Unknown)
            {
                return Err("API result absent, pending or Unknown; retained".into());
            }
            runtime.acknowledge_api_action(id);
            None
        }
        "ackReaction" => {
            let id = numeric(body, "id")?;
            if snapshot
                .reaction_actions
                .results
                .get(&id)
                .and_then(|slot| slot.completion.as_ref())
                .is_none_or(|result| result.outcome == crate::ApiActionOutcome::Unknown)
            {
                return Err("reaction absent, pending or Unknown; retained".into());
            }
            runtime.acknowledge_reaction(id);
            None
        }
        _ => return Err("unsupported command".into()),
    };
    Ok(json!({"ok":true,"kind":"enqueued","runtimeId":accepted.map(|id|id.to_string())}))
}
