use super::{CHUNK, Content, Context, identity};
use crate::remote_transfer::Incoming;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::element::ImageSrc;
use serde_json::{Value, json};
use std::sync::Arc;

pub const MAX_IMAGE: usize = 20 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub bot: String,
    pub entry: String,
    pub upload: String,
    pub name: String,
    pub size: usize,
}

impl Target {
    pub fn from_content(context: &Context, content: &Content) -> Option<Self> {
        let Content::Attachment {
            entry,
            id,
            name,
            size,
        } = content
        else {
            return None;
        };
        let target = Self {
            bot: context.bot.clone(),
            entry: entry.clone(),
            upload: id.clone(),
            name: name.clone(),
            size: usize::try_from(*size).ok()?,
        };
        (context.thread.is_none() && target.valid()).then_some(target)
    }

    pub fn valid(&self) -> bool {
        identity(&self.bot)
            && identity(&self.entry)
            && uuid::Uuid::parse_str(&self.upload).is_ok()
            && self.size > 0
            && self.size <= MAX_IMAGE
            && self.name.len() <= 512
            && !self.name.chars().any(char::is_control)
            && self.name.rsplit_once('.').is_some_and(|(_, extension)| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp"
                )
            })
    }

    pub fn body(&self, offset: usize) -> Value {
        json!({"botId": self.bot, "uploadId": self.upload, "offset": offset})
    }
}

#[derive(Clone, PartialEq)]
pub struct Preview {
    pub target: Target,
    pub source: ImageSrc,
    pub width: usize,
    pub height: usize,
}

pub fn append(
    target: &Target,
    bytes: &mut Vec<u8>,
    offset: usize,
    value: &Value,
) -> Result<bool, String> {
    if !target.valid()
        || offset != bytes.len()
        || value["size"].as_u64() != Some(target.size as u64)
    {
        return Err("附件身份、大小或偏移不匹配；已停止".into());
    }
    let remaining = target
        .size
        .checked_sub(offset)
        .filter(|remaining| *remaining > 0)
        .ok_or("附件读取已超出声明大小")?;
    let length = remaining.min(CHUNK);
    let encoded = value["data"]
        .as_str()
        .filter(|encoded| encoded.len() == 4 * length.div_ceil(3))
        .ok_or("附件 base64 分块长度无效")?;
    let decoded = STANDARD.decode(encoded).map_err(|_| "附件 base64 无效")?;
    if decoded.len() != length {
        return Err("附件解码分块长度不匹配".into());
    }
    bytes.extend_from_slice(&decoded);
    Ok(bytes.len() == target.size)
}

pub fn preview(target: Target, bytes: Vec<u8>) -> Result<Preview, String> {
    if !target.valid() || bytes.len() != target.size {
        return Err("附件内容未完整接收；未显示图片".into());
    }
    let dimensions = imagesize::blob_size(&bytes).map_err(|_| "附件不是可识别的图片")?;
    if dimensions.width == 0 || dimensions.height == 0 {
        return Err("图片尺寸无效".into());
    }
    let incoming = Incoming {
        bytes: Arc::new(bytes),
        total: Some(target.size),
        complete: true,
        ..Incoming::new(&target.name)
    };
    let url = incoming
        .image_data_url()
        .ok_or("图片格式或像素预算不支持；未显示")?;
    Ok(Preview {
        target,
        source: ImageSrc::from(url),
        width: dimensions.width,
        height: dimensions.height,
    })
}
