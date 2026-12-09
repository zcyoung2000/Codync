use nsh_core::JsonValue;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::*;
use serde_json::json;

/// A bounded local Host session. No Rust UI or platform capabilities are exported.
#[class]
pub struct Session {
    backend: codync_nshm::bridge::Session,
    saves: super::save::Controller,
    bot_file_saves: super::bot_file_save::Controller,
    artifact_opens: super::open_artifact::Controller,
}

#[class]
impl Session {
    /// Creates an idle session. Explicitly command connect to start local Host access.
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            backend: codync_nshm::bridge::Session::new()?,
            saves: super::save::Controller::new(),
            bot_file_saves: super::bot_file_save::Controller::new(),
            artifact_opens: super::open_artifact::Controller::new(),
        })
    }

    /// Returns the bounded cached snapshot and retained request receipts without network I/O.
    pub fn poll(&self) -> JsonValue {
        self.backend.poll()
    }

    /// Admits a validated product action. Admission never means Host success.
    pub fn command(&self, name: String, payload: JsonValue) -> JsonValue {
        self.backend.command(name, payload)
    }

    /// Starts local Connector OAuth. The authorize URL and device code stay in
    /// this one-shot channel and never enter the retained poll receipt.
    pub fn connector_oauth(
        this: Instance<Self>,
        method: String,
        body: JsonValue,
    ) -> Result<Later<JsonValue>, String> {
        let pending = this.with(|session| session.backend.connector_oauth(method, body))?;
        Ok(Later::new(async move {
            blocking(move || pending.wait())
                .await
                .map_err(|_| "native Connector OAuth task ended".to_owned())?
        }))
    }

    /// Reads or rotates a Routine webhook credential through a one-shot,
    /// identity-bound channel; successful keys never enter poll().
    pub fn routine_webhook(
        this: Instance<Self>,
        body: JsonValue,
    ) -> Result<Later<JsonValue>, String> {
        let pending = this.with(|session| session.backend.routine_webhook(body))?;
        Ok(Later::new(async move {
            blocking(move || pending.wait())
                .await
                .map_err(|_| "native Routine webhook task ended".to_owned())?
        }))
    }

    /// Reads an allowlisted local Host resource off the engine thread, with captured identity.
    pub fn read(
        this: Instance<Self>,
        method: String,
        body: JsonValue,
    ) -> Result<Later<JsonValue>, String> {
        let pending = this.with(|session| session.backend.read(method, body))?;
        Ok(Later::new(async move {
            blocking(move || pending.wait())
                .await
                .map_err(|_| "native read task ended".to_owned())?
        }))
    }

    /// Reads and verifies a Library artifact before showing the native save picker.
    pub fn save_artifact(
        this: Instance<Self>,
        body: JsonValue,
    ) -> Result<Later<JsonValue>, String> {
        let request = super::save::Request::parse(&body)?;
        let (backend, session_id, lease) = this.with(|session| {
            let session_id = super::save::session_id(&session.backend.poll())?;
            let lease = session.saves.begin(&request)?;
            Ok::<_, String>((session.backend.clone(), session_id, lease))
        })?;
        let request_id = request.request_id.clone();
        let response = super::save::base_result(&session_id, &request_id, &request);
        let read_body = json!({"botId":request.bot_id,"generation":request.generation,
            "artifact":body["artifact"]});
        Ok(Later::new(async move {
            let operation = lease.operation();
            if operation.is_cancelled() {
                return Ok::<_, String>(super::save::apply_failure(
                    response,
                    operation.cancellation_failure(),
                    None,
                ));
            }
            let pending = match backend.read("readArtifact".into(), read_body.clone()) {
                Ok(pending) => pending,
                Err(_) if operation.is_cancelled() => {
                    return Ok(super::save::apply_failure(
                        response,
                        operation.cancellation_failure(),
                        None,
                    ));
                }
                Err(_) => {
                    return Ok(super::save::apply_failure(
                        response,
                        super::save::Failure::Read,
                        None,
                    ));
                }
            };
            let stage = match lease.start_background() {
                Ok(stage) => stage,
                Err(error) => {
                    return Ok(super::save::apply_failure(response, error, None));
                }
            };
            let read_backend = backend.clone();
            let read_operation = operation.clone();
            let read_result = blocking(move || {
                let result = pending.wait_cancellable(|| read_operation.is_cancelled());
                (result, stage)
            })
            .await
            .map_err(|_| "native artifact read worker ended".to_owned())?;
            let (read_result, stage) = read_result;
            let read_reply = match read_result {
                Ok(reply) => reply,
                Err(_) if operation.is_cancelled() => {
                    return Ok(super::save::apply_failure(
                        response,
                        operation.cancellation_failure(),
                        None,
                    ));
                }
                Err(_) => {
                    return Ok(super::save::apply_failure(
                        response,
                        super::save::Failure::Read,
                        None,
                    ));
                }
            };
            let (bytes, context) =
                match super::save::decode_read_reply(&read_reply, &read_body, &request) {
                    Ok(result) => result,
                    Err(error) => {
                        return Ok(super::save::apply_failure(response, error, None));
                    }
                };
            if operation.is_cancelled() {
                return Ok(super::save::apply_failure(
                    response,
                    operation.cancellation_failure(),
                    Some(context),
                ));
            }
            if let Err(error) = super::save::check_scope(&backend, &read_reply, &request) {
                return Ok(super::save::apply_failure(response, error, Some(context)));
            }
            operation.picker_pending(true);
            let picked = pick_save_path(
                SaveDialog::new()
                    .file_name(super::save::filename(&request.title))
                    .filter(FileFilter::new("HTML", ["html"]))
                    .title("Save artifact")
                    .button_label("Save"),
            )
            .await;
            operation.picker_pending(false);
            if operation.is_cancelled() {
                return Ok(super::save::apply_failure(
                    response,
                    operation.cancellation_failure(),
                    Some(context),
                ));
            }
            let destination = match picked {
                Ok(Some(path)) => path,
                Ok(None) => {
                    return Ok(super::save::apply_failure(
                        response,
                        super::save::Failure::Cancelled("userCancelled"),
                        Some(context),
                    ));
                }
                Err(_) => {
                    return Ok(super::save::apply_failure(
                        response,
                        super::save::Failure::Dialog,
                        Some(context),
                    ));
                }
            };
            if let Err(error) = super::save::check_scope(&backend, &read_reply, &request) {
                return Ok(super::save::apply_failure(response, error, Some(context)));
            }
            let write_backend = read_backend;
            let write_request = request.clone();
            let write_reply = read_reply.clone();
            let write_operation = operation.clone();
            let write_session_id = session_id.clone();
            let write_id = lease.id();
            let commit_backend = write_backend.clone();
            let commit_reply = write_reply.clone();
            let commit_request = write_request.clone();
            let commit_session_id = write_session_id.clone();
            let write_result = blocking(move || {
                let check = || {
                    if write_operation.is_cancelled() {
                        return Err(write_operation.cancellation_failure());
                    }
                    super::save::check_scope(&write_backend, &write_reply, &write_request)
                };
                let commit = |temporary: &std::path::Path, destination: &std::path::Path| {
                    commit_backend
                        .with_main_context(
                            &commit_session_id,
                            &commit_request.generation,
                            &commit_request.bot_id,
                            &commit_reply["context"],
                            || {
                                std::fs::rename(temporary, destination)
                                    .map_err(super::save::classify_rename)
                            },
                        )
                        .map_err(|_| super::save::Failure::StaleScope)?
                };
                let result = super::save::write_atomic(
                    &destination,
                    &bytes,
                    &write_request,
                    &write_session_id,
                    write_id,
                    &write_operation,
                    check,
                    commit,
                );
                (result, stage)
            })
            .await
            .map_err(|_| "native artifact save worker ended".to_owned())?;
            let (write_result, _stage) = write_result;
            match write_result {
                Ok(()) => {
                    let mut result = super::save::terminal(response, "saved", Some(context));
                    result["fileName"] = super::save::filename(&request.title).into();
                    Ok(result)
                }
                Err(error) => Ok(super::save::apply_failure(response, error, Some(context))),
            }
        }))
    }

    /// Saves one exact Library Bot FileRow through the native system picker.
    pub fn save_bot_file(
        this: Instance<Self>,
        body: JsonValue,
    ) -> Result<Later<JsonValue>, String> {
        let request = super::bot_file_save::Request::parse(&body)?;
        let (backend, session_id, lease) = this.with(|session| {
            let poll = session.backend.poll();
            let session_id = request.check_admission(&poll)?;
            let lease = session.bot_file_saves.begin(&request)?;
            Ok::<_, String>((session.backend.clone(), session_id, lease))
        })?;
        Ok(Later::new(async move {
            super::bot_file_save::run(backend, session_id, request, lease).await
        }))
    }

    /// Opens the newest verified Library artifact in the system default application for HTML.
    pub fn open_artifact_in_browser(
        this: Instance<Self>,
        body: JsonValue,
    ) -> Result<Later<JsonValue>, String> {
        let request = super::open_artifact::Request::parse(&body)?;
        let (backend, session_id, lease) = this.with(|session| {
            let session_id = super::save::session_id(&session.backend.poll())?;
            let lease = session.artifact_opens.begin(&request)?;
            Ok::<_, String>((session.backend.clone(), session_id, lease))
        })?;
        let read_body = json!({"botId":request.bot_id,"generation":request.generation,
            "artifact":request.artifact});
        let response = super::open_artifact::base_result(&session_id, &request);
        Ok(Later::new(async move {
            let operation = lease.operation();
            if operation.is_cancelled() {
                return Ok::<_, String>(super::open_artifact::apply_failure(
                    response,
                    operation.cancellation_failure(),
                    None,
                ));
            }
            let pending = match backend.read("readArtifact".into(), read_body.clone()) {
                Ok(pending) => pending,
                Err(_) if operation.is_cancelled() => {
                    return Ok(super::open_artifact::apply_failure(
                        response,
                        operation.cancellation_failure(),
                        None,
                    ));
                }
                Err(_) => {
                    return Ok(super::open_artifact::apply_failure(
                        response,
                        super::open_artifact::Failure::Read,
                        None,
                    ));
                }
            };
            let read_operation = operation.clone();
            let read_result =
                blocking(move || pending.wait_cancellable(|| read_operation.is_cancelled()))
                    .await
                    .map_err(|_| "native artifact read worker ended".to_owned())?;
            let read_reply = match read_result {
                Ok(reply) => reply,
                Err(_) if operation.is_cancelled() => {
                    return Ok(super::open_artifact::apply_failure(
                        response,
                        operation.cancellation_failure(),
                        None,
                    ));
                }
                Err(_) => {
                    return Ok(super::open_artifact::apply_failure(
                        response,
                        super::open_artifact::Failure::Read,
                        None,
                    ));
                }
            };
            let (bytes, context) =
                match super::open_artifact::decode_read_reply(&read_reply, &session_id, &request) {
                    Ok(result) => result,
                    Err(error) => {
                        return Ok(super::open_artifact::apply_failure(response, error, None));
                    }
                };
            if operation.is_cancelled() {
                return Ok(super::open_artifact::apply_failure(
                    response,
                    operation.cancellation_failure(),
                    Some(context),
                ));
            }
            if let Err(error) = super::open_artifact::check_scope(&backend, &read_reply, &request) {
                return Ok(super::open_artifact::apply_failure(
                    response,
                    error,
                    Some(context),
                ));
            }
            let write_backend = backend.clone();
            let write_reply = read_reply.clone();
            let write_request = request.clone();
            let write_operation = operation.clone();
            let file_result = blocking(move || {
                let check = || {
                    if write_operation.is_cancelled() {
                        return Err(write_operation.cancellation_failure());
                    }
                    super::open_artifact::check_scope(&write_backend, &write_reply, &write_request)
                };
                let result = super::open_artifact::artifact_root().and_then(|directory| {
                    super::open_artifact::persist_verified(
                        directory,
                        &write_request,
                        &bytes,
                        &write_operation,
                        check,
                    )
                });
                (result, ())
            })
            .await
            .map_err(|_| "native artifact preparation worker ended".to_owned())?;
            let (file_result, ()) = file_result;
            let path = match file_result {
                Ok(path) => path,
                Err(error) => {
                    return Ok(super::open_artifact::apply_failure(
                        response,
                        error,
                        Some(context),
                    ));
                }
            };
            if operation.is_cancelled() {
                return Ok(super::open_artifact::apply_failure(
                    response,
                    operation.cancellation_failure(),
                    Some(context),
                ));
            }
            let begin_open = backend.with_main_context(
                &session_id,
                &request.generation,
                &request.bot_id,
                &context,
                || operation.begin_open(),
            );
            match begin_open {
                Ok(true) => {}
                Ok(false) => {
                    return Ok(super::open_artifact::apply_failure(
                        response,
                        operation.cancellation_failure(),
                        Some(context),
                    ));
                }
                Err(_) => {
                    return Ok(super::open_artifact::apply_failure(
                        response,
                        super::open_artifact::Failure::StaleScope,
                        Some(context),
                    ));
                }
            }
            match open_path(path).await {
                Ok(()) => Ok(super::open_artifact::terminal(
                    response,
                    "opened",
                    Some(context),
                )),
                Err(_) => Ok(super::open_artifact::apply_failure(
                    response,
                    super::open_artifact::Failure::Open,
                    Some(context),
                )),
            }
        }))
    }

    /// Cancels an artifact open only before the native OS open request is submitted.
    pub fn cancel_artifact_open(&self, request_id: String, generation: String) -> bool {
        self.artifact_opens.cancel(&request_id, &generation)
    }

    /// Cancels only the exact in-flight artifact save in this Session.
    pub fn cancel_artifact_save(&self, request_id: String, generation: String) -> bool {
        self.saves.cancel(&request_id, &generation)
    }

    /// Cancels only the exact in-flight Bot-file save in this Session.
    pub fn cancel_bot_file_save(&self, request_id: String, generation: String) -> bool {
        self.bot_file_saves.cancel(&request_id, &generation)
    }

    /// Appends at most 384 KiB from File.slice().arrayBuffer() to an identity-bound upload stage.
    pub fn upload_chunk(
        this: Instance<Self>,
        body: JsonValue,
        bytes: Vec<u8>,
    ) -> Result<Later<JsonValue>, String> {
        let pending = this.with(|session| session.backend.upload_chunk(body, bytes))?;
        Ok(Later::new(async move {
            blocking(move || pending.wait())
                .await
                .map_err(|_| "native upload task ended".to_owned())?
        }))
    }

    /// Refuses new work immediately and disposes the Runtime on its background worker.
    pub fn close(&self) {
        self.saves.close();
        self.bot_file_saves.close();
        self.artifact_opens.close();
        self.backend.close();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.saves.close();
        self.bot_file_saves.close();
        self.artifact_opens.close();
        self.backend.close();
    }
}
