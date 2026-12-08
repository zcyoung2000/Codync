use nsh_core::JsonValue;
use nsh_core::prelude::*;

/// A bounded local Host session. No Rust UI or platform capabilities are exported.
#[class]
pub struct Session {
    backend: codync_nshm::bridge::Session,
}

#[class]
impl Session {
    /// Creates an idle session. Explicitly command connect to start local Host access.
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            backend: codync_nshm::bridge::Session::new()?,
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
        self.backend.close();
    }
}
