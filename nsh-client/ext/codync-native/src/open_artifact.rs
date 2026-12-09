use codync_nshm::bridge::Session as BackendSession;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use uuid::Uuid;

const MAX_OPEN_REQUESTS: usize = 4096;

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
    opening: AtomicBool,
    gate: Mutex<()>,
}

pub(crate) struct Lease {
    controller: Controller,
    id: u64,
    operation: Arc<Operation>,
}

#[derive(Clone)]
pub(crate) struct Request {
    common: super::save::Request,
    filename_id: String,
    pub artifact: Value,
}

#[derive(Debug)]
pub(crate) enum Failure {
    Cancelled(&'static str),
    StaleScope,
    Read,
    Integrity,
    TemporaryFile,
    Open,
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
        let mut active = self.0.active.lock().map_err(|_| "open state unavailable")?;
        if active.is_some() {
            return Err("an artifact open is already active for this Session".into());
        }
        if self.0.closed.load(Ordering::Acquire) {
            return Err("Session closed".into());
        }
        let mut seen_ids = self
            .0
            .seen_ids
            .lock()
            .map_err(|_| "open state unavailable")?;
        if seen_ids.contains(&request.request_id) {
            return Err("open requestId was already used in this Session".into());
        }
        if seen_ids.len() >= MAX_OPEN_REQUESTS {
            return Err("Session open request budget reached".into());
        }
        let id = self
            .0
            .next_id
            .try_update(Ordering::AcqRel, Ordering::Acquire, |id| id.checked_add(1))
            .map_err(|_| "open request identity exhausted")?;
        seen_ids.insert(request.request_id.clone());
        let operation = Arc::new(Operation {
            cancelled: AtomicU8::new(0),
            opening: AtomicBool::new(false),
            gate: Mutex::new(()),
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
        let reason = match self.cancelled.load(Ordering::Acquire) {
            value if value == CancelSource::Request as u8 => "requestCancelled",
            value if value == CancelSource::Session as u8 => "sessionClosed",
            _ => "requestCancelled",
        };
        Failure::Cancelled(reason)
    }

    fn cancel(&self, source: CancelSource) -> bool {
        let Ok(_gate) = self.gate.lock() else {
            return false;
        };
        if self.opening.load(Ordering::Acquire) {
            return false;
        }
        let _ =
            self.cancelled
                .compare_exchange(0, source as u8, Ordering::AcqRel, Ordering::Acquire);
        true
    }

    pub(crate) fn begin_open(&self) -> bool {
        let Ok(_gate) = self.gate.lock() else {
            return false;
        };
        if self.is_cancelled() {
            return false;
        }
        self.opening.store(true, Ordering::Release);
        true
    }
}

impl Lease {
    pub(crate) fn operation(&self) -> Arc<Operation> {
        self.operation.clone()
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.operation.cancel(CancelSource::FutureDrop);
        self.controller.release(self.id);
    }
}

impl Request {
    pub(crate) fn parse(body: &Value) -> Result<Self, String> {
        let common = super::save::Request::parse(body)?;
        let artifact = body["artifact"].clone();
        let filename_id = Uuid::parse_str(&common.artifact_id)
            .map_err(|_| "invalid artifact ID")?
            .to_string();
        Ok(Self {
            common,
            filename_id,
            artifact,
        })
    }

    fn read_body(&self) -> Value {
        json!({"botId":self.bot_id,"generation":self.generation,"artifact":self.artifact})
    }
}

impl Deref for Request {
    type Target = super::save::Request;

    fn deref(&self) -> &Self::Target {
        &self.common
    }
}

pub(crate) fn base_result(session_id: &str, request: &Request) -> Value {
    json!({"method":"openArtifactInBrowser","sessionId":session_id,"requestId":request.request_id,
        "generation":request.generation,"botId":request.bot_id,"artifactId":request.artifact_id,
        "target":{"botId":request.bot_id,"artifactId":request.artifact_id,"size":request.size,"sha256":request.sha256},
        "outcome":"failed"})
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
        Failure::TemporaryFile => {
            base["error"] = json!({"code":"temporaryFile","message":"Verified artifact could not be prepared for opening"});
        }
        Failure::Open => {
            base["error"] = json!({"code":"systemOpen","message":"The system could not open the verified artifact"});
        }
    }
    if let Some(context) = context {
        base["context"] = context;
    }
    base
}

pub(crate) fn decode_read_reply(
    reply: &Value,
    expected_session_id: &str,
    request: &Request,
) -> Result<(Vec<u8>, Value), Failure> {
    if reply["sessionId"] != expected_session_id {
        return Err(Failure::Read);
    }
    let read_body = request.read_body();
    super::save::decode_read_reply(reply, &read_body, &request.common).map_err(|failure| {
        match failure {
            super::save::Failure::Integrity => Failure::Integrity,
            _ => Failure::Read,
        }
    })
}

pub(crate) fn check_scope(
    backend: &BackendSession,
    reply: &Value,
    request: &Request,
) -> Result<(), Failure> {
    super::save::check_scope(backend, reply, &request.common).map_err(|_| Failure::StaleScope)
}

pub(crate) fn persist_verified(
    dir: &Path,
    request: &Request,
    bytes: &[u8],
    operation: &Operation,
    check_scope: impl Fn() -> Result<(), Failure>,
) -> Result<PathBuf, Failure> {
    if operation.is_cancelled() {
        return Err(operation.cancellation_failure());
    }
    if bytes.len() != request.size {
        return Err(Failure::Integrity);
    }
    let hash = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if hash != request.sha256 {
        return Err(Failure::Integrity);
    }
    check_scope()?;
    let _guard = FILE_WRITE_LOCK.lock().map_err(|_| Failure::TemporaryFile)?;
    if operation.is_cancelled() {
        return Err(operation.cancellation_failure());
    }
    check_scope()?;
    fs::create_dir_all(dir).map_err(|_| Failure::TemporaryFile)?;
    let destination = dir.join(format!("{}.html", request.filename_id));
    if let Ok(metadata) = fs::symlink_metadata(&destination) {
        if !metadata.file_type().is_file() {
            return Err(Failure::TemporaryFile);
        }
        let mut existing = Vec::with_capacity(request.size);
        fs::File::open(&destination)
            .and_then(|file| {
                file.take(request.size.saturating_add(1) as u64)
                    .read_to_end(&mut existing)
            })
            .map_err(|_| Failure::TemporaryFile)?;
        if existing.len() == request.size && existing == bytes {
            return Ok(destination);
        }
    }
    if operation.is_cancelled() {
        return Err(operation.cancellation_failure());
    }
    let temporary = dir.join(format!(
        ".{}.{}.partial",
        request.filename_id,
        Uuid::new_v4()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|_| Failure::TemporaryFile)?;
    let write_result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if write_result.is_err() {
        let _ = fs::remove_file(&temporary);
        return Err(Failure::TemporaryFile);
    }
    if operation.is_cancelled() {
        let _ = fs::remove_file(&temporary);
        return Err(operation.cancellation_failure());
    }
    if let Err(error) = check_scope() {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }

    let _gate = match operation.gate.lock() {
        Ok(gate) => gate,
        Err(_) => {
            let _ = fs::remove_file(&temporary);
            return Err(Failure::TemporaryFile);
        }
    };
    if operation.is_cancelled() {
        let _ = fs::remove_file(&temporary);
        return Err(operation.cancellation_failure());
    }
    if let Err(error) = check_scope() {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    if fs::rename(&temporary, &destination).is_err() {
        let _ = fs::remove_file(&temporary);
        return Err(Failure::TemporaryFile);
    }
    Ok(destination)
}

static FILE_WRITE_LOCK: Mutex<()> = Mutex::new(());
static ARTIFACT_ROOT: OnceLock<Result<PathBuf, ()>> = OnceLock::new();

pub(crate) fn artifact_root() -> Result<&'static Path, Failure> {
    match ARTIFACT_ROOT.get_or_init(|| {
        tempfile::Builder::new()
            .prefix("codync-artifacts-")
            .tempdir()
            .map(|directory| directory.keep())
            .map_err(|_| ())
    }) {
        Ok(path) if path.is_absolute() => Ok(path),
        _ => Err(Failure::TemporaryFile),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha256};
    use tempfile::tempdir;

    fn request() -> Request {
        let bytes = b"<h1>hello</h1>";
        let hash = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        Request::parse(&json!({
            "requestId":"a47c3971-29f8-423b-b4bf-2794da1a50ce",
            "botId":"bot-1",
            "generation":"9",
            "artifact":{
                "id":"691f4d79-0925-4d85-89bb-4f20def5f66e",
                "botId":"bot-1",
                "entryId":"entry-1",
                "title":"Report",
                "size":bytes.len(),
                "sha256":hash,
                "createdAt":1,
                "updatedAt":2,
                "rev":3
            }
        }))
        .unwrap()
    }

    #[test]
    fn request_requires_exact_artifact_owner_generation_and_size() {
        let request = request();
        assert_eq!(request.artifact_id, "691f4d79-0925-4d85-89bb-4f20def5f66e");
        let mut invalid = json!({
            "requestId":"a47c3971-29f8-423b-b4bf-2794da1a50ce",
            "botId":"bot-1",
            "generation":"9",
            "artifact":request.artifact
        });
        invalid["arbitraryPath"] = "file:///etc/passwd".into();
        assert!(Request::parse(&invalid).is_err());
        invalid.as_object_mut().unwrap().remove("arbitraryPath");
        invalid["artifact"]["botId"] = "other-bot".into();
        assert!(Request::parse(&invalid).is_err());
    }

    #[test]
    fn persist_writes_verified_bytes_atomically_to_private_artifact_path() {
        let request = request();
        let bytes = b"<h1>hello</h1>";
        let directory = tempdir().unwrap();
        let operation = Operation {
            cancelled: AtomicU8::new(0),
            opening: AtomicBool::new(false),
            gate: Mutex::new(()),
        };
        let path =
            persist_verified(directory.path(), &request, bytes, &operation, || Ok(())).unwrap();
        let expected_name = format!("{}.html", request.filename_id);
        assert_eq!(path.file_name().unwrap().to_str().unwrap(), expected_name);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let reused =
            persist_verified(directory.path(), &request, bytes, &operation, || Ok(())).unwrap();
        assert_eq!(reused, path);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);

        let updated_bytes = b"<h1>updated</h1>";
        let mut updated = request.clone();
        updated.common.size = updated_bytes.len();
        updated.common.sha256 = Sha256::digest(updated_bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        updated.artifact["size"] = updated.common.size.into();
        updated.artifact["sha256"] = updated.common.sha256.clone().into();
        let updated_path = persist_verified(
            directory.path(),
            &updated,
            updated_bytes,
            &operation,
            || Ok(()),
        )
        .unwrap();
        assert_eq!(updated_path, path);
        assert_eq!(fs::read(&updated_path).unwrap(), updated_bytes);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn read_result_requires_matching_session_target_size_and_sha256() {
        let request = request();
        let bytes = b"<h1>hello</h1>";
        let read_body = request.read_body();
        let context = json!({"online":true,"historyGeneration":"12","selectedBot":"bot-1","selectedThread":null});
        let reply = json!({
            "ok":true,
            "sessionId":"session-1",
            "method":"readArtifact",
            "request":read_body.clone(),
            "botId":"bot-1",
            "generation":"9",
            "context":context,
            "value":{"target":read_body,"integrity":"sha256","size":bytes.len(),"data":STANDARD.encode(bytes)}
        });
        let (verified, returned_context) =
            decode_read_reply(&reply, "session-1", &request).unwrap();
        assert_eq!(verified, bytes);
        assert_eq!(returned_context["selectedBot"], "bot-1");

        let mut wrong_session = reply.clone();
        wrong_session["sessionId"] = "different-session".into();
        assert!(matches!(
            decode_read_reply(&wrong_session, "session-1", &request),
            Err(Failure::Read)
        ));

        let mut wrong_target = reply.clone();
        wrong_target["value"]["target"]["artifact"]["id"] = "another-artifact".into();
        assert!(matches!(
            decode_read_reply(&wrong_target, "session-1", &request),
            Err(Failure::Read)
        ));

        let mut wrong_hash = reply;
        wrong_hash["value"]["data"] = STANDARD.encode(b"<h1>hellp</h1>").into();
        assert!(matches!(
            decode_read_reply(&wrong_hash, "session-1", &request),
            Err(Failure::Integrity)
        ));
    }

    #[test]
    fn cancelled_or_bad_hash_never_persists_or_starts_os_open() {
        let request = request();
        let directory = tempdir().unwrap();
        let operation = Operation {
            cancelled: AtomicU8::new(CancelSource::Request as u8),
            opening: AtomicBool::new(false),
            gate: Mutex::new(()),
        };
        assert!(matches!(
            persist_verified(
                directory.path(),
                &request,
                b"<h1>hello</h1>",
                &operation,
                || Ok(())
            ),
            Err(Failure::Cancelled(_))
        ));
        let active = Operation {
            cancelled: AtomicU8::new(0),
            opening: AtomicBool::new(false),
            gate: Mutex::new(()),
        };
        assert!(matches!(
            persist_verified(directory.path(), &request, b"altered", &active, || Ok(())),
            Err(Failure::Integrity)
        ));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
        assert!(active.begin_open());
        assert!(!active.cancel(CancelSource::Request));
    }

    #[test]
    fn controller_fences_concurrent_and_reused_open_requests() {
        let controller = Controller::new();
        let request = request();
        let lease = controller.begin(&request).unwrap();
        assert!(controller.begin(&request).is_err());
        assert!(!controller.cancel("wrong-request", "9"));
        assert!(controller.cancel(&request.request_id, "9"));
        drop(lease);
        assert!(controller.begin(&request).is_err());
    }
}
