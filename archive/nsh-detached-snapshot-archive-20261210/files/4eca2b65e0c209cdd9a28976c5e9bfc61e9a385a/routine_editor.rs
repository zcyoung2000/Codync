//! Pure Routine editor protocol helpers.
//!
//! The UI wiring lives in the existing page renderer and is intentionally kept
//! separate while the shared renderer is being integrated.  These helpers only
//! construct requests or project data returned by the Host; they never claim a
//! run, retry, or webhook is successful before the corresponding Host response
//! has been received.

use serde_json::{json, Value};

/// Capabilities relevant to creating and managing a Routine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoutineCapabilities {
    pub online: bool,
    pub routine_folder: bool,
}

impl RoutineCapabilities {
    /// Reads the stable capability advertised by `hello`.
    pub fn from_hello(online: bool, hello: &Value) -> Self {
        Self {
            online,
            routine_folder: hello["routineFolder"] == true,
        }
    }

    pub fn may_save(&self) -> bool {
        self.online
    }

    /// `routineWebhook` is a Host API rather than a cloud sign-in operation.
    /// It is only exposed for a saved webhook/event Routine while the Host is
    /// online; an absent response must remain an unavailable/error state.
    pub fn may_read_webhook(&self, routine_id: &str, triggers: &[Value]) -> bool {
        self.online
            && !routine_id.trim().is_empty()
            && triggers.iter().any(|trigger| {
                matches!(trigger["type"].as_str(), Some("webhook" | "event"))
            })
    }
}

/// Build the exact `saveRoutine` body used for both creation and editing.
///
/// `folder` is omitted when the Host does not advertise `hello.routineFolder`;
/// an explicit empty folder is encoded as `null`, which is the Host's clear
/// operation.  No credentials or runtime state are copied into this body.
pub fn save_payload(
    capabilities: RoutineCapabilities,
    bot_id: &str,
    routine_id: Option<&str>,
    name: &str,
    instruction: &str,
    triggers: Value,
    enabled: bool,
    timeout_seconds: u64,
    folder: Option<&str>,
) -> Result<Value, &'static str> {
    if !capabilities.may_save() {
        return Err("Host is offline");
    }
    if bot_id.trim().is_empty() || name.trim().is_empty() || instruction.trim().is_empty() {
        return Err("bot, name, and instruction are required");
    }
    if !(1..=86_400).contains(&timeout_seconds) {
        return Err("timeout must be between 1 and 86400 seconds");
    }
    let Some(trigger_items) = triggers.as_array() else {
        return Err("triggers must be an array");
    };
    if trigger_items.is_empty() || trigger_items.len() > 20 {
        return Err("a Routine requires 1 to 20 triggers");
    }
    if trigger_items.iter().any(|trigger| {
        !trigger.is_object()
            || !matches!(
                trigger["type"].as_str(),
                Some("interval" | "once" | "cron" | "webhook" | "event")
            )
    }) {
        return Err("unsupported trigger type");
    }

    let mut payload = json!({
        "botId": bot_id,
        "id": routine_id,
        "name": name,
        "instruction": instruction,
        "triggers": triggers,
        "enabled": enabled,
        "timeoutSeconds": timeout_seconds,
    });
    if capabilities.routine_folder {
        let folder_value = folder.unwrap_or_default();
        payload["folder"] = if folder_value.trim().is_empty() {
            Value::Null
        } else if std::path::Path::new(folder_value).is_absolute() {
            json!(folder_value)
        } else {
            return Err("Routine folder must be an absolute path");
        };
    }
    Ok(payload)
}

/// A retry request is valid only for a Host-provided retryable run identity.
pub fn retry_payload(capabilities: RoutineCapabilities, bot_id: &str, run_id: &str) -> Option<Value> {
    (capabilities.online && !bot_id.trim().is_empty() && !run_id.trim().is_empty())
        .then(|| json!({"botId": bot_id, "runId": run_id}))
}

/// An immediate run request for an existing Routine.
pub fn run_payload(capabilities: RoutineCapabilities, bot_id: &str, routine_id: &str) -> Option<Value> {
    (capabilities.online && !bot_id.trim().is_empty() && !routine_id.trim().is_empty())
        .then(|| json!({"botId": bot_id, "id": routine_id}))
}

/// Request the webhook address/key from the Host.  The key is returned by the
/// Host response only; this helper never accepts or logs a key itself.
pub fn webhook_payload(
    capabilities: RoutineCapabilities,
    bot_id: &str,
    routine_id: &str,
    triggers: &[Value],
    rotate: bool,
) -> Option<Value> {
    (capabilities.may_read_webhook(routine_id, triggers)
        && !bot_id.trim().is_empty())
        .then(|| json!({"botId": bot_id, "id": routine_id, "rotate": rotate}))
}

/// A redacted projection safe for status text/logs.  The actual URL/key must
/// stay in the in-memory response used by the explicit copy/reveal controls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebhookStatus {
    pub available: bool,
    pub connected: bool,
    pub needs_account: bool,
    pub has_public_url: bool,
    pub has_local_url: bool,
    pub has_key: bool,
    pub error: Option<String>,
}

pub fn webhook_status(response: Result<&Value, &str>) -> WebhookStatus {
    match response {
        Err(error) => WebhookStatus {
            error: Some(error.to_owned()),
            ..WebhookStatus::default()
        },
        Ok(value) => WebhookStatus {
            available: true,
            connected: value["connected"] == true,
            needs_account: value["needsAccount"] == true,
            has_public_url: value["url"].as_str().is_some_and(|url| !url.is_empty()),
            has_local_url: value["localUrl"].as_str().is_some_and(|url| !url.is_empty()),
            has_key: value["key"].as_str().is_some_and(|key| !key.is_empty()),
            error: None,
        },
    }
}

/// Host run information projected for a row.  An absent run/error is kept
/// absent instead of being turned into a synthetic success message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunStatus {
    pub state: String,
    pub detail: Option<String>,
    pub retryable: bool,
    pub retry_at: Option<i64>,
}

pub fn run_status(value: &Value) -> RunStatus {
    let state = value["status"].as_str().unwrap_or("unknown").to_owned();
    let detail = value["detail"]
        .as_str()
        .or_else(|| value["lastError"].as_str())
        .map(str::to_owned);
    RunStatus {
        retryable: value["retryable"] == true,
        retry_at: value["notBefore"].as_i64().or_else(|| value["retryAt"].as_i64()),
        state,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capabilities() -> RoutineCapabilities {
        RoutineCapabilities { online: true, routine_folder: true }
    }

    fn cron() -> Value {
        json!([{"type":"cron","expression":"0 9 * * 1-5","timeZone":"Asia/Shanghai"}])
    }

    #[test]
    fn create_payload_keeps_folder_and_protocol_fields() {
        let payload = save_payload(
            capabilities(),
            "bot-a",
            None,
            "Daily",
            "Review queue",
            cron(),
            true,
            3600,
            Some("/work/project"),
        )
        .unwrap();
        assert_eq!(payload["id"], Value::Null);
        assert_eq!(payload["folder"], "/work/project");
        assert_eq!(payload["triggers"][0]["type"], "cron");
    }

    #[test]
    fn unsupported_folder_is_omitted_and_invalid_folder_rejected_only_when_supported() {
        let mut no_folder = capabilities();
        no_folder.routine_folder = false;
        let payload = save_payload(
            no_folder,
            "bot-a",
            Some("r"),
            "Daily",
            "Review queue",
            cron(),
            true,
            3600,
            Some("relative"),
        )
        .unwrap();
        assert!(payload.get("folder").is_none());
        assert!(save_payload(
            capabilities(),
            "bot-a",
            Some("r"),
            "Daily",
            "Review queue",
            cron(),
            true,
            3600,
            Some("relative"),
        )
        .is_err());
    }

    #[test]
    fn retry_and_webhook_require_online_identity_and_supported_trigger() {
        assert_eq!(retry_payload(capabilities(), "bot-a", "run-a").unwrap()["runId"], "run-a");
        assert!(retry_payload(RoutineCapabilities::default(), "bot-a", "run-a").is_none());
        assert!(webhook_payload(capabilities(), "bot-a", "r", &[json!({"type":"cron"})], false).is_none());
        assert_eq!(
            webhook_payload(capabilities(), "bot-a", "r", &[json!({"type":"webhook"})], false)
                .unwrap()["rotate"],
            false
        );
    }

    #[test]
    fn webhook_status_never_exposes_secret_value() {
        let status = webhook_status(Ok(&json!({
            "url":"https://example.invalid/hook",
            "localUrl":"http://127.0.0.1:1/hook",
            "key":"secret-that-must-not-be-logged",
            "connected":true
        })));
        assert!(status.available && status.has_key && status.connected);
        assert_eq!(status.error, None);
    }

    #[test]
    fn failed_run_keeps_host_detail_and_retry_state() {
        let status = run_status(&json!({
            "status":"failed",
            "detail":"rate limit",
            "retryable":true,
            "notBefore":1234
        }));
        assert_eq!(status.state, "failed");
        assert_eq!(status.detail.as_deref(), Some("rate limit"));
        assert!(status.retryable);
        assert_eq!(status.retry_at, Some(1234));
    }
}
