//! Bounded volatile transfers. No paths/bytes are logged or silently retried.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{collections::BTreeMap, io::Read as _, sync::Arc};
pub const CHUNK: usize = 384 * 1024;
pub const MAX_FILE: usize = 20 * 1024 * 1024;
pub fn fresh_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
#[derive(Clone, PartialEq)]
pub struct Outgoing {
    pub id: String,
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
    pub confirmed: usize,
    pub complete: bool,
    pub uncertain: bool,
}
impl Outgoing {
    pub fn from_path(path: &std::path::Path) -> Result<Self, &'static str> {
        let meta = std::fs::metadata(path).map_err(|_| "无法读取所选文件")?;
        if !meta.is_file() || meta.len() > MAX_FILE as u64 {
            return Err("远程附件仅接受 20 MiB 以内普通文件");
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|_| "无法读取所选文件")?
            .take(MAX_FILE as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "无法读取所选文件")?;
        Self::new(
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("attachment"),
            bytes,
        )
    }
    pub fn new(name: &str, bytes: Vec<u8>) -> Result<Self, &'static str> {
        if bytes.len() > MAX_FILE {
            return Err("附件超过 20 MiB");
        }
        Ok(Self {
            id: fresh_id(),
            name: safe_name(name),
            bytes: Arc::new(bytes),
            confirmed: 0,
            complete: false,
            uncertain: false,
        })
    }
    pub fn chunk(&self, offset: usize) -> Option<(String, bool)> {
        if self.uncertain || offset > self.bytes.len() {
            return None;
        }
        let end = (offset + CHUNK).min(self.bytes.len());
        Some((
            STANDARD.encode(&self.bytes[offset..end]),
            end == self.bytes.len(),
        ))
    }
}
pub fn safe_name(name: &str) -> String {
    let raw = name.rsplit(['/', '\\']).next().unwrap_or("attachment");
    let mut s = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    if s.starts_with('.') {
        s = format!("attachment-{}", s.trim_start_matches('.'));
    }
    while s.len() > 180 {
        s.pop();
    }
    if s.is_empty() { "attachment".into() } else { s }
}
#[derive(Clone, PartialEq)]
pub struct Incoming {
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
    pub total: Option<usize>,
    pub expected: Option<crate::remote_conversation::SharedFile>,
    pub complete: bool,
    pub failed: bool,
}
impl Incoming {
    pub fn new(name: &str) -> Self {
        Self {
            name: safe_name(name),
            bytes: Arc::new(Vec::new()),
            total: None,
            expected: None,
            complete: false,
            failed: false,
        }
    }
    pub fn append(&mut self, offset: usize, reply: &Value) -> Result<bool, &'static str> {
        let fail = || "远程附件分块不一致或超过 20 MiB；已停止，不自动重试";
        let size = reply["size"]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(fail)?;
        let data = reply["data"].as_str().ok_or_else(fail)?;
        if self.failed
            || self.complete
            || offset != self.bytes.len()
            || size > MAX_FILE
            || self.total.is_some_and(|n| n != size)
            || self.expected.as_ref().is_some_and(|f| f.size != size)
            || data.len() > 4 * CHUNK / 3 + 8
        {
            self.failed = true;
            return Err(fail());
        }
        let bytes = STANDARD.decode(data).map_err(|_| {
            self.failed = true;
            fail()
        })?;
        if bytes.len() > CHUNK || offset + bytes.len() > size || (bytes.is_empty() && offset < size)
        {
            self.failed = true;
            return Err(fail());
        }
        if self.expected.is_some() && bytes.len() != CHUNK.min(size.saturating_sub(offset)) {
            self.failed = true;
            return Err(fail());
        }
        self.total = Some(size);
        Arc::make_mut(&mut self.bytes).extend(bytes);
        self.complete = self.bytes.len() == size;
        if self.complete
            && let Some(file) = &self.expected
        {
            use sha2::{Digest as _, Sha256};
            if format!("{:x}", Sha256::digest(self.bytes.as_slice())) != file.sha256 {
                self.failed = true;
                self.complete = false;
                self.bytes = Arc::new(Vec::new());
                return Err("Agent 文件 SHA-256 不匹配");
            }
        }
        Ok(self.complete)
    }
    pub fn image_data_url(&self) -> Option<String> {
        if !self.complete || self.failed {
            return None;
        }
        let dim = imagesize::blob_size(&self.bytes).ok()?;
        if dim.width > 12000
            || dim.height > 12000
            || dim.width.saturating_mul(dim.height) > 32_000_000
        {
            return None;
        }
        let mime = if self.bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if self.bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            "image/jpeg"
        } else if self.bytes.starts_with(b"GIF8") {
            "image/gif"
        } else if self.bytes.starts_with(b"RIFF") && self.bytes.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            return None;
        };
        Some(format!(
            "data:{mime};base64,{}",
            STANDARD.encode(self.bytes.as_slice())
        ))
    }
    pub fn text_preview(&self) -> Option<String> {
        if !self.complete || self.failed {
            return None;
        }
        let s = std::str::from_utf8(&self.bytes).ok()?;
        if s.chars().any(|c| c == '\0') {
            return None;
        }
        Some(s.chars().take(4000).collect())
    }
}
#[derive(Clone, Default, PartialEq)]
pub struct Transfers {
    pub outgoing: BTreeMap<String, Vec<Outgoing>>,
    pub incoming: BTreeMap<(String, String), Incoming>,
}
impl Transfers {
    pub fn interrupt(&mut self) {
        for files in self.outgoing.values_mut() {
            for f in files {
                if !f.complete {
                    f.uncertain = true;
                }
            }
        }
        for f in self.incoming.values_mut() {
            if !f.complete {
                f.failed = true;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn chunk_download_rejects_gaps_size_changes_and_truncation() {
        let mut d = Incoming::new("../../a.txt");
        assert_eq!(d.name, "a.txt");
        assert!(!d.append(0, &json!({"size":3,"data":"YQ=="})).unwrap());
        assert!(d.append(2, &json!({"size":3,"data":"Yg=="})).is_err());
        let mut d = Incoming::new("a");
        assert!(d.append(0, &json!({"size":1,"data":""})).is_err());
    }
    #[test]
    fn upload_is_bounded_and_never_resumes_uncertain_chunks() {
        let mut f = Outgoing::new("f", vec![7; CHUNK + 1]).unwrap();
        assert!(!f.chunk(0).unwrap().1);
        assert!(f.chunk(CHUNK).unwrap().1);
        f.uncertain = true;
        assert!(f.chunk(0).is_none());
    }
}
