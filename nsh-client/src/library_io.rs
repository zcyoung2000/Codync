use crate::library_model::images::{self, Preview, Target};
use crate::library_model::{self, Artifact, Context, Document, Item, MAX_ARTIFACT};
use codync_nshm::{Runtime, remote::host::LocalHost};
use serde_json::Value;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    List,
    Read(Artifact),
    Rename { artifact: Artifact, title: String },
    Image(Target),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub context: Context,
    pub epoch: u64,
    pub sequence: u64,
    pub operation: Operation,
}

pub enum Answer {
    List(Vec<Item>),
    Read(Document),
    Renamed(Artifact),
    Image(Preview),
}

#[derive(Debug)]
pub struct Failure {
    pub message: String,
    pub mutation_uncertain: bool,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            mutation_uncertain: false,
        }
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

pub struct Response {
    pub request: Request,
    pub result: Result<Answer, Failure>,
}

pub struct Pending {
    pub request: Request,
    cancelled: Arc<AtomicBool>,
    receiver: Mutex<mpsc::Receiver<Response>>,
}

impl PartialEq for Pending {
    fn eq(&self, other: &Self) -> bool {
        self.request == other.request
    }
}

impl Pending {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn poll(&self) -> Option<Response> {
        let receiver = self.receiver.lock().ok()?;
        match receiver.try_recv() {
            Ok(response) => Some(response),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Response {
                request: self.request.clone(),
                result: Err(Failure {
                    message: "Library 请求已结束；未自动重试。标题操作请刷新核对当前值。".into(),
                    mutation_uncertain: matches!(&self.request.operation, Operation::Rename { .. }),
                }),
            }),
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct Permit;

fn call(host: &LocalHost, method: &str, body: Value) -> Result<Value, Failure> {
    let fields: &[&str] = match method {
        "library" => &["botId"],
        "readArtifact" => &["botId", "artifactId", "offset"],
        "renameArtifact" => &["botId", "artifactId", "title"],
        "readUpload" => &["botId", "uploadId", "offset"],
        _ => return Err("Library 方法不在允许列表；未发送".into()),
    };
    let object = body.as_object().ok_or("Library 载荷不是对象")?;
    if object.len() != fields.len() || !fields.iter().all(|field| object.contains_key(*field)) {
        return Err("Library 载荷字段不在允许列表；未发送".into());
    }
    host.call(method, body)
        .map_err(|_| Failure::from("Library 本机请求失败；未自动重试"))
}

impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

pub fn submit(runtime: Runtime, request: Request) -> Result<Arc<Pending>, String> {
    if !request.context.current(&runtime.snapshot()) {
        return Err("Library 目标已切换或离线；未发送".into());
    }
    if BUSY
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err("上一次 Library 请求尚未结束；请稍后手动重试".into());
    }
    let cancelled = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::sync_channel(1);
    let pending = Arc::new(Pending {
        request: request.clone(),
        cancelled: cancelled.clone(),
        receiver: Mutex::new(receiver),
    });
    let permit = Permit;
    thread::Builder::new()
        .name("nsh-library".into())
        .spawn(move || {
            let _permit = permit;
            let result = execute(&runtime, &request, &cancelled);
            if !cancelled.load(Ordering::Acquire) {
                let _ = sender.send(Response { request, result });
            }
        })
        .map_err(|_| "无法启动 Library 请求；未发送".to_owned())?;
    Ok(pending)
}

fn current(
    runtime: &Runtime,
    request: &Request,
    cancelled: &AtomicBool,
    started: Instant,
) -> Result<(), Failure> {
    if cancelled.load(Ordering::Acquire) || !request.context.current(&runtime.snapshot()) {
        return Err("Library 目标已变化；已丢弃迟到结果".into());
    }
    if started.elapsed() > Duration::from_secs(60) {
        return Err("Library 读取达到总时间预算；未自动重试".into());
    }
    Ok(())
}

fn execute(
    runtime: &Runtime,
    request: &Request,
    cancelled: &AtomicBool,
) -> Result<Answer, Failure> {
    let started = Instant::now();
    current(runtime, request, cancelled, started)?;
    let host = LocalHost::from_env()
        .map_err(|_| Failure::from("无法连接已配置的本机 Host；请检查连接"))?;
    match &request.operation {
        Operation::List => {
            let value = call(
                &host,
                "library",
                serde_json::json!({"botId": request.context.bot}),
            )
            .map_err(|_| Failure::from("Library 读取失败；请核对 Host 版本与连接，不自动重试"))?;
            current(runtime, request, cancelled, started)?;
            Ok(Answer::List(library_model::parse_list(
                &value,
                &request.context.bot,
            )?))
        }
        Operation::Read(artifact) => {
            if artifact.bot != request.context.bot || artifact.size > MAX_ARTIFACT {
                return Err("Artifact 目标或大小无效；未读取".into());
            }
            let mut bytes = Vec::with_capacity(artifact.size);
            loop {
                current(runtime, request, cancelled, started)?;
                let value = call(&host, "readArtifact", artifact.read_body(bytes.len()))
                    .map_err(|_| Failure::from("Artifact 读取失败；未自动重试"))?;
                current(runtime, request, cancelled, started)?;
                if library_model::append_chunk(artifact, &mut bytes, &value)? {
                    return Ok(Answer::Read(Document {
                        artifact: artifact.clone(),
                        bytes: Arc::new(bytes),
                    }));
                }
            }
        }
        Operation::Rename { artifact, title } => {
            if artifact.bot != request.context.bot {
                return Err("Artifact 所属 Bot 不匹配；未发送".into());
            }
            let body = artifact.rename_body(title)?;
            let before = call(&host, "readArtifact", artifact.read_body(0))
                .map_err(|_| Failure::from("修改标题前无法核对 Artifact 当前版本；未发送"))?;
            let observed = Artifact::parse(&before["artifact"], &request.context.bot)?;
            if &observed != artifact {
                return Err("Artifact 已变化；请刷新后重新编辑标题".into());
            }
            current(runtime, request, cancelled, started)?;
            let result = call(&host, "renameArtifact", body).map_err(|_| Failure {
                message: "标题修改结果未确认；请刷新核对当前值，未自动重发".into(),
                mutation_uncertain: true,
            })?;
            current(runtime, request, cancelled, started).map_err(|failure| Failure {
                message: failure.message,
                mutation_uncertain: true,
            })?;
            let renamed =
                Artifact::parse(&result["artifact"], &request.context.bot).map_err(|message| {
                    Failure {
                        message,
                        mutation_uncertain: true,
                    }
                })?;
            if !renamed.same_content(artifact)
                || renamed.title != title.trim()
                || renamed.revision < artifact.revision
            {
                return Err(Failure {
                    message: "标题响应身份、内容版本或标题不匹配；请刷新核对，未认作成功".into(),
                    mutation_uncertain: true,
                });
            }
            Ok(Answer::Renamed(renamed))
        }
        Operation::Image(target) => {
            if !target.valid()
                || target.bot != request.context.bot
                || request.context.thread.is_some()
            {
                return Err("附件目标无效或不属于当前 Bot；未读取".into());
            }
            let value = call(&host, "library", serde_json::json!({"botId": target.bot}))?;
            current(runtime, request, cancelled, started)?;
            let items = library_model::parse_list(&value, &target.bot)?;
            if !items.iter().any(|item| {
                Target::from_content(&request.context, &item.content).as_ref() == Some(target)
            }) {
                return Err("附件来源 entry/upload 元数据已变化；未读取".into());
            }
            let mut bytes = Vec::with_capacity(target.size);
            loop {
                current(runtime, request, cancelled, started)?;
                let offset = bytes.len();
                let value = call(&host, "readUpload", target.body(offset))?;
                current(runtime, request, cancelled, started)?;
                if images::append(target, &mut bytes, offset, &value)? {
                    let preview = images::preview(target.clone(), bytes)?;
                    current(runtime, request, cancelled, started)?;
                    return Ok(Answer::Image(preview));
                }
            }
        }
    }
}
