//! Bounded, identity-bound `routineWebhook` requests.
//!
//! Webhook credentials are intentionally kept out of the generic API receipt
//! and page cache. The bounded slot is shared by the client `Pending` handle
//! and worker: leaving the Routine page drops the secret receiver, while the
//! worker keeps its permit until the bounded request completes or times out.

use crate::{ApiActionOutcome, Config, is_loopback_url, read_token};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::io::Read as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

pub const MAX_PENDING: usize = 4;
pub const MAX_UNCERTAIN_ROTATIONS: usize = 128;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub request_id: u64,
    pub selection_generation: u64,
    pub bot_id: String,
    pub routine_id: String,
    pub rotate: bool,
}

pub(crate) fn eligible(snapshot: &crate::Snapshot, request: &Request) -> bool {
    if !snapshot.online
        || snapshot.selected_bot.as_deref() != Some(request.bot_id.as_str())
        || snapshot.history_request_generation != request.selection_generation
        || !snapshot.bots.iter().any(|bot| bot.id == request.bot_id)
    {
        return false;
    }
    if request.rotate
        && snapshot
            .routine_webhook_rotation_uncertain
            .contains(&(request.bot_id.clone(), request.routine_id.clone()))
    {
        return false;
    }
    snapshot
        .page_data
        .get("routines")
        .and_then(|page| serde_json::from_str::<Value>(page).ok())
        .and_then(|value| value["routines"].as_array().cloned())
        .is_some_and(|routines| {
            routines.iter().any(|routine| {
                routine["botId"].as_str() == Some(request.bot_id.as_str())
                    && routine["id"].as_str() == Some(request.routine_id.as_str())
                    && routine["triggers"].as_array().is_some_and(|triggers| {
                        triggers.iter().any(|trigger| {
                            matches!(trigger["type"].as_str(), Some("webhook" | "event"))
                        })
                    })
            })
        })
}

impl Request {
    pub fn body(&self) -> Value {
        json!({"botId": self.bot_id, "id": self.routine_id, "rotate": self.rotate})
    }
}

#[derive(Clone, PartialEq)]
pub struct Reply {
    pub request: Request,
    pub outcome: ApiActionOutcome,
    pub answer: Result<Value, String>,
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Reply")
            .field("request", &self.request)
            .field("outcome", &self.outcome)
            .field("answer", &"[redacted]")
            .finish()
    }
}

#[derive(Debug)]
pub struct Slot {
    permits: Arc<AtomicUsize>,
}

impl Slot {
    pub(crate) fn new(permits: Arc<AtomicUsize>) -> Arc<Self> {
        Arc::new(Self { permits })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.permits.fetch_sub(1, Ordering::AcqRel);
    }
}

pub struct Pending {
    request: Request,
    receiver: mpsc::Receiver<Reply>,
    _slot: Arc<Slot>,
}

impl Pending {
    pub(crate) fn new(request: Request, receiver: mpsc::Receiver<Reply>, slot: Arc<Slot>) -> Self {
        Self {
            request,
            receiver,
            _slot: slot,
        }
    }

    pub fn request(&self) -> &Request {
        &self.request
    }

    pub fn poll(&mut self) -> Option<Reply> {
        match self.receiver.try_recv() {
            Ok(reply) => Some(reply),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Reply {
                request: self.request.clone(),
                outcome: ApiActionOutcome::Unknown,
                answer: Err("routineWebhook 执行器已结束；未自动重试。".into()),
            }),
        }
    }

    pub fn wait(self) -> Reply {
        match self.receiver.recv_timeout(Duration::from_secs(65)) {
            Ok(reply) => reply,
            Err(mpsc::RecvTimeoutError::Disconnected) => Reply {
                request: self.request,
                outcome: ApiActionOutcome::Unknown,
                answer: Err("routineWebhook worker ended; no retry".into()),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => Reply {
                request: self.request,
                outcome: ApiActionOutcome::Unknown,
                answer: Err("routineWebhook exceeded its bounded wait; no retry".into()),
            },
        }
    }
}

pub(crate) fn reserve(permits: &Arc<AtomicUsize>) -> Result<(), String> {
    permits
        .try_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            (current < MAX_PENDING).then_some(current + 1)
        })
        .map(|_| ())
        .map_err(|_| "Webhook 凭据读取过多，请先确认已有结果。".into())
}

pub(crate) fn execute(config: &Config, request: Request) -> Reply {
    let result = (|| {
        if request.bot_id.trim().is_empty() || request.routine_id.trim().is_empty() {
            return Err((
                ApiActionOutcome::Rejected,
                "Webhook 请求缺少 Bot 或 Routine 身份。".into(),
            ));
        }
        let token = read_token(config).ok_or((
            ApiActionOutcome::NotSent,
            "无法读取本机 Host Token。".into(),
        ))?;
        if !is_loopback_url(&config.base_url) {
            return Err((
                ApiActionOutcome::NotSent,
                "Host API 仅允许本机 loopback 连接。".into(),
            ));
        }
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|error| {
                (
                    ApiActionOutcome::NotSent,
                    format!("初始化 Webhook 客户端失败：{error}"),
                )
            })?;
        call_bounded(&client, config, &token, request.body())
    })();
    match result {
        Ok(answer) => Reply {
            request,
            outcome: ApiActionOutcome::Succeeded,
            answer: Ok(answer),
        },
        Err((outcome, message)) => Reply {
            request,
            outcome,
            answer: Err(message),
        },
    }
}

fn call_bounded(
    client: &Client,
    config: &Config,
    token: &str,
    body: Value,
) -> Result<Value, (ApiActionOutcome, String)> {
    let response = client
        .post(format!("{}/api/routineWebhook", config.base_url))
        .bearer_auth(token)
        .json(&body)
        .send()
        .map_err(|error| {
            (
                ApiActionOutcome::Unknown,
                format!("Webhook Host 请求失败：{error}"),
            )
        })?;
    let status = response.status();
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            (
                ApiActionOutcome::Unknown,
                format!("Webhook Host 响应读取失败：{error}"),
            )
        })?;
    response_value(status, &bytes)
}

fn response_value(
    status: reqwest::StatusCode,
    bytes: &[u8],
) -> Result<Value, (ApiActionOutcome, String)> {
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err((
            ApiActionOutcome::Unknown,
            "Webhook Host 响应超过 1 MiB 上限；未解析或展示凭据。".into(),
        ));
    }
    let value = if bytes.is_empty() {
        Value::Object(Default::default())
    } else {
        serde_json::from_slice(bytes).map_err(|_| {
            (
                ApiActionOutcome::Unknown,
                "Webhook Host 返回了无法解析的 JSON；未展示凭据。".into(),
            )
        })?
    };
    if status.is_success() {
        let complete = value["key"].as_str().is_some_and(|key| !key.is_empty())
            && value["localUrl"]
                .as_str()
                .is_some_and(|url| !url.is_empty())
            && value.get("url").is_some_and(|url| {
                url.is_null() || url.as_str().is_some_and(|url| !url.is_empty())
            })
            && value["needsAccount"].is_boolean()
            && value["connected"].is_boolean();
        if complete {
            Ok(value)
        } else {
            Err((
                ApiActionOutcome::Unknown,
                "Host 返回成功状态但 Webhook 凭据字段不完整；未显示或记录为成功。".into(),
            ))
        }
    } else {
        let outcome = if status.is_client_error() {
            ApiActionOutcome::Rejected
        } else {
            ApiActionOutcome::Unknown
        };
        Err((
            outcome,
            format!("Host 未提供 Webhook 凭据（HTTP {status}）；未展示响应正文。"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Request {
        Request {
            request_id: 42,
            selection_generation: 9,
            bot_id: "bot-a".into(),
            routine_id: "hook".into(),
            rotate: false,
        }
    }

    #[test]
    fn wire_body_contains_only_official_fields_and_request_identity_is_local() {
        let request = request();
        assert_eq!(
            request.body(),
            json!({"botId":"bot-a","id":"hook","rotate":false})
        );
        assert!(request.body().get("requestId").is_none());
        assert!(request.body().get("selectionGeneration").is_none());
    }

    #[test]
    fn capacity_is_bounded_and_released_when_slots_are_dropped() {
        let permits = Arc::new(AtomicUsize::new(0));
        let slots = (0..MAX_PENDING)
            .map(|_| {
                reserve(&permits).unwrap();
                Slot::new(Arc::clone(&permits))
            })
            .collect::<Vec<_>>();
        assert_eq!(permits.load(Ordering::Acquire), MAX_PENDING);
        assert!(reserve(&permits).is_err());
        drop(slots);
        assert_eq!(permits.load(Ordering::Acquire), 0);
    }

    #[test]
    fn only_current_saved_webhook_or_event_routine_is_eligible() {
        let mut snapshot = crate::Snapshot {
            online: true,
            selected_bot: Some("bot-a".into()),
            history_request_generation: 9,
            ..crate::Snapshot::default()
        };
        snapshot.bots.push(crate::BotSummary {
            id: "bot-a".into(),
            name: "A".into(),
            backend: "agent".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: Value::Object(Default::default()),
        });
        snapshot.page_data.insert(
            "routines".into(),
            json!({"routines":[
                {"botId":"bot-a","id":"hook","triggers":[{"type":"webhook"}]},
                {"botId":"bot-a","id":"cron","triggers":[{"type":"cron"}]}
            ]})
            .to_string(),
        );
        let mut request = request();
        request.selection_generation = 9;
        assert!(eligible(&snapshot, &request));
        request.routine_id = "cron".into();
        assert!(!eligible(&snapshot, &request));
        request.routine_id = "hook".into();
        request.bot_id = "bot-b".into();
        assert!(!eligible(&snapshot, &request));
    }

    #[test]
    fn failed_or_non_json_http_responses_never_become_credentials() {
        assert_eq!(
            response_value(reqwest::StatusCode::UNAUTHORIZED, br#"{"error":"denied"}"#)
                .unwrap_err()
                .0,
            ApiActionOutcome::Rejected
        );
        assert!(response_value(reqwest::StatusCode::OK, b"not json").is_err());
        assert_eq!(
            response_value(reqwest::StatusCode::OK, br#"{"connected":true}"#)
                .unwrap_err()
                .0,
            ApiActionOutcome::Unknown
        );
    }

    #[test]
    fn response_limit_is_checked_before_json_parse() {
        assert_eq!(
            response_value(reqwest::StatusCode::OK, &vec![b' '; MAX_RESPONSE_BYTES + 1],)
                .unwrap_err()
                .0,
            ApiActionOutcome::Unknown
        );
    }

    #[test]
    fn a_slot_is_reusable_after_last_request_owner_is_dropped() {
        let permits = Arc::new(AtomicUsize::new(0));
        reserve(&permits).unwrap();
        let slot = Slot::new(Arc::clone(&permits));
        let worker = Arc::clone(&slot);
        drop(slot);
        assert_eq!(permits.load(Ordering::Acquire), 1);
        drop(worker);
        assert_eq!(permits.load(Ordering::Acquire), 0);
        reserve(&permits).unwrap();
    }

    #[test]
    fn raw_answer_remains_bound_to_the_original_request() {
        let request = request();
        let reply = Reply {
            request: request.clone(),
            outcome: ApiActionOutcome::Succeeded,
            answer: Ok(
                json!({"url":"https://example.invalid/hook","localUrl":"http://127.0.0.1/hook","key":"fixture-value"}),
            ),
        };
        assert_eq!(reply.request, request);
        assert_eq!(reply.answer.as_ref().unwrap()["key"], "fixture-value");
        assert_eq!(reply.outcome, ApiActionOutcome::Succeeded);
    }
}
