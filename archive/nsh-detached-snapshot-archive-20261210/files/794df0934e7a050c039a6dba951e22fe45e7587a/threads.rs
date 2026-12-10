use codync_nshm::{BotSummary, Snapshot};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadRow {
    pub bot_id: String,
    pub bot_name: String,
    pub task_id: String,
    pub thread_id: Option<String>,
    pub title: String,
    pub status: String,
    pub activity: String,
    pub result: String,
    pub folder: String,
    created_at: i64,
    started_at: Option<i64>,
    ended_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Newest,
    Active,
    Status,
    StatusActive,
}

impl Sort {
    pub const OPTIONS: [(&'static str, &'static str, Self); 4] = [
        ("newest", "最新创建", Self::Newest),
        ("active", "最近活动", Self::Active),
        ("status", "状态 · 最新创建", Self::Status),
        ("status-active", "状态 · 最近活动", Self::StatusActive),
    ];

    pub fn label(self) -> &'static str {
        Self::OPTIONS
            .iter()
            .find(|option| option.2 == self)
            .map(|option| option.1)
            .unwrap_or("最新创建")
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Controls {
    pub bot_id: Option<String>,
    pub query: String,
    pub sort: Sort,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateThread {
    pub bot_id: String,
    pub text: String,
}

pub fn eligible_bots(bots: &[BotSummary]) -> Vec<&BotSummary> {
    bots.iter()
        .filter(|bot| {
            !bot.id.is_empty()
                && bot.config["kind"] != "group"
                && bot.config["plain"] != true
                && bot.config["threadOf"].is_null()
                && !bot.id.starts_with("thread-")
                && !bot.id.starts_with("task-")
        })
        .collect()
}

impl Controls {
    pub fn choose_bot(&mut self, id: &str, bots: &[BotSummary]) -> Result<(), &'static str> {
        if !eligible_bots(bots).iter().any(|bot| bot.id == id) {
            return Err("此 Bot 不可用于创建线程，请重新选择。");
        }
        self.bot_id = Some(id.to_owned());
        Ok(())
    }

    pub fn creation(&self, snapshot: &Snapshot, text: &str) -> Result<CreateThread, &'static str> {
        if !snapshot.online {
            return Err("Host 未连接；连接后才能创建线程。");
        }
        let hello = snapshot
            .page_data
            .get("hello")
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
        let Some(hello) = hello else {
            return Err("Host 线程能力尚未就绪；重连后可重新打开工作线程页刷新。");
        };
        if hello["startThread"] != true {
            return Err("当前 Host 未提供创建线程能力，请连接支持此功能的 Host。");
        }
        let bots = eligible_bots(&snapshot.bots);
        if bots.is_empty() {
            return Err("没有可用 Bot；请先创建普通 Bot，群聊不能作为新线程目标。");
        }
        let Some(bot) = bots
            .into_iter()
            .find(|bot| Some(&bot.id) == self.bot_id.as_ref())
        else {
            return Err("请为新线程明确选择一个可用 Bot。");
        };
        let text = text.trim();
        if text.is_empty() {
            return Err("请先描述要在线程中完成的工作。");
        }
        Ok(CreateThread {
            bot_id: bot.id.clone(),
            text: text.to_owned(),
        })
    }

    pub fn submit(
        &self,
        snapshot: &Snapshot,
        text: &str,
        dispatch: impl FnOnce(CreateThread),
    ) -> Result<(), &'static str> {
        dispatch(self.creation(snapshot, text)?);
        Ok(())
    }

    pub fn rows(&self, bots: &[BotSummary], older_raw: &str) -> Vec<ThreadRow> {
        let mut rows = thread_rows(bots, older_raw);
        let terms: Vec<_> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        rows.retain(|row| {
            let fields = [
                &row.title,
                &row.bot_name,
                &row.folder,
                &row.activity,
                &row.result,
            ];
            let fields: Vec<_> = fields.iter().map(|field| field.to_lowercase()).collect();
            terms
                .iter()
                .all(|term| fields.iter().any(|field| field.contains(term)))
        });
        let time = |row: &ThreadRow| {
            if matches!(self.sort, Sort::Active | Sort::StatusActive) {
                row.ended_at.or(row.started_at).unwrap_or(row.created_at)
            } else {
                row.created_at
            }
        };
        let rank = |row: &ThreadRow| {
            if row.status == "needsYou" {
                0
            } else if matches!(self.sort, Sort::Status | Sort::StatusActive) {
                match row.status.as_str() {
                    "working" => 1,
                    "waiting" => 2,
                    _ => 3,
                }
            } else {
                1
            }
        };
        rows.sort_by(|left, right| {
            rank(left)
                .cmp(&rank(right))
                .then_with(|| time(right).cmp(&time(left)))
                .then_with(|| left.bot_id.cmp(&right.bot_id))
                .then_with(|| left.task_id.cmp(&right.task_id))
        });
        rows
    }
}

fn thread_rows(bots: &[BotSummary], older_raw: &str) -> Vec<ThreadRow> {
    let from_value = |bot_id: &str, task: &Value| {
        Some(ThreadRow {
            bot_id: bot_id.to_owned(),
            bot_name: bots
                .iter()
                .find(|bot| bot.id == bot_id)
                .map(|bot| bot.name.clone())
                .unwrap_or_else(|| bot_id.to_owned()),
            task_id: task["id"].as_str()?.to_owned(),
            thread_id: task["thread"].as_str().map(str::to_owned),
            title: task["title"].as_str().unwrap_or("未命名工作").to_owned(),
            status: task["status"].as_str().unwrap_or("unknown").to_owned(),
            activity: task["activity"].as_str().unwrap_or_default().to_owned(),
            result: task["result"].as_str().unwrap_or_default().to_owned(),
            folder: task["folder"]
                .as_str()
                .or_else(|| task["worktree"]["path"].as_str())
                .unwrap_or_default()
                .to_owned(),
            created_at: task["createdAt"].as_i64().unwrap_or_default(),
            started_at: task["startedAt"].as_i64(),
            ended_at: task["endedAt"].as_i64(),
        })
    };
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for bot in bots {
        if let Some(tasks) = bot.config["work"].as_array() {
            for task in tasks {
                if let Some(row) = from_value(&bot.id, task)
                    && seen.insert((row.bot_id.clone(), row.task_id.clone()))
                {
                    rows.push(row);
                }
            }
        }
    }
    if let Ok(page) = serde_json::from_str::<Value>(older_raw)
        && let Some(tasks) = page["threads"].as_array()
    {
        for task in tasks {
            if let Some(bot_id) = task["botId"].as_str()
                && let Some(row) = from_value(bot_id, task)
                && seen.insert((row.bot_id.clone(), row.task_id.clone()))
            {
                rows.push(row);
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use codync_nshm::ThreadSelection;
    use serde_json::json;

    fn bot(id: &str, name: &str, config: Value) -> BotSummary {
        BotSummary {
            id: id.into(),
            name: name.into(),
            backend: "custom".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config,
        }
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            online: true,
            selected_bot: Some("a".into()),
            bots: vec![bot("a", "Alpha", json!({})), bot("b", "Beta", json!({}))],
            page_data: [("hello".into(), json!({"startThread":true}).to_string())].into(),
            ..Snapshot::default()
        }
    }

    #[test]
    fn submission_uses_explicit_bot_without_changing_main_selection() {
        let snapshot = snapshot();
        let mut controls = Controls::default();
        let mut requests = Vec::new();
        for id in ["b", "a"] {
            controls.choose_bot(id, &snapshot.bots).unwrap();
            controls
                .submit(&snapshot, "  work  ", |request| requests.push(request))
                .unwrap();
        }
        assert_eq!(
            requests[0],
            CreateThread {
                bot_id: "b".into(),
                text: "work".into()
            }
        );
        assert_eq!(requests[1].bot_id, "a");
        assert_eq!(snapshot.selected_bot.as_deref(), Some("a"));
    }

    #[test]
    fn invalid_offline_missing_and_removed_targets_never_dispatch() {
        let mut snapshot = snapshot();
        let mut controls = Controls::default();
        let mut dispatched = 0;
        assert!(
            controls
                .submit(&snapshot, "work", |_| dispatched += 1)
                .is_err()
        );
        controls.choose_bot("b", &snapshot.bots).unwrap();
        assert!(
            controls
                .submit(&snapshot, "  ", |_| dispatched += 1)
                .is_err()
        );
        snapshot.online = false;
        assert!(
            controls
                .submit(&snapshot, "work", |_| dispatched += 1)
                .is_err()
        );
        snapshot.online = true;
        snapshot.bots.retain(|bot| bot.id != "b");
        assert!(
            controls
                .submit(&snapshot, "work", |_| dispatched += 1)
                .is_err()
        );
        snapshot.bots.clear();
        assert!(
            controls
                .submit(&snapshot, "work", |_| dispatched += 1)
                .is_err()
        );
        assert_eq!(dispatched, 0);
    }

    #[test]
    fn capability_and_nonordinary_bots_are_not_silently_substituted() {
        let mut snapshot = snapshot();
        snapshot.bots.extend([
            bot("group", "Group", json!({"kind":"group"})),
            bot("plain", "No bot", json!({"plain":true})),
            bot("thread-room-test", "Reply", json!({"threadOf":"a"})),
        ]);
        let mut controls = Controls::default();
        for id in ["group", "plain", "thread-room-test", "missing"] {
            assert!(controls.choose_bot(id, &snapshot.bots).is_err());
            assert!(controls.bot_id.is_none());
        }
        controls.choose_bot("b", &snapshot.bots).unwrap();
        snapshot.page_data.insert("hello".into(), "{}".into());
        assert!(controls.creation(&snapshot, "work").is_err());
        snapshot.page_data.clear();
        assert!(controls.creation(&snapshot, "work").is_err());
        assert_eq!(controls.bot_id.as_deref(), Some("b"));
    }

    fn list_snapshot() -> Snapshot {
        let mut snapshot = snapshot();
        snapshot.selected_thread = Some(ThreadSelection {
            bot_id: "a".into(),
            task_id: "z".into(),
            thread_id: "thread-z".into(),
        });
        snapshot.bots[0].config = json!({"work":[
            {"id":"z","thread":"thread-z","title":"修复 Login","status":"done","createdAt":10,"endedAt":80,"folder":"/projects/Mac","activity":"Review","result":"Passed"},
            {"id":"a","thread":"thread-a","title":"Build","status":"working","createdAt":20,"startedAt":30}
        ]});
        snapshot.bots[1].config = json!({"work":[
            {"id":"b","thread":"thread-b","title":"Other","status":"waiting","createdAt":20},
            {"id":"c","thread":"thread-c","title":"Question","status":"needsYou","createdAt":1}
        ]});
        snapshot
    }

    #[test]
    fn search_matches_wire_fields_and_clear_restores_without_changing_selection() {
        let snapshot = list_snapshot();
        let selected = snapshot.selected_thread.clone();
        let mut controls = Controls::default();
        let all = controls.rows(&snapshot.bots, "");
        for query in ["LOGIN", "修复", "alpha mac", "Review", "Passed"] {
            controls.query = query.into();
            let rows = controls.rows(&snapshot.bots, "");
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].task_id, "z");
        }
        controls.query = "not found".into();
        assert!(controls.rows(&snapshot.bots, "").is_empty());
        controls.query.clear();
        assert_eq!(controls.rows(&snapshot.bots, ""), all);
        assert_eq!(snapshot.selected_thread, selected);
    }

    #[test]
    fn sort_uses_host_times_status_and_deterministic_ties() {
        let snapshot = list_snapshot();
        let mut controls = Controls::default();
        let ids = |controls: &Controls| {
            controls
                .rows(&snapshot.bots, "")
                .into_iter()
                .map(|row| row.task_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&controls), ["c", "a", "b", "z"]);
        controls.sort = Sort::Active;
        assert_eq!(ids(&controls), ["c", "z", "a", "b"]);
        controls.sort = Sort::Status;
        assert_eq!(ids(&controls), ["c", "a", "b", "z"]);
        controls.sort = Sort::StatusActive;
        assert_eq!(ids(&controls), ["c", "a", "b", "z"]);
        let mut reversed = snapshot.bots.clone();
        reversed.reverse();
        assert_eq!(
            controls.rows(&snapshot.bots, ""),
            controls.rows(&reversed, "")
        );
        assert_eq!(
            snapshot.selected_thread.as_ref().unwrap().thread_id,
            "thread-z"
        );
    }

    #[test]
    fn live_rows_take_priority_over_archived_duplicates() {
        let snapshot = list_snapshot();
        let controls = Controls::default();
        let older = json!({"threads":[
            {"botId":"a","id":"z","title":"Stale","createdAt":100},
            {"botId":"b","id":"old","title":"Archived","createdAt":5}
        ]});
        let rows = controls.rows(&snapshot.bots, &older.to_string());
        assert_eq!(rows.len(), 5);
        assert_eq!(rows.iter().filter(|row| row.task_id == "z").count(), 1);
        assert_eq!(
            rows.iter().find(|row| row.task_id == "z").unwrap().title,
            "修复 Login"
        );
        assert_eq!(controls.rows(&snapshot.bots, "invalid").len(), 4);
    }
}
