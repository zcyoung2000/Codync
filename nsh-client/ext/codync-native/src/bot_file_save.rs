use base64::{Engine as _, engine::general_purpose::STANDARD};
use codync_nshm::{bridge::Session as BackendSession, shared_files::SharedFile};
use nsh_core::file_dialog::SaveDialog;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const MAX_SAVE_REQUESTS: usize = 4096;

#[derive(Clone, Copy)]
#[repr(u8)]
enum CancelSource {
    Request = 1,
    Session = 2,
    FutureDrop = 3,
}

#[derive(Clone)]
pub(crate) struct Controller(Arc<ControllerState>);

struct ControllerState {
    closed: AtomicBool,
    next_id: AtomicU64,
    active: Mutex<Option<(u64, String, String, Arc<Operation>)>>,
    seen_ids: Mutex<BTreeSet<String>>,
}

pub(crate) struct Operation {
    cancelled: AtomicU8,
    commit_started: AtomicBool,
    committed: AtomicBool,
    background: AtomicBool,
    picker_pending: AtomicBool,
    commit: Mutex<()>,
}

pub(crate) struct Lease {
    controller: Controller,
    id: u64,
    operation: Arc<Operation>,
}

pub(crate) struct BackgroundStage {
    controller: Controller,
    id: u64,
    operation: Arc<Operation>,
}

#[derive(Clone)]
pub(crate) struct Request {
    pub request_id: String,
    pub bot_id: String,
    pub generation: String,
    pub entry_id: String,
    pub file: SharedFile,
}

#[derive(Debug)]
pub(crate) enum Failure {
    Cancelled(&'static str),
    StaleScope,
    Read,
    TargetChanged,
    Integrity,
    Dialog,
    Filesystem(&'static str),
}

impl Controller {
    pub(crate) fn new() -> Self {
        Self(Arc::new(ControllerState {
            closed: AtomicBool::new(false),
            next_id: AtomicU64::new(1),
            active: Mutex::new(None),
            seen_ids: Mutex::new(BTreeSet::new()),
        }))
    }

    pub(crate) fn begin(&self, request: &Request) -> Result<Lease, String> {
        if self.0.closed.load(Ordering::Acquire) {
            return Err("Session closed".into());
        }
        let mut active = self
            .0
            .active
            .lock()
            .map_err(|_| "Bot-file save state unavailable")?;
        if active.is_some() {
            return Err("a Bot-file save is already active for this Session".into());
        }
        if self.0.closed.load(Ordering::Acquire) {
            return Err("Session closed".into());
        }
        let mut seen_ids = self
            .0
            .seen_ids
            .lock()
            .map_err(|_| "Bot-file save state unavailable")?;
        if seen_ids.contains(&request.request_id) {
            return Err("Bot-file save requestId was already used in this Session".into());
        }
        if seen_ids.len() >= MAX_SAVE_REQUESTS {
            return Err("Session Bot-file save request budget reached".into());
        }
        let id = self
            .0
            .next_id
            .try_update(Ordering::AcqRel, Ordering::Acquire, |id| id.checked_add(1))
            .map_err(|_| "Bot-file save request identity exhausted")?;
        seen_ids.insert(request.request_id.clone());
        let operation = Arc::new(Operation {
            cancelled: AtomicU8::new(0),
            commit_started: AtomicBool::new(false),
            committed: AtomicBool::new(false),
            background: AtomicBool::new(false),
            picker_pending: AtomicBool::new(false),
            commit: Mutex::new(()),
        });
        *active = Some((
            id,
            request.request_id.clone(),
            request.generation.clone(),
            operation.clone(),
        ));
        Ok(Lease {
            controller: self.clone(),
            id,
            operation,
        })
    }

    pub(crate) fn cancel_active(&self) {
        let operation = self.0.active.lock().ok().and_then(|active| {
            active
                .as_ref()
                .map(|(_, _, _, operation)| operation.clone())
        });
        if let Some(operation) = operation {
            operation.cancel(CancelSource::Session);
        }
    }

    pub(crate) fn cancel(&self, request_id: &str, generation: &str) -> bool {
        let Ok(active) = self.0.active.lock() else {
            return false;
        };
        let Some((_, active_id, active_generation, operation)) = active.as_ref() else {
            return false;
        };
        if active_id != request_id || active_generation != generation {
            return false;
        }
        operation.cancel(CancelSource::Request)
    }

    pub(crate) fn close(&self) {
        self.0.closed.store(true, Ordering::Release);
        self.cancel_active();
    }

    fn release(&self, id: u64) {
        if let Ok(mut active) = self.0.active.lock()
            && active
                .as_ref()
                .is_some_and(|(active_id, _, _, _)| *active_id == id)
        {
            *active = None;
        }
    }
}

impl Operation {
    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire) != 0
    }

    pub(crate) fn cancellation_failure(&self) -> Failure {
        Failure::Cancelled(self.cancellation_reason().unwrap_or("requestCancelled"))
    }

    fn cancellation_reason(&self) -> Option<&'static str> {
        match self.cancelled.load(Ordering::Acquire) {
            value if value == CancelSource::Request as u8 => Some("requestCancelled"),
            value if value == CancelSource::Session as u8 => Some("sessionClosed"),
            value if value == CancelSource::FutureDrop as u8 => Some("requestCancelled"),
            _ => None,
        }
    }

    fn cancel(&self, source: CancelSource) -> bool {
        let Ok(_commit) = self.commit.lock() else {
            return false;
        };
        if self.commit_started.load(Ordering::Acquire) || self.committed.load(Ordering::Acquire) {
            return false;
        }
        let _ =
            self.cancelled
                .compare_exchange(0, source as u8, Ordering::AcqRel, Ordering::Acquire);
        true
    }

    fn start_background(&self) -> Result<(), Failure> {
        if self.is_cancelled() {
            return Err(self.cancellation_failure());
        }
        self.background
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| Failure::Filesystem("busy"))
    }

    pub(crate) fn picker_pending(&self, value: bool) {
        self.picker_pending.store(value, Ordering::Release);
    }
}

impl Lease {
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn operation(&self) -> Arc<Operation> {
        self.operation.clone()
    }

    pub(crate) fn start_background(&self) -> Result<BackgroundStage, Failure> {
        self.operation.start_background()?;
        Ok(BackgroundStage {
            controller: self.controller.clone(),
            id: self.id,
            operation: self.operation.clone(),
        })
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.operation.cancel(CancelSource::FutureDrop);
        if !self.operation.background.load(Ordering::Acquire)
            && !self.operation.picker_pending.load(Ordering::Acquire)
        {
            self.controller.release(self.id);
        }
    }
}

impl Drop for BackgroundStage {
    fn drop(&mut self) {
        self.operation.background.store(false, Ordering::Release);
        if !self.operation.picker_pending.load(Ordering::Acquire) {
            self.controller.release(self.id);
        }
    }
}

impl Request {
    pub(crate) fn parse(body: &Value) -> Result<Self, String> {
        exact(
            body,
            &["requestId", "botId", "generation", "entryId", "file"],
        )?;
        let request_id = required_text(body, "requestId")?;
        uuid::Uuid::parse_str(&request_id).map_err(|_| "requestId must be a UUID")?;
        let bot_id = required_text(body, "botId")?;
        let generation = required_text(body, "generation")?;
        if generation.len() > 20
            || !generation.bytes().all(|byte| byte.is_ascii_digit())
            || generation.parse::<u64>().is_err()
        {
            return Err("invalid Session generation".into());
        }
        let entry_id = required_text(body, "entryId")?;
        if !identity(&bot_id) || !identity(&entry_id) {
            return Err("invalid Bot or entry identity".into());
        }
        let file_value = body
            .get("file")
            .filter(|value| value.is_object())
            .ok_or("SharedFile metadata required")?;
        exact(file_value, &["id", "name", "size", "sha256"])?;
        let file = SharedFile::parse(file_value).ok_or("invalid SharedFile metadata")?;
        Ok(Self {
            request_id,
            bot_id,
            generation,
            entry_id,
            file,
        })
    }

    pub(crate) fn check_admission(&self, poll: &Value) -> Result<String, String> {
        let session_id = poll
            .get("sessionId")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or("Session identity unavailable")?
            .to_owned();
        let snapshot = poll
            .get("snapshot")
            .filter(|value| value.is_object())
            .ok_or("Session snapshot unavailable")?;
        if poll["busy"] == true
            || poll["closed"] == true
            || poll["selecting"] == true
            || poll["generation"] != self.generation
            || snapshot["online"] != true
            || snapshot["selectedBot"] != self.bot_id
            || !snapshot["selectedThread"].is_null()
        {
            return Err("Bot-file save requires the selected online main chat".into());
        }
        Ok(session_id)
    }

    fn read_body(&self, offset: usize) -> Value {
        json!({"botId":self.bot_id,"generation":self.generation,"entryId":self.entry_id,
            "fileId":self.file.id,"offset":offset})
    }

    fn library_body(&self) -> Value {
        json!({"botId":self.bot_id,"generation":self.generation})
    }
}

pub(crate) fn base_result(session_id: &str, request: &Request) -> Value {
    json!({"method":"saveBotFile","sessionId":session_id,"requestId":request.request_id,
        "generation":request.generation,"botId":request.bot_id,"entryId":request.entry_id,
        "fileId":request.file.id,"outcome":"failed"})
}

pub(crate) fn terminal(mut base: Value, request: &Request, context: Option<Value>) -> Value {
    base["outcome"] = "saved".into();
    base["target"] = target_value(request);
    base["fileName"] = save_name(&request.file.name).into();
    if let Some(context) = context {
        base["context"] = context;
    }
    base
}

pub(crate) fn apply_failure(mut base: Value, failure: Failure, context: Option<Value>) -> Value {
    match failure {
        Failure::Cancelled(reason) => {
            base["outcome"] = "cancelled".into();
            base["reason"] = reason.into();
        }
        Failure::StaleScope => {
            base["outcome"] = "cancelled".into();
            base["reason"] = "scopeChanged".into();
        }
        Failure::Read => {
            base["error"] =
                json!({"code":"read","message":"Bot file could not be read or changed"});
        }
        Failure::TargetChanged => {
            base["error"] = json!({"code":"targetChanged","message":"The Library file no longer matches this row"});
        }
        Failure::Integrity => {
            base["error"] =
                json!({"code":"integrity","message":"Bot file integrity verification failed"});
        }
        Failure::Dialog => {
            base["error"] = json!({"code":"dialogUnavailable","message":"The system save dialog could not be opened"});
        }
        Failure::Filesystem(code) => {
            base["error"] = json!({"code":code,"message":filesystem_message(code)});
        }
    }
    if let Some(context) = context {
        base["context"] = context;
    }
    base
}

pub(crate) fn decode_chunk(
    reply: &Value,
    session_id: &str,
    request_body: &Value,
    request: &Request,
) -> Result<(Vec<u8>, Value), Failure> {
    if reply["ok"] != true {
        return Err(Failure::Read);
    }
    let context = reply
        .get("context")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or(Failure::Read)?;
    if context["online"] != true
        || context["selectedBot"] != request.bot_id
        || !context["selectedThread"].is_null()
        || context["historyGeneration"].as_str().is_none_or(|value| {
            value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return Err(Failure::StaleScope);
    }
    if reply["method"] != "readFile"
        || reply["sessionId"] != session_id
        || reply["request"] != *request_body
        || reply["botId"] != request.bot_id
        || reply["generation"] != request.generation
        || reply["scope"] != json!({"kind":"bot","botId":request.bot_id})
    {
        return Err(Failure::Read);
    }
    let offset = request_body["offset"].as_u64().ok_or(Failure::Read)? as usize;
    let target = reply["value"].get("target").ok_or(Failure::Read)?;
    exact(
        target,
        &["entryId", "fileId", "name", "size", "sha256", "offset"],
    )
    .map_err(|_| Failure::Read)?;
    if target["entryId"] != request.entry_id
        || target["fileId"] != request.file.id
        || target["name"] != request.file.name
        || target["size"].as_u64() != Some(request.file.size as u64)
        || target["sha256"] != request.file.sha256
        || target["offset"].as_u64() != Some(offset as u64)
        || reply["value"]["size"].as_u64() != Some(request.file.size as u64)
        || reply["value"]["integrity"] != "chunk-only-verify-whole-file-sha256"
    {
        return Err(Failure::TargetChanged);
    }
    let expected_len = request
        .file
        .size
        .checked_sub(offset)
        .ok_or(Failure::Integrity)?
        .min(codync_nshm::shared_files::CHUNK);
    let encoded = reply["value"]["data"].as_str().ok_or(Failure::Integrity)?;
    if encoded.len() != expected_len.div_ceil(3) * 4 {
        return Err(Failure::Integrity);
    }
    let bytes = STANDARD.decode(encoded).map_err(|_| Failure::Integrity)?;
    if bytes.len() != expected_len || STANDARD.encode(&bytes) != encoded {
        return Err(Failure::Integrity);
    }
    Ok((bytes, context))
}

pub(crate) fn decode_library_reply(
    reply: &Value,
    session_id: &str,
    request_body: &Value,
    request: &Request,
) -> Result<Value, Failure> {
    if reply["ok"] != true {
        return Err(Failure::Read);
    }
    let context = reply
        .get("context")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or(Failure::Read)?;
    if reply["method"] != "library"
        || reply["sessionId"] != session_id
        || reply["request"] != *request_body
        || reply["botId"] != request.bot_id
        || reply["generation"] != request.generation
        || reply["scope"] != json!({"kind":"bot","botId":request.bot_id})
        || context["online"] != true
        || context["selectedBot"] != request.bot_id
        || !context["selectedThread"].is_null()
        || context["historyGeneration"].as_str().is_none_or(|value| {
            value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return Err(Failure::StaleScope);
    }
    let items = reply["value"]["items"]
        .as_array()
        .filter(|items| items.len() <= 4096)
        .ok_or(Failure::TargetChanged)?;
    let rows: Vec<_> = items
        .iter()
        .filter(|item| {
            item["kind"] == "file"
                && item["entryId"] == request.entry_id
                && item["file"]["id"] == request.file.id
        })
        .collect();
    if rows.len() != 1 || SharedFile::parse(&rows[0]["file"]).as_ref() != Some(&request.file) {
        return Err(Failure::TargetChanged);
    }
    Ok(context)
}

pub(crate) fn check_scope(
    backend: &BackendSession,
    session_id: &str,
    request: &Request,
    context: &Value,
) -> Result<(), Failure> {
    backend
        .check_main_context(session_id, &request.generation, &request.bot_id, context)
        .map_err(|_| Failure::StaleScope)
}

pub(crate) async fn run(
    backend: BackendSession,
    session_id: String,
    request: Request,
    lease: Lease,
) -> Result<Value, String> {
    let response = base_result(&session_id, &request);
    let operation = lease.operation();
    if operation.is_cancelled() {
        return Ok(apply_failure(
            response,
            operation.cancellation_failure(),
            None,
        ));
    }
    let _stage = match lease.start_background() {
        Ok(stage) => stage,
        Err(error) => return Ok(apply_failure(response, error, None)),
    };

    operation.picker_pending(true);
    let picked = pick_save_path(
        SaveDialog::new()
            .file_name(save_name(&request.file.name))
            .title("Save file")
            .button_label("Save"),
    )
    .await;
    operation.picker_pending(false);
    if operation.is_cancelled() {
        return Ok(apply_failure(
            response,
            operation.cancellation_failure(),
            None,
        ));
    }
    let destination = match picked {
        Ok(Some(path)) => path,
        Ok(None) => {
            return Ok(apply_failure(
                response,
                Failure::Cancelled("userCancelled"),
                None,
            ));
        }
        Err(_) => return Ok(apply_failure(response, Failure::Dialog, None)),
    };

    if request.check_admission(&backend.poll()).is_err() {
        return Ok(apply_failure(response, Failure::StaleScope, None));
    }
    let library_body = request.library_body();
    let pending = match backend.read("library".into(), library_body.clone()) {
        Ok(pending) => pending,
        Err(_) if operation.is_cancelled() => {
            return Ok(apply_failure(
                response,
                operation.cancellation_failure(),
                None,
            ));
        }
        Err(_) => return Ok(apply_failure(response, Failure::Read, None)),
    };
    let library_operation = operation.clone();
    let library_result =
        blocking(move || pending.wait_cancellable(|| library_operation.is_cancelled()))
            .await
            .map_err(|_| "native Bot-file Library validation worker ended".to_owned())?;
    let library_reply = match library_result {
        Ok(reply) => reply,
        Err(_) if operation.is_cancelled() => {
            return Ok(apply_failure(
                response,
                operation.cancellation_failure(),
                None,
            ));
        }
        Err(_) if request.check_admission(&backend.poll()).is_err() => {
            return Ok(apply_failure(response, Failure::StaleScope, None));
        }
        Err(_) => return Ok(apply_failure(response, Failure::Read, None)),
    };
    let library_context =
        match decode_library_reply(&library_reply, &session_id, &library_body, &request) {
            Ok(context) => context,
            Err(Failure::Read) if request.check_admission(&backend.poll()).is_err() => {
                return Ok(apply_failure(response, Failure::StaleScope, None));
            }
            Err(error) => return Ok(apply_failure(response, error, None)),
        };
    if let Err(error) = check_scope(&backend, &session_id, &request, &library_context) {
        return Ok(apply_failure(response, error, Some(library_context)));
    }
    let create_session_id = session_id.clone();
    let create_request = request.clone();
    let create_operation = operation.clone();
    let create_lease_id = lease.id();
    let created = blocking(move || {
        if create_operation.is_cancelled() {
            return Err(create_operation.cancellation_failure());
        }
        let sink = Sink::create(
            &destination,
            &create_request,
            &create_session_id,
            create_lease_id,
        )?;
        if create_operation.is_cancelled() {
            return Err(create_operation.cancellation_failure());
        }
        Ok::<_, Failure>(sink)
    })
    .await
    .map_err(|_| "native Bot-file temporary-file worker ended".to_owned())?;
    let mut sink = match created {
        Ok(sink) => sink,
        Err(error) => return Ok(apply_failure(response, error, None)),
    };

    let mut offset = 0usize;
    let context: Option<Value> = Some(library_context);
    loop {
        if operation.is_cancelled() {
            return Ok(apply_failure(
                response,
                operation.cancellation_failure(),
                context,
            ));
        }
        if request.check_admission(&backend.poll()).is_err() {
            return Ok(apply_failure(response, Failure::StaleScope, context));
        }
        let read_body = request.read_body(offset);
        let pending = match backend.read("readFile".into(), read_body.clone()) {
            Ok(pending) => pending,
            Err(_) if operation.is_cancelled() => {
                return Ok(apply_failure(
                    response,
                    operation.cancellation_failure(),
                    context,
                ));
            }
            Err(_) => {
                return Ok(apply_failure(response, Failure::Read, context));
            }
        };
        let read_operation = operation.clone();
        let read_result =
            blocking(move || pending.wait_cancellable(|| read_operation.is_cancelled()))
                .await
                .map_err(|_| "native Bot-file read worker ended".to_owned())?;
        let reply = match read_result {
            Ok(reply) => reply,
            Err(_) if operation.is_cancelled() => {
                return Ok(apply_failure(
                    response,
                    operation.cancellation_failure(),
                    context,
                ));
            }
            Err(_) if request.check_admission(&backend.poll()).is_err() => {
                return Ok(apply_failure(response, Failure::StaleScope, context));
            }
            Err(_) => return Ok(apply_failure(response, Failure::Read, context)),
        };
        let (bytes, chunk_context) = match decode_chunk(&reply, &session_id, &read_body, &request) {
            Ok(result) => result,
            Err(Failure::Read) if request.check_admission(&backend.poll()).is_err() => {
                return Ok(apply_failure(response, Failure::StaleScope, context));
            }
            Err(error) => return Ok(apply_failure(response, error, context)),
        };
        if context.as_ref() != Some(&chunk_context) {
            return Ok(apply_failure(response, Failure::StaleScope, context));
        }
        let current_context = context.as_ref().expect("read context captured").clone();
        if let Err(error) = check_scope(&backend, &session_id, &request, &current_context) {
            return Ok(apply_failure(response, error, context));
        }

        let write_backend = backend.clone();
        let write_session_id = session_id.clone();
        let write_request = request.clone();
        let write_context = current_context.clone();
        let write_operation = operation.clone();
        let chunk_len = bytes.len();
        let empty_chunk = bytes.is_empty();
        let result = blocking(move || {
            let write_result = if write_operation.is_cancelled() {
                Err(write_operation.cancellation_failure())
            } else if let Err(error) = check_scope(
                &write_backend,
                &write_session_id,
                &write_request,
                &write_context,
            ) {
                Err(error)
            } else {
                sink.write_chunk(offset, &bytes, &write_operation)
                    .and_then(|()| {
                        check_scope(
                            &write_backend,
                            &write_session_id,
                            &write_request,
                            &write_context,
                        )
                    })
            };
            (write_result, sink)
        })
        .await
        .map_err(|_| "native Bot-file write worker ended".to_owned())?;
        let (write_result, returned_sink) = result;
        sink = returned_sink;
        if let Err(error) = write_result {
            return Ok(apply_failure(response, error, context));
        }
        offset = offset.saturating_add(chunk_len);
        if offset == request.file.size {
            break;
        }
        if empty_chunk || offset > request.file.size {
            return Ok(apply_failure(response, Failure::Integrity, context));
        }
    }

    let final_context = context.expect("offset-zero read always yields a context");
    let finish_backend = backend.clone();
    let finish_session_id = session_id.clone();
    let finish_request = request.clone();
    let finish_context = final_context.clone();
    let finish_operation = operation.clone();
    let finish_result = blocking(move || {
        let result = (|| {
            if finish_operation.is_cancelled() {
                return Err(finish_operation.cancellation_failure());
            }
            check_scope(
                &finish_backend,
                &finish_session_id,
                &finish_request,
                &finish_context,
            )?;
            sink.prepare_finish(&finish_operation)?;
            let _commit = finish_operation
                .commit
                .lock()
                .map_err(|_| Failure::Filesystem("filesystem"))?;
            check_cancelled(&finish_operation)?;
            match finish_backend.with_main_context(
                &finish_session_id,
                &finish_request.generation,
                &finish_request.bot_id,
                &finish_context,
                || {
                    check_cancelled(&finish_operation)?;
                    finish_operation
                        .commit_started
                        .store(true, Ordering::Release);
                    sink.commit()?;
                    finish_operation.committed.store(true, Ordering::Release);
                    Ok::<_, Failure>(())
                },
            ) {
                Ok(result) => result,
                Err(_) if finish_operation.is_cancelled() => {
                    Err(finish_operation.cancellation_failure())
                }
                Err(_) => Err(Failure::StaleScope),
            }
        })();
        (result, sink)
    })
    .await
    .map_err(|_| "native Bot-file commit worker ended".to_owned())?;
    let (finish_result, sink) = finish_result;
    drop(sink);
    match finish_result {
        Ok(()) => Ok(terminal(response, &request, Some(final_context))),
        Err(error) => Ok(apply_failure(response, error, Some(final_context))),
    }
}

pub(crate) fn save_name(name: &str) -> String {
    let portable = name
        .replace(
            |character: char| matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*'),
            "_",
        )
        .trim_end_matches(['.', ' '])
        .to_owned();
    let stem = portable.split('.').next().unwrap_or_default();
    if portable.is_empty() || reserved_device_name(stem) {
        format!(
            "file-{}",
            if portable.is_empty() {
                "download"
            } else {
                &portable
            }
        )
    } else {
        portable
    }
}

fn reserved_device_name(stem: &str) -> bool {
    let stem = stem.to_ascii_lowercase();
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit() && suffix != "0"
            })
        })
}

fn target_value(request: &Request) -> Value {
    json!({"botId":request.bot_id,"entryId":request.entry_id,"fileId":request.file.id,
        "name":request.file.name,"size":request.file.size,"sha256":request.file.sha256})
}

pub(crate) struct Sink {
    destination: PathBuf,
    partial: PathBuf,
    file: Option<File>,
    hash: Sha256,
    offset: usize,
    size: usize,
    sha256: String,
    keep: bool,
}

impl Sink {
    pub(crate) fn create(
        destination: &Path,
        request: &Request,
        session_id: &str,
        lease_id: u64,
    ) -> Result<Self, Failure> {
        if !destination.is_absolute() || destination.file_name().is_none() {
            return Err(Failure::Filesystem("invalidDestination"));
        }
        let parent = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or(Failure::Filesystem("invalidDestination"))?;
        let session = safe_component(session_id);
        let (partial, file) = create_partial(parent, &session, lease_id)?;
        Ok(Self {
            destination: destination.to_owned(),
            partial,
            file: Some(file),
            hash: Sha256::new(),
            offset: 0,
            size: request.file.size,
            sha256: request.file.sha256.clone(),
            keep: false,
        })
    }

    pub(crate) fn write_chunk(
        &mut self,
        offset: usize,
        bytes: &[u8],
        operation: &Operation,
    ) -> Result<(), Failure> {
        check_cancelled(operation)?;
        let expected_len = self
            .size
            .checked_sub(offset)
            .ok_or(Failure::Integrity)?
            .min(codync_nshm::shared_files::CHUNK);
        if offset != self.offset || bytes.len() != expected_len {
            return Err(Failure::Integrity);
        }
        let file = self
            .file
            .as_mut()
            .ok_or(Failure::Filesystem("filesystem"))?;
        file.write_all(bytes).map_err(classify_io)?;
        check_cancelled(operation)?;
        self.hash.update(bytes);
        self.offset += bytes.len();
        Ok(())
    }

    pub(crate) fn prepare_finish(&mut self, operation: &Operation) -> Result<(), Failure> {
        check_cancelled(operation)?;
        if self.offset != self.size || digest(&self.hash.clone().finalize()) != self.sha256 {
            return Err(Failure::Integrity);
        }
        self.file
            .as_mut()
            .ok_or(Failure::Filesystem("filesystem"))?
            .sync_all()
            .map_err(classify_io)?;
        check_cancelled(operation)?;
        self.file.take();
        Ok(())
    }

    pub(crate) fn commit(&mut self) -> Result<(), Failure> {
        fs::rename(&self.partial, &self.destination).map_err(classify_rename)?;
        self.keep = true;
        Ok(())
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        self.file.take();
        if !self.keep {
            let _ = fs::remove_file(&self.partial);
        }
    }
}

fn create_partial(parent: &Path, session_id: &str, id: u64) -> Result<(PathBuf, File), Failure> {
    for attempt in 0..4 {
        let path = parent.join(format!(
            ".codync-bot-file-{session_id}-{id}-{attempt}.partial"
        ));
        match open_partial(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(classify_io(error)),
        }
    }
    Err(Failure::Filesystem("temporaryFileUnavailable"))
}

fn open_partial(path: &Path) -> Result<File, io::Error> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn safe_component(value: &str) -> String {
    let safe: String = value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .take(64)
        .collect();
    if safe.is_empty() {
        "session".into()
    } else {
        safe
    }
}

fn check_cancelled(operation: &Operation) -> Result<(), Failure> {
    operation
        .cancellation_reason()
        .map(|reason| Err(Failure::Cancelled(reason)))
        .unwrap_or(Ok(()))
}

fn classify_io(error: io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::PermissionDenied => Failure::Filesystem("permissionDenied"),
        io::ErrorKind::NotFound => Failure::Filesystem("destinationUnavailable"),
        io::ErrorKind::Unsupported => Failure::Filesystem("unsupported"),
        _ => Failure::Filesystem("filesystem"),
    }
}

fn classify_rename(error: io::Error) -> Failure {
    if error.kind() == io::ErrorKind::AlreadyExists {
        Failure::Filesystem("targetConflict")
    } else {
        classify_io(error)
    }
}

fn filesystem_message(code: &str) -> &'static str {
    match code {
        "permissionDenied" => "Permission was denied for the selected destination",
        "destinationUnavailable" => "The selected destination is unavailable",
        "unsupported" => "The selected destination is unsupported on this platform",
        "targetConflict" => "The selected destination could not be replaced",
        "invalidDestination" => "The system picker returned an invalid destination",
        "temporaryFileUnavailable" => "A safe temporary file could not be created",
        _ => "The Bot file could not be saved",
    }
}

fn digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn exact(value: &Value, fields: &[&str]) -> Result<(), String> {
    let object = value.as_object().ok_or("expected an object")?;
    if object.len() != fields.len() || object.keys().any(|key| !fields.contains(&key.as_str())) {
        return Err("unexpected request fields".into());
    }
    Ok(())
}

fn required_text(value: &Value, key: &str) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty() && text.len() <= 4096 && !text.contains('\0'))
        .map(str::to_owned)
        .ok_or_else(|| format!("invalid {key}"))
}

fn identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const REQUEST_ID: &str = "9b183f33-fd63-42dd-8d9f-497fc447d044";
    const FILE_ID: &str = "f80551bc-7e73-4fae-99ac-09e51b775843";

    fn request(bytes: &[u8]) -> Request {
        Request {
            request_id: REQUEST_ID.into(),
            bot_id: "bot".into(),
            generation: "0".into(),
            entry_id: "entry".into(),
            file: SharedFile {
                id: FILE_ID.into(),
                name: "result.txt".into(),
                size: bytes.len(),
                sha256: format!("{:x}", Sha256::digest(bytes)),
            },
        }
    }

    fn request_body(request: &Request, offset: usize) -> Value {
        request.read_body(offset)
    }

    fn chunk_reply(request: &Request, offset: usize, bytes: &[u8]) -> Value {
        let body = request_body(request, offset);
        json!({
            "ok":true,
            "method":"readFile",
            "sessionId":"session",
            "requestId":"7",
            "generation":request.generation,
            "botId":request.bot_id,
            "scope":{"kind":"bot","botId":request.bot_id},
            "context":{"online":true,"historyGeneration":"2","selectedBot":request.bot_id,"selectedThread":null},
            "request":body,
            "value":{
                "data":STANDARD.encode(bytes),
                "size":request.file.size,
                "target":{"entryId":request.entry_id,"fileId":request.file.id,"name":request.file.name,
                    "size":request.file.size,"sha256":request.file.sha256,"offset":offset},
                "integrity":"chunk-only-verify-whole-file-sha256"
            }
        })
    }

    fn library_reply(request: &Request) -> Value {
        json!({
            "ok":true,
            "method":"library",
            "sessionId":"session",
            "requestId":"8",
            "generation":request.generation,
            "botId":request.bot_id,
            "scope":{"kind":"bot","botId":request.bot_id},
            "context":{"online":true,"historyGeneration":"2","selectedBot":request.bot_id,"selectedThread":null},
            "request":request.library_body(),
            "value":{"items":[{"kind":"file","entryId":request.entry_id,
                "file":{"id":request.file.id,"name":request.file.name,"size":request.file.size,
                    "sha256":request.file.sha256}}]}
        })
    }

    #[test]
    fn request_requires_exact_file_row_and_rejects_oversize_or_arbitrary_path() {
        let bytes = b"abc";
        let mut body = json!({
            "requestId":REQUEST_ID,
            "botId":"bot",
            "generation":"0",
            "entryId":"entry",
            "file":{"id":FILE_ID,"name":"result.txt","size":3,
                "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}
        });
        assert_eq!(Request::parse(&body).unwrap().file.size, bytes.len());
        body["path"] = "/tmp/anything".into();
        assert!(Request::parse(&body).is_err());
        body.as_object_mut().unwrap().remove("path");
        body["file"]["size"] = (codync_nshm::shared_files::MAX_FILE as u64 + 1).into();
        assert!(Request::parse(&body).is_err());
    }

    #[test]
    fn request_requires_main_online_selected_bot_context() {
        let request = request(b"abc");
        let valid = json!({"sessionId":"session","generation":"0","closed":false,"selecting":false,
            "snapshot":{"online":true,"selectedBot":"bot","selectedThread":null}});
        assert_eq!(request.check_admission(&valid).unwrap(), "session");
        let mut threaded = valid.clone();
        threaded["snapshot"]["selectedThread"] =
            json!({"botId":"bot","taskId":"task","threadId":"thread"});
        assert!(request.check_admission(&threaded).is_err());
    }

    #[test]
    fn each_read_chunk_requires_exact_identity_target_and_chunk_length() {
        let bytes = b"abc";
        let request = request(bytes);
        let body = request_body(&request, 0);
        let reply = chunk_reply(&request, 0, bytes);
        let (decoded, context) = decode_chunk(&reply, "session", &body, &request).unwrap();
        assert_eq!(decoded, bytes);
        assert_eq!(context["selectedBot"], "bot");

        let mut changed = reply.clone();
        changed["value"]["target"]["sha256"] = "0".repeat(64).into();
        assert!(matches!(
            decode_chunk(&changed, "session", &body, &request),
            Err(Failure::TargetChanged)
        ));

        let short = chunk_reply(&request, 0, b"ab");
        assert!(matches!(
            decode_chunk(&short, "session", &body, &request),
            Err(Failure::Integrity)
        ));
    }

    #[test]
    fn library_preflight_requires_one_exact_file_row_not_attachment_or_artifact() {
        let request = request(b"abc");
        let reply = library_reply(&request);
        let context =
            decode_library_reply(&reply, "session", &request.library_body(), &request).unwrap();
        assert_eq!(context["selectedBot"], "bot");

        let mut duplicate = reply.clone();
        duplicate["value"]["items"]
            .as_array_mut()
            .unwrap()
            .push(reply["value"]["items"][0].clone());
        assert!(matches!(
            decode_library_reply(&duplicate, "session", &request.library_body(), &request),
            Err(Failure::TargetChanged)
        ));

        let mut attachment = reply;
        attachment["value"]["items"][0]["kind"] = "attachment".into();
        assert!(matches!(
            decode_library_reply(&attachment, "session", &request.library_body(), &request),
            Err(Failure::TargetChanged)
        ));
    }

    #[test]
    fn official_save_name_rules_are_preserved() {
        assert_eq!(save_name("result.txt"), "result.txt");
        assert_eq!(save_name("a<>b?.txt"), "a__b_.txt");
        assert_eq!(save_name("CON.txt"), "file-CON.txt");
        assert_eq!(save_name("trailing.  "), "trailing");
        assert_eq!(save_name("..."), "file-download");
    }

    #[test]
    fn verified_stream_atomically_replaces_destination_and_cleans_partial() {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("result.txt");
        fs::write(&destination, b"old").unwrap();
        let bytes = vec![b'x'; codync_nshm::shared_files::CHUNK + 17];
        let request = request(&bytes);
        let controller = Controller::new();
        let lease = controller.begin(&request).unwrap();
        let operation = lease.operation();
        let mut sink = Sink::create(&destination, &request, "session", lease.id()).unwrap();
        sink.write_chunk(0, &bytes[..codync_nshm::shared_files::CHUNK], &operation)
            .unwrap();
        sink.write_chunk(
            codync_nshm::shared_files::CHUNK,
            &bytes[codync_nshm::shared_files::CHUNK..],
            &operation,
        )
        .unwrap();
        sink.prepare_finish(&operation).unwrap();
        {
            let _commit = operation.commit.lock().unwrap();
            sink.commit().unwrap();
            operation.committed.store(true, Ordering::Release);
        }
        assert_eq!(fs::read(&destination).unwrap(), bytes);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        assert!(!controller.cancel(&request.request_id, &request.generation));
    }

    #[test]
    fn wrong_stream_hash_and_cancel_preserve_destination_and_remove_partial() {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("result.txt");
        fs::write(&destination, b"old").unwrap();
        let initial_request = request(b"right");
        let controller = Controller::new();
        let lease = controller.begin(&initial_request).unwrap();
        let operation = lease.operation();
        let mut sink = Sink::create(&destination, &initial_request, "session", lease.id()).unwrap();
        assert!(sink.write_chunk(1, b"right", &operation).is_err());
        sink.write_chunk(0, b"wrong", &operation).unwrap();
        assert!(matches!(
            sink.prepare_finish(&operation),
            Err(Failure::Integrity)
        ));
        drop(sink);
        drop(lease);
        assert_eq!(fs::read(&destination).unwrap(), b"old");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);

        let mut next = request(b"right");
        next.request_id = "649cf4f7-2967-4de4-8d76-1466576c60f6".into();
        let lease = controller.begin(&next).unwrap();
        let operation = lease.operation();
        let mut sink = Sink::create(&destination, &next, "session", lease.id()).unwrap();
        sink.write_chunk(0, b"right", &operation).unwrap();
        assert!(controller.cancel(&next.request_id, &next.generation));
        assert!(matches!(
            sink.prepare_finish(&operation),
            Err(Failure::Cancelled(_))
        ));
        drop(sink);
        assert_eq!(fs::read(&destination).unwrap(), b"old");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn empty_file_still_reads_and_verifies_sha256() {
        let request = request(b"");
        let reply = chunk_reply(&request, 0, b"");
        let (decoded, _) =
            decode_chunk(&reply, "session", &request_body(&request, 0), &request).unwrap();
        assert!(decoded.is_empty());
        let directory = tempdir().unwrap();
        let destination = directory.path().join("empty.bin");
        let mut sink = Sink::create(&destination, &request, "session", 1).unwrap();
        let operation = Operation {
            cancelled: AtomicU8::new(0),
            commit_started: AtomicBool::new(false),
            committed: AtomicBool::new(false),
            background: AtomicBool::new(false),
            picker_pending: AtomicBool::new(false),
            commit: Mutex::new(()),
        };
        sink.write_chunk(0, &decoded, &operation).unwrap();
        sink.prepare_finish(&operation).unwrap();
        sink.commit().unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"");
    }

    #[test]
    fn dropped_future_cancels_partial_without_replacing_destination() {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("result.txt");
        fs::write(&destination, b"old").unwrap();
        let request = request(b"new");
        let controller = Controller::new();
        let lease = controller.begin(&request).unwrap();
        let operation = lease.operation();
        let mut sink = Sink::create(&destination, &request, "session", lease.id()).unwrap();
        sink.write_chunk(0, b"new", &operation).unwrap();
        drop(lease);
        assert!(matches!(
            sink.prepare_finish(&operation),
            Err(Failure::Cancelled("requestCancelled"))
        ));
        drop(sink);
        assert_eq!(fs::read(&destination).unwrap(), b"old");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn controller_enforces_single_use_and_single_active_request() {
        let controller = Controller::new();
        let first = request(b"a");
        let lease = controller.begin(&first).unwrap();
        assert!(controller.begin(&first).is_err());
        assert!(controller.cancel(&first.request_id, &first.generation));
        drop(lease);
        assert!(controller.begin(&first).is_err());
        let mut second = first.clone();
        second.request_id = "649cf4f7-2967-4de4-8d76-1466576c60f6".into();
        assert!(controller.begin(&second).is_ok());
    }

    #[test]
    fn cancellation_is_refused_after_atomic_commit_starts() {
        let controller = Controller::new();
        let request = request(b"content");
        let lease = controller.begin(&request).unwrap();
        let operation = lease.operation();
        operation.commit_started.store(true, Ordering::Release);
        assert!(!controller.cancel(&request.request_id, &request.generation));
    }
}
