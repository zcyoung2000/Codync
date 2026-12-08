use codync_nshm::remote::{bridge, configuration::Configuration};
use nsh_core::JsonValue;
use nsh_core::prelude::*;
use serde_json::json;
use std::sync::Mutex;

#[derive(Default)]
struct Lifecycle {
    configuration: Option<Configuration>,
    backend: Option<bridge::Session>,
    closed: bool,
}

/// A separate durable Remote context; no Bot selection, UI or arbitrary network API.
#[class]
pub struct RemoteSession {
    state: Mutex<Lifecycle>,
}

impl Default for RemoteSession {
    fn default() -> Self {
        Self {
            state: Mutex::new(Lifecycle::default()),
        }
    }
}

impl RemoteSession {
    fn backend(&self) -> Result<bridge::Session, String> {
        let state = self
            .state
            .lock()
            .map_err(|_| "Remote lifecycle unavailable")?;
        if state.closed {
            return Err("Remote is closed; no request dispatched".into());
        }
        state
            .backend
            .clone()
            .ok_or_else(|| "Remote is not activated; no request dispatched".into())
    }
}

#[class]
impl RemoteSession {
    /// Creates an inert account context without IO, credentials, a worker or network access.
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates this build's five public constants once, without activating account services.
    pub fn configure_remote(&self, body: JsonValue) -> Result<JsonValue, String> {
        let configuration = Configuration::parse(body)
            .map_err(|_| "Remote configuration does not match this application build")?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Remote lifecycle unavailable")?;
        if state.closed {
            return Err("Remote is closed; configuration refused".into());
        }
        let public = configuration.public();
        if state.configuration.is_none() {
            state.configuration = Some(configuration);
        }
        Ok(
            json!({"ok":true,"configured":true,"active":state.backend.is_some(),"configuration":public}),
        )
    }

    /// Explicitly starts bounded state/account restoration and managed Host refresh on a worker.
    pub fn start_remote(&self) -> Result<JsonValue, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Remote lifecycle unavailable")?;
        if state.closed {
            return Err("Remote is closed; activation refused".into());
        }
        if state.backend.is_none() {
            let configuration = state
                .configuration
                .as_ref()
                .ok_or("Configure Remote before activation")?;
            state.backend = Some(bridge::Session::configured(configuration)?);
        }
        Ok(json!({"ok":true,"configured":true,"active":true}))
    }

    /// Cached scope/revision and durable receipt metadata, never temporary capabilities.
    pub fn poll(&self) -> JsonValue {
        let Ok(state) = self.state.lock() else {
            return json!({"scope":null,"revision":0,"locked":true,"starting":false,
                "error":"Remote lifecycle unavailable","receipts":[],"configured":false,
                "active":false,"closed":true});
        };
        let mut value = state.backend.as_ref().map(bridge::Session::poll).unwrap_or_else(||
            json!({"scope":null,"revision":0,"locked":false,"starting":false,"error":null,"receipts":[]}));
        value["configured"] = state.configuration.is_some().into();
        value["active"] = (state.backend.is_some() && !state.closed).into();
        value["closed"] = state.closed.into();
        value
    }

    /// Returns a strictly scoped public Remote projection or exact retained receipt.
    pub fn read_remote(
        this: Instance<Self>,
        method: String,
        body: JsonValue,
    ) -> Result<Later<JsonValue>, String> {
        let pending = this.with(|session| session.backend()?.read(method, body))?;
        Ok(Later::new(async move {
            blocking(move || pending.wait())
                .await
                .map_err(|_| "Remote read task ended".to_owned())?
        }))
    }

    /// Queued work is not success; only the verified durable terminal receipt is returned.
    pub fn mutate_remote(
        this: Instance<Self>,
        action: String,
        body: JsonValue,
        label: String,
    ) -> Result<Later<JsonValue>, String> {
        let scope = body["expectedScope"].clone();
        let pending = this.with(|session| {
            if action == "finishSignIn" {
                codync_nshm::remote::configuration::validate_callback(
                    body["callback"].as_str().ok_or("Invalid native callback")?,
                )
                .map_err(|_| "Invalid native callback")?;
            }
            session.backend()?.mutate(action, body, label)
        });
        Ok(Later::new(async move {
            match pending {
                Ok(pending) => blocking(move || pending.wait())
                    .await
                    .map_err(|_| "Remote mutation task ended; outcome unknown".to_owned())?,
                Err(_) => Ok(
                    serde_json::json!({"scope":scope,"id":"","outcome":"notSent", "message":"Remote admission refused; no request dispatched"}),
                ),
            }
        }))
    }

    /// Removes only the exact terminal receipt; pending and Unknown results remain retained.
    pub fn acknowledge(this: Instance<Self>, body: JsonValue) -> Result<Later<JsonValue>, String> {
        let pending = this.with(|session| session.backend()?.acknowledge(body))?;
        Ok(Later::new(async move {
            blocking(move || pending.wait())
                .await
                .map_err(|_| "Remote acknowledgement task ended".to_owned())?
        }))
    }

    /// Permanently invalidates this instance; in-flight operations are never automatically replayed.
    pub fn close(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
            state.configuration = None;
            if let Some(backend) = state.backend.as_ref() {
                backend.close();
            }
        }
    }
}

impl Drop for RemoteSession {
    fn drop(&mut self) {
        self.close();
    }
}
