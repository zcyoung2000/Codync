use super::{Artifact, identity};
use serde_json::Value;

pub const MAX_RECORDS: usize = 128;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    session: String,
    through: u64,
}

#[derive(Default)]
pub struct Changes {
    pub invalidated: bool,
    pub artifacts: Vec<Artifact>,
}

impl Cursor {
    pub fn stamp(value: &Value) -> Option<(String, u64)> {
        let session = value["session"].as_str()?;
        uuid::Uuid::parse_str(session).ok()?;
        Some((session.to_owned(), value["through"].as_u64()?))
    }

    pub fn consume(&mut self, value: &Value, bot: &str) -> Result<Changes, String> {
        let (session, through) = Self::stamp(value).ok_or("Library 事件投影身份无效")?;
        let records = value["records"]
            .as_array()
            .filter(|records| records.len() <= MAX_RECORDS)
            .ok_or("Library 事件窗口无效或超出预算")?;
        let same_session = self.session == session;
        if same_session && through < self.through {
            return Err("Library 事件游标回退；需重新同步".into());
        }
        let mut previous = None;
        let mut changes = Changes {
            invalidated: !same_session,
            ..Changes::default()
        };
        for record in records {
            let sequence = record["sequence"]
                .as_u64()
                .filter(|sequence| *sequence > 0 && *sequence <= through)
                .ok_or("Library 事件序号无效")?;
            if previous.is_some_and(|previous: u64| previous.checked_add(1) != Some(sequence)) {
                return Err("Library 事件窗口不连续".into());
            }
            previous = Some(sequence);
            let owner = record["botId"]
                .as_str()
                .filter(|owner| identity(owner))
                .ok_or("Library 事件 Bot 无效")?;
            let kind = record["kind"].as_str().ok_or("Library 事件类型缺失")?;
            if !matches!(kind, "artifact" | "files") {
                return Err("Library 事件类型不支持".into());
            }
            if same_session && sequence <= self.through || owner != bot {
                continue;
            }
            if kind == "files" {
                changes.invalidated = true;
            } else {
                let artifact = Artifact::parse(&record["artifact"], bot)?;
                if artifact.revision <= 0 {
                    return Err("Library 事件缺少产物版本".into());
                }
                changes.artifacts.push(artifact);
            }
        }
        if previous != (through > 0).then_some(through) {
            return Err("Library 事件窗口未覆盖投影游标".into());
        }
        if same_session && through > self.through {
            let first = records
                .first()
                .and_then(|record| record["sequence"].as_u64());
            if first.is_some_and(|first| first > self.through.saturating_add(1)) {
                changes.invalidated = true;
            }
        }
        self.session = session;
        self.through = through;
        Ok(changes)
    }
}
