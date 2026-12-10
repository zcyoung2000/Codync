use super::{Client, Command, Config, Message, Runtime, Snapshot, json, read_token};
use serde_json::Value;
use std::{
    io::Read as _,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

pub const CHUNK: usize = 384 * 1024;
pub const MAX_FILE: usize = 20 * 1024 * 1024;
const MAX_RESPONSE: usize = 4 * CHUNK / 3 + 4096;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SharedFile {
    pub id: String,
    pub name: String,
    pub size: usize,
    pub sha256: String,
}

impl SharedFile {
    pub fn parse(value: &Value) -> Option<Self> {
        let id = value["id"].as_str()?;
        uuid::Uuid::parse_str(id).ok()?;
        let name = value["name"].as_str()?;
        let size = usize::try_from(value["size"].as_u64()?).ok()?;
        let digest = value["sha256"].as_str()?;
        if name.is_empty()
            || name.len() > 200
            || matches!(name, "." | "..")
            || name.contains(['/', '\\', ':'])
            || name.chars().any(char::is_control)
            || size > MAX_FILE
            || digest.len() != 64
            || !digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return None;
        }
        Some(Self {
            id: id.into(),
            name: name.into(),
            size,
            sha256: digest.into(),
        })
    }

    pub fn key(&self, entry: &str) -> String {
        format!("shared:{entry}:{}", self.id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Target {
    owner_bot: String,
    entry_id: String,
    generation: u64,
    file: SharedFile,
}

fn identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn files(message: &Message) -> Vec<SharedFile> {
    if message.kind != "agent"
        || message.data["final"] != true
        || message.data["removed"] == true
        || message.data["author"] != message.bot_id
        || !identity(&message.bot_id)
        || !identity(&message.id)
    {
        return Vec::new();
    }
    let Some(rows) = message.data["files"]
        .as_array()
        .filter(|rows| rows.len() <= 32)
    else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(SharedFile::parse)
        .filter(|file| rows.iter().filter(|row| row["id"] == file.id).count() == 1)
        .collect()
}

impl Target {
    pub fn resolve(snapshot: &Snapshot, entry: &str, file: &str) -> Option<Self> {
        if !snapshot.online || snapshot.selected_thread.is_some() {
            return None;
        }
        let message = snapshot
            .messages
            .iter()
            .find(|message| message.id == entry)?;
        if snapshot.selected_bot.as_deref() != Some(&message.bot_id)
            || !snapshot.bots.iter().any(|bot| bot.id == message.bot_id)
        {
            return None;
        }
        Some(Self {
            owner_bot: message.bot_id.clone(),
            entry_id: entry.into(),
            generation: snapshot.history_request_generation,
            file: files(message).into_iter().find(|item| item.id == file)?,
        })
    }

    pub fn current(&self, snapshot: &Snapshot) -> bool {
        Self::resolve(snapshot, &self.entry_id, &self.file.id).as_ref() == Some(self)
    }

    pub fn owner_bot(&self) -> &str {
        &self.owner_bot
    }
    pub fn entry_id(&self) -> &str {
        &self.entry_id
    }
    pub fn file(&self) -> &SharedFile {
        &self.file
    }
}

pub struct Chunk {
    pub target: Target,
    pub offset: usize,
    pub value: Value,
}

pub struct Pending(mpsc::Receiver<Result<Chunk, String>>);

impl Pending {
    pub fn poll(&self) -> Option<Result<Chunk, String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("文件读取已结束；未自动重试".into())),
        }
    }
}

pub(super) struct Request {
    target: Target,
    offset: usize,
    reply: mpsc::SyncSender<Result<Chunk, String>>,
}

impl Runtime {
    pub fn read_shared_file(&self, target: Target, offset: usize) -> Result<Pending, String> {
        if !target.current(&self.snapshot())
            || offset > target.file.size
            || (offset != 0 && !offset.is_multiple_of(CHUNK))
        {
            return Err("Agent 文件目标已变化、离线或偏移无效；未读取".into());
        }
        let (reply, receiver) = mpsc::sync_channel(1);
        self.0
            .commands
            .send(Command::ReadSharedFile(Request {
                target,
                offset,
                reply,
            }))
            .map_err(|_| "文件读取服务不可用".to_owned())?;
        Ok(Pending(receiver))
    }
}

pub(super) fn execute(config: &Config, state: &Arc<Mutex<Snapshot>>, request: Request) {
    let Some(token) = read_token(config) else {
        let _ = request
            .reply
            .send(Err("读取 Agent 文件前请先连接 Host".into()));
        return;
    };
    respond(config, state, request, &token);
}

pub(super) fn respond(
    config: &Config,
    state: &Arc<Mutex<Snapshot>>,
    request: Request,
    token: &str,
) {
    let result = (|| {
        if !request
            .target
            .current(&state.lock().expect("shared file state"))
        {
            return Err("Agent 文件目标已变化或离线；未读取".into());
        }
        let value = read_chunk(config, token, &request.target, request.offset)?;
        if !request
            .target
            .current(&state.lock().expect("shared file state"))
        {
            return Err("Agent 文件目标已变化；已丢弃迟到结果".into());
        }
        Ok(Chunk {
            target: request.target,
            offset: request.offset,
            value,
        })
    })();
    let _ = request.reply.send(result);
}

fn read_chunk(
    config: &Config,
    token: &str,
    target: &Target,
    offset: usize,
) -> Result<Value, String> {
    let endpoint = super::remote::endpoint(&config.base_url).map_err(|_| "文件读取地址无效")?;
    if !super::remote::loopback(&endpoint) {
        return Err("Agent 文件仅通过已连接的本机 Host 读取".into());
    }
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "文件读取 HTTP 初始化失败")?;
    let response = client
        .post(
            endpoint
                .join("api/readFile")
                .map_err(|_| "文件读取地址无效")?,
        )
        .bearer_auth(token)
        .json(&json!({"entryId":target.entry_id,"fileId":target.file.id,"offset":offset}))
        .send()
        .map_err(|_| "Agent 文件读取失败；请核对连接，不自动重试")?;
    if !response.status().is_success() {
        return Err(format!(
            "Agent 文件读取失败：HTTP {}",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE as u64)
    {
        return Err("Agent 文件响应超出分块预算".into());
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Agent 文件响应不完整")?;
    if bytes.len() > MAX_RESPONSE {
        return Err("Agent 文件响应超出分块预算".into());
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "Agent 文件响应格式无效")?;
    if value["size"].as_u64() != Some(target.file.size as u64)
        || value["data"]
            .as_str()
            .is_none_or(|data| data.len() > 4 * CHUNK / 3)
    {
        return Err("Agent 文件大小或分块元数据无效".into());
    }
    Ok(value)
}
