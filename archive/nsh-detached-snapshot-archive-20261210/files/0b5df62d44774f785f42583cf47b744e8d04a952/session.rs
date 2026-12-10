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

    /// Refuses new work immediately and disposes the Runtime on its background worker.
    pub fn close(&self) {
        self.backend.close();
    }
}
