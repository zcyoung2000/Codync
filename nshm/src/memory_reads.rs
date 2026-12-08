//! Identity-bound, read-only Memory requests for the local Host.
//!
//! This is deliberately separate from `load_page`: that legacy path stores an
//! unscoped JSON page and may replace the requested bot with the current
//! selection.  Memory needs the request envelope to survive until the answer
//! is consumed so the UI can reject late Bot/selection results.

use serde_json::{Value, json};
use std::io::Read as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

pub const MAX_PENDING: usize = 8;
const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub request_id: u64,
    pub selection_generation: u64,
    pub bot_id: String,
    pub minimum_memory_rev: Option<u64>,
    pub target: Target,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Memory,
    File {
        shared: bool,
        file: String,
        listed_version: i64,
        listed_hash: String,
    },
}

impl Request {
    pub fn method(&self) -> &'static str {
        match &self.target {
            Target::Memory => "memory",
            Target::File { .. } => "memoryFile",
        }
    }

    /// Only the official Host fields are sent. Local request identity is never
    /// invented as a Host parameter.
    pub fn body(&self) -> Value {
        match &self.target {
            Target::Memory => json!({"botId": self.bot_id}),
            Target::File { shared, file, .. } => {
                json!({"botId": self.bot_id, "shared": shared, "file": file})
            }
        }
    }
}

#[derive(Debug)]
pub struct Reply {
    pub request: Request,
    pub answer: Result<Value, String>,
}

/// A slot remains occupied until both the UI handle and the worker finish.
/// Dropping a panel must not permit unbounded replacement threads while an
/// abandoned HTTP request is still inside its timeout budget.
pub(crate) struct Slot {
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

/// A non-blocking, one-consumer result handle. Dropping it releases the bounded
/// executor slot even if the panel is closed before the Host answers.
pub struct Pending {
    request: Request,
    receiver: mpsc::Receiver<Reply>,
    slot: Arc<Slot>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        // Keep the slot alive until this handle is gone; the worker owns the
        // other reference and releases it only after execute() returns.
        let _ = Arc::strong_count(&self.slot);
    }
}

impl Pending {
    pub(crate) fn new(request: Request, receiver: mpsc::Receiver<Reply>, slot: Arc<Slot>) -> Self {
        Self {
            request,
            receiver,
            slot,
        }
    }

    pub fn poll(&mut self) -> Option<Reply> {
        match self.receiver.try_recv() {
            Ok(reply) => Some(reply),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Reply {
                request: self.request.clone(),
                answer: Err("Memory 读取执行器已结束；未自动重试。".into()),
            }),
        }
    }
}

pub(crate) fn reserve(permits: &Arc<AtomicUsize>) -> Result<(), String> {
    permits
        .try_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            (current < MAX_PENDING).then_some(current + 1)
        })
        .map(|_| ())
        .map_err(|_| "Memory 读取过多，请等待已有读取完成。".into())
}

pub(crate) fn execute(config: &crate::Config, request: Request) -> Reply {
    let answer = (|| {
        if request.bot_id.trim().is_empty() {
            return Err("Memory 读取缺少目标 Bot。".into());
        }
        if matches!(&request.target, Target::File { file, .. } if file.trim().is_empty()) {
            return Err("Memory 文件读取缺少文件名。".into());
        }
        let token =
            crate::read_token(config).ok_or_else(|| "无法读取本机 Host Token。".to_owned())?;
        if !crate::is_loopback_url(&config.base_url) {
            return Err("Host API 仅允许本机 loopback 连接。".into());
        }
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|error| format!("初始化 Memory 读取客户端失败：{error}"))?;
        call_bounded(&client, config, &token, request.method(), request.body())
    })();
    Reply { request, answer }
}

fn call_bounded(
    client: &reqwest::blocking::Client,
    config: &crate::Config,
    token: &str,
    method: &str,
    body: Value,
) -> Result<Value, String> {
    if !crate::is_loopback_url(&config.base_url) {
        return Err("Host API 仅允许本机 loopback 连接。".into());
    }
    let response = client
        .post(format!("{}/api/{method}", config.base_url))
        .bearer_auth(token)
        .json(&body)
        .send()
        .map_err(|error| format!("Memory Host 请求失败：{error}"))?;
    let status = response.status();
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Memory Host 响应读取失败：{error}"))?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err("Memory Host 响应超过 16 MiB 上限；未解析或写入状态。".into());
    }
    let value = if bytes.is_empty() {
        Value::Object(Default::default())
    } else {
        serde_json::from_slice(&bytes)
            .map_err(|_| "Memory Host 返回了无法解析的 JSON；未写入状态。".to_owned())?
    };
    if status.is_success() {
        Ok(value)
    } else {
        let detail = value["error"]
            .as_str()
            .unwrap_or("Host API refused request");
        if status.is_client_error() {
            Err(format!("Memory Host 拒绝请求（HTTP {status}）：{detail}"))
        } else {
            Err(format!(
                "Memory Host 请求结果未知（HTTP {status}）：{detail}"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(target: Target) -> Request {
        Request {
            request_id: 7,
            selection_generation: 3,
            bot_id: "bot-a".into(),
            minimum_memory_rev: Some(12),
            target,
        }
    }

    #[test]
    fn wire_body_contains_only_official_host_fields() {
        let value = request(Target::File {
            shared: true,
            file: "notes.md".into(),
            listed_version: 4,
            listed_hash: "hash".into(),
        });
        assert_eq!(value.method(), "memoryFile");
        assert_eq!(
            value.body(),
            json!({"botId":"bot-a","shared":true,"file":"notes.md"})
        );
        assert!(value.body().get("requestId").is_none());
        assert!(value.body().get("selectionGeneration").is_none());
    }

    #[test]
    fn pending_is_nonblocking_and_releases_one_slot() {
        let permits = Arc::new(AtomicUsize::new(1));
        let (sender, receiver) = mpsc::channel();
        let slot = Slot::new(Arc::clone(&permits));
        let mut pending = Pending::new(request(Target::Memory), receiver, Arc::clone(&slot));
        assert!(pending.poll().is_none());
        sender
            .send(Reply {
                request: request(Target::Memory),
                answer: Ok(json!({"memoryRev":12})),
            })
            .unwrap();
        assert!(pending.poll().is_some());
        drop(pending);
        drop(slot);
        assert_eq!(permits.load(Ordering::Acquire), 0);
    }

    #[test]
    fn reserve_is_bounded() {
        let permits = Arc::new(AtomicUsize::new(MAX_PENDING));
        assert!(reserve(&permits).is_err());
    }
}
