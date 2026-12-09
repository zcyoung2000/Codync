use base64::{Engine as _, engine::general_purpose::STANDARD};
use codync_nshm::bridge::Session as BackendSession;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const MAX_ARTIFACT: usize = 5 * 1024 * 1024;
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
    pub artifact_id: String,
    pub title: String,
    pub size: usize,
    pub sha256: String,
}

#[derive(Debug)]
pub(crate) enum Failure {
    Cancelled(&'static str),
    StaleScope,
    Read,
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
        let mut active = self.0.active.lock().map_err(|_| "save state unavailable")?;
        if active.is_some() {
            return Err("an artifact save is already active for this Session".into());
        }
        if self.0.closed.load(Ordering::Acquire) {
            return Err("Session closed".into());
        }
        let mut seen_ids = self
            .0
            .seen_ids
            .lock()
            .map_err(|_| "save state unavailable")?;
        if seen_ids.contains(&request.request_id) {
            return Err("save requestId was already used in this Session".into());
        }
        if seen_ids.len() >= MAX_SAVE_REQUESTS {
            return Err("Session save request budget reached".into());
        }
        let id = self
            .0
            .next_id
            .try_update(Ordering::AcqRel, Ordering::Acquire, |id| id.checked_add(1))
            .map_err(|_| "save request identity exhausted")?;
        seen_ids.insert(request.request_id.clone());
        let operation = Arc::new(Operation {
            cancelled: AtomicU8::new(0),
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
        if self.committed.load(Ordering::Acquire) {
            return false;
        }
        let _ =
            self.cancelled
                .compare_exchange(0, source as u8, Ordering::AcqRel, Ordering::Acquire);
        true
    }

    fn start_background(&self) -> Result<(), Failure> {
        if self.is_cancelled() {
            return Err(Failure::Cancelled(
                self.cancellation_reason().unwrap_or("requestCancelled"),
            ));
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
        exact(body, &["requestId", "botId", "generation", "artifact"])?;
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
        let artifact = body
            .get("artifact")
            .filter(|value| value.is_object())
            .ok_or("artifact metadata required")?;
        let fields = [
            "id",
            "botId",
            "entryId",
            "title",
            "size",
            "sha256",
            "createdAt",
            "updatedAt",
            "rev",
        ];
        let object = artifact.as_object().ok_or("artifact metadata required")?;
        if object.keys().any(|key| !fields.contains(&key.as_str()))
            || fields.iter().any(|key| !object.contains_key(*key))
        {
            return Err("invalid artifact metadata shape".into());
        }
        let artifact_id = required_text(artifact, "id")?;
        uuid::Uuid::parse_str(&artifact_id).map_err(|_| "invalid artifact ID")?;
        let title = required_text(artifact, "title")?;
        let size = artifact["size"]
            .as_u64()
            .filter(|size| (1..=MAX_ARTIFACT as u64).contains(size))
            .ok_or("artifact exceeds 5 MiB budget")? as usize;
        let sha256 = required_text(artifact, "sha256")?;
        if sha256.len() != 64
            || !sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err("invalid artifact SHA-256".into());
        }
        if artifact["botId"] != bot_id {
            return Err("artifact owner mismatch".into());
        }
        if let Some(entry_id) = artifact.get("entryId").filter(|value| !value.is_null()) {
            entry_id
                .as_str()
                .filter(|entry_id| !entry_id.trim().is_empty() && !entry_id.contains('\0'))
                .ok_or("invalid artifact entryId")?;
        }
        let created_at = artifact["createdAt"]
            .as_i64()
            .filter(|timestamp| *timestamp >= 0)
            .ok_or("invalid artifact createdAt")?;
        artifact["updatedAt"]
            .as_i64()
            .filter(|timestamp| *timestamp >= created_at)
            .ok_or("invalid artifact updatedAt")?;
        artifact["rev"]
            .as_i64()
            .filter(|revision| *revision >= 0)
            .ok_or("invalid artifact revision")?;
        Ok(Self {
            request_id,
            bot_id,
            generation,
            artifact_id,
            title,
            size,
            sha256,
        })
    }
}

pub(crate) fn session_id(poll: &Value) -> Result<String, String> {
    poll.get("sessionId")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Session identity unavailable".into())
}

pub(crate) fn base_result(session_id: &str, request_id: &str, request: &Request) -> Value {
    json!({"method":"saveArtifact","sessionId":session_id,"requestId":request_id,"generation":request.generation,
        "botId":request.bot_id,"artifactId":request.artifact_id,"outcome":"failed"})
}

pub(crate) fn terminal(mut base: Value, outcome: &str, context: Option<Value>) -> Value {
    base["outcome"] = outcome.into();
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
                json!({"code":"read","message":"Artifact could not be read or changed"});
        }
        Failure::Integrity => {
            base["error"] =
                json!({"code":"integrity","message":"Artifact integrity verification failed"});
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

pub(crate) fn decode_read_reply(
    reply: &Value,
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
    let value = &reply["value"];
    if reply["method"] != "readArtifact"
        || reply["request"] != *request_body
        || reply["botId"] != request.bot_id
        || reply["generation"] != request.generation
        || value["target"] != *request_body
        || value["integrity"] != "sha256"
        || value["size"].as_u64() != Some(request.size as u64)
    {
        return Err(Failure::Read);
    }
    let encoded = value["data"].as_str().ok_or(Failure::Integrity)?;
    if encoded.len() != 4 * request.size.div_ceil(3) {
        return Err(Failure::Integrity);
    }
    let bytes = STANDARD.decode(encoded).map_err(|_| Failure::Integrity)?;
    if bytes.len() != request.size || digest(&bytes) != request.sha256 {
        return Err(Failure::Integrity);
    }
    Ok((bytes, context))
}

pub(crate) fn check_scope(
    backend: &BackendSession,
    reply: &Value,
    request: &Request,
) -> Result<(), Failure> {
    let context = reply.get("context").ok_or(Failure::StaleScope)?;
    backend
        .check_main_context(
            reply["sessionId"].as_str().ok_or(Failure::StaleScope)?,
            &request.generation,
            &request.bot_id,
            context,
        )
        .map_err(|_| Failure::StaleScope)
}

pub(crate) fn filename(title: &str) -> String {
    let mut clean = String::new();
    for character in title.chars() {
        let character = if matches!(
            character,
            '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*'
        ) || character <= '\u{1f}'
            || character == '\u{7f}'
        {
            '-'
        } else {
            character
        };
        if clean.len() + character.len_utf8() > 220 {
            break;
        }
        clean.push(character);
    }
    let stem = clean
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let clean = if matches!(
        stem.as_str(),
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    ) {
        format!("file-{clean}")
    } else {
        clean
    };
    format!(
        "{}.html",
        if clean.is_empty() { "artifact" } else { &clean }
    )
}

pub(crate) fn write_atomic(
    destination: &Path,
    bytes: &[u8],
    request: &Request,
    session_id: &str,
    lease_id: u64,
    operation: &Operation,
    check: impl Fn() -> Result<(), Failure>,
    commit: impl FnOnce(&Path, &Path) -> Result<(), Failure>,
) -> Result<(), Failure> {
    if bytes.len() != request.size || digest(bytes) != request.sha256 {
        return Err(Failure::Integrity);
    }
    if !destination.is_absolute() || destination.file_name().is_none() {
        return Err(Failure::Filesystem("invalidDestination"));
    }
    check_cancelled(operation)?;
    check()?;
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or(Failure::Filesystem("invalidDestination"))?;
    let (temp_path, file) = create_partial(parent, session_id, lease_id)?;
    let mut partial = PartialFile::new(temp_path.clone(), file);
    check_cancelled(operation)?;
    check()?;
    partial.file_mut()?.write_all(bytes).map_err(classify_io)?;
    check_cancelled(operation)?;
    check()?;
    partial.file_mut()?.sync_all().map_err(classify_io)?;
    check_cancelled(operation)?;
    check()?;
    partial.close();
    let _commit = operation
        .commit
        .lock()
        .map_err(|_| Failure::Filesystem("filesystem"))?;
    check_cancelled(operation)?;
    check()?;
    commit(&temp_path, destination)?;
    operation.committed.store(true, Ordering::Release);
    partial.keep();
    Ok(())
}

struct PartialFile {
    path: PathBuf,
    file: Option<File>,
    keep: bool,
}

impl PartialFile {
    fn new(path: PathBuf, file: File) -> Self {
        Self {
            path,
            file: Some(file),
            keep: false,
        }
    }

    fn file_mut(&mut self) -> Result<&mut File, Failure> {
        self.file.as_mut().ok_or(Failure::Filesystem("filesystem"))
    }

    fn close(&mut self) {
        self.file.take();
    }

    fn keep(&mut self) {
        self.keep = true;
    }
}

impl Drop for PartialFile {
    fn drop(&mut self) {
        self.close();
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn create_partial(parent: &Path, session_id: &str, id: u64) -> Result<(PathBuf, File), Failure> {
    for attempt in 0..4 {
        let path = parent.join(format!(".codync-save-{session_id}-{id}-{attempt}.partial"));
        match open_partial(&path) {
            Ok(file) => {
                return Ok((path, file));
            }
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

pub(crate) fn classify_rename(error: io::Error) -> Failure {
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
        _ => "The artifact could not be saved",
    }
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn request(bytes: &[u8]) -> Request {
        Request {
            request_id: "9b183f33-fd63-42dd-8d9f-497fc447d044".into(),
            bot_id: "bot".into(),
            generation: "0".into(),
            artifact_id: "artifact".into(),
            title: "Report".into(),
            size: bytes.len(),
            sha256: digest(bytes),
        }
    }

    #[test]
    fn safe_name_removes_path_separators_and_controls() {
        assert_eq!(filename("../Report\nfinal"), "..-Report-final.html");
        assert_eq!(filename(""), "artifact.html");
        assert!(filename(&"x".repeat(300)).len() <= 225);
        assert!(filename(&"界".repeat(300)).len() <= 225);
    }

    #[test]
    fn request_metadata_matches_the_strict_library_read_shape() {
        let mut body = json!({
            "requestId":"9b183f33-fd63-42dd-8d9f-497fc447d044",
            "botId":"bot",
            "generation":"0",
            "artifact":{
                "id":"bfe57f2e-8f82-432e-9311-2a151ef9365a",
                "botId":"bot",
                "entryId":null,
                "title":"Report",
                "size":3,
                "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                "createdAt":1,
                "updatedAt":2,
                "rev":0
            }
        });
        assert!(Request::parse(&body).is_ok());
        body["artifact"].as_object_mut().unwrap().remove("rev");
        assert!(Request::parse(&body).is_err());
    }

    #[test]
    fn atomic_save_replaces_only_after_verified_sync() {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("report.html");
        fs::write(&destination, b"old").unwrap();
        let bytes = b"verified artifact";
        let request = request(bytes);
        let controller = Controller::new();
        let lease = controller.begin(&request).unwrap();
        let operation = lease.operation();
        write_atomic(
            &destination,
            bytes,
            &request,
            "session",
            lease.id(),
            &operation,
            || Ok(()),
            |temporary, destination| fs::rename(temporary, destination).map_err(classify_rename),
        )
        .unwrap();
        assert_eq!(fs::read(&destination).unwrap(), bytes);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn cancellation_preserves_existing_destination_and_removes_partial() {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("report.html");
        fs::write(&destination, b"old").unwrap();
        let bytes = b"verified artifact";
        let request = request(bytes);
        let controller = Controller::new();
        let lease = controller.begin(&request).unwrap();
        let operation = lease.operation();
        let checks = std::cell::Cell::new(0);
        let result = write_atomic(
            &destination,
            bytes,
            &request,
            "session",
            lease.id(),
            &operation,
            || {
                let count = checks.get();
                checks.set(count + 1);
                if count == 2 {
                    operation.cancel(CancelSource::Request);
                    Err(operation.cancellation_failure())
                } else {
                    Ok(())
                }
            },
            |temporary, destination| fs::rename(temporary, destination).map_err(classify_rename),
        );
        assert!(matches!(
            result,
            Err(Failure::Cancelled("requestCancelled"))
        ));
        assert_eq!(fs::read(&destination).unwrap(), b"old");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn dropped_future_cannot_start_a_destination_write() {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("report.html");
        fs::write(&destination, b"old").unwrap();
        let bytes = b"verified artifact";
        let request = request(bytes);
        let controller = Controller::new();
        let lease = controller.begin(&request).unwrap();
        let operation = lease.operation();
        drop(lease);

        let result = write_atomic(
            &destination,
            bytes,
            &request,
            "session",
            1,
            &operation,
            || Ok(()),
            |temporary, destination| fs::rename(temporary, destination).map_err(classify_rename),
        );

        assert!(matches!(
            result,
            Err(Failure::Cancelled("requestCancelled"))
        ));
        assert_eq!(fs::read(&destination).unwrap(), b"old");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn one_save_is_admitted_per_session() {
        let controller = Controller::new();
        let request = request(b"one");
        let lease = controller.begin(&request).unwrap();
        assert!(controller.begin(&request).is_err());
        drop(lease);
        assert!(controller.begin(&request).is_err());
        let mut next_request = request.clone();
        next_request.request_id = "649cf4f7-2967-4de4-8d76-1466576c60f6".into();
        assert!(controller.begin(&next_request).is_ok());
    }

    #[test]
    fn explicit_cancel_reports_request_cancellation() {
        let controller = Controller::new();
        let request = request(b"one");
        let lease = controller.begin(&request).unwrap();
        let operation = lease.operation();
        assert!(controller.cancel(&request.request_id, &request.generation));
        assert_eq!(operation.cancellation_reason(), Some("requestCancelled"));
        drop(lease);
    }
}
