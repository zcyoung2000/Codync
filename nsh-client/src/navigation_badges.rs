use codync_nshm::{BotSummary, Snapshot};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dot {
    NeedsYou,
    Failed,
    Unread,
}

impl Dot {
    fn parse(raw: &Value) -> Option<Self> {
        match raw.as_str()? {
            "needsYou" => Some(Self::NeedsYou),
            "failed" => Some(Self::Failed),
            "unread" => Some(Self::Unread),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "需要处理",
            Self::Failed => "有未查看的失败",
            Self::Unread => "有未读内容",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::NeedsYou => "!",
            Self::Failed => "×",
            Self::Unread => "•",
        }
    }
}

pub fn chat_dot(bot: &BotSummary) -> Option<Dot> {
    if let Some(raw) = bot.config.get("dot") {
        return Dot::parse(raw).filter(|dot| *dot != Dot::Failed);
    }
    let waiting = bot.config["waiting"].as_i64().unwrap_or(0);
    if waiting > 0 {
        Some(Dot::NeedsYou)
    } else if bot.unread > waiting {
        Some(Dot::Unread)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub bots: Option<Dot>,
    pub threads: Option<Dot>,
    pub known_pending_threads: usize,
}

impl Marks {
    pub fn from_snapshot(snapshot: &Snapshot) -> Self {
        let bots: BTreeMap<_, _> = snapshot.bots.iter().map(|bot| (&bot.id, bot)).collect();
        let mut marks = Self::default();
        for bot in bots.values() {
            if bot.config["deleted"] == true {
                continue;
            }
            if bot.config["hidden"] != true {
                marks.bots = marks.bots.into_iter().chain(chat_dot(bot)).min();
            } else if bot.config["plain"] != true {
                continue;
            }
            let tasks: BTreeMap<_, _> = bot.config["work"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|task| Some((task["id"].as_str()?, task)))
                .collect();
            for task in tasks.values() {
                if task["origin"] != "user"
                    || !matches!(
                        task["status"].as_str(),
                        Some("waiting" | "working" | "needsYou" | "done" | "failed" | "stopped")
                    )
                {
                    continue;
                }
                let dot = Dot::parse(&task["dot"]);
                marks.threads = marks.threads.into_iter().chain(dot).min();
                if dot == Some(Dot::NeedsYou) {
                    marks.known_pending_threads += 1;
                }
            }
        }
        marks
    }

    pub fn bots_status(snapshot: &Snapshot) -> Status {
        Self::from_snapshot(snapshot).status("Bots", snapshot.online, false)
    }

    pub fn threads_status(snapshot: &Snapshot) -> Status {
        Self::from_snapshot(snapshot).status("Threads", snapshot.online, true)
    }

    fn status(self, title: &str, online: bool, threads: bool) -> Status {
        let dot = if threads { self.threads } else { self.bots };
        let mut label = title.to_owned();
        if let Some(dot) = dot {
            if threads && dot == Dot::NeedsYou {
                label.push_str(&format!(
                    " · 已知待处理 {} 个自建线程",
                    self.known_pending_threads
                ));
            } else {
                label.push_str(" · ");
                label.push_str(dot.label());
            }
            label.push_str("（当前 Bot 快照）");
        }
        if !online {
            label.push_str(" · Host 离线，已知状态尚未刷新");
        }
        Status { dot, label }
    }
}

pub struct Status {
    pub dot: Option<Dot>,
    pub label: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bot(id: &str, config: Value) -> BotSummary {
        BotSummary {
            id: id.into(),
            name: "同名 Bot".into(),
            backend: "custom".into(),
            status: config["status"].as_str().unwrap_or("idle").into(),
            activity: String::new(),
            unread: config["unread"].as_i64().unwrap_or(0),
            config,
        }
    }

    #[test]
    fn chat_wire_dot_overrides_legacy_counts_and_activity_is_not_unread() {
        for raw in [Value::Null, json!("unknown"), json!("failed")] {
            assert_eq!(
                chat_dot(&bot("a", json!({"dot":raw,"unread":9,"waiting":2}))),
                None
            );
        }
        assert_eq!(
            chat_dot(&bot("a", json!({"dot":"unread","waiting":2}))),
            Some(Dot::Unread)
        );
        assert_eq!(
            chat_dot(&bot("a", json!({"unread":9,"waiting":2}))),
            Some(Dot::NeedsYou)
        );
        assert_eq!(chat_dot(&bot("a", json!({"unread":1}))), Some(Dot::Unread));
        assert_eq!(chat_dot(&bot("a", json!({"status":"working"}))), None);
        assert_eq!(chat_dot(&bot("a", json!({"status":"needsInput"}))), None);
    }

    #[test]
    fn snapshot_marks_use_visible_identity_and_user_thread_dots_not_work_counts() {
        let snapshot = Snapshot {
            bots: vec![
                bot(
                    "hidden",
                    json!({"hidden":true,"dot":"needsYou","work":[{"id":"h","origin":"user","status":"needsYou","dot":"needsYou"}]}),
                ),
                bot("deleted", json!({"deleted":true,"dot":"needsYou"})),
                bot("a", json!({"dot":"needsYou"})),
                bot(
                    "a",
                    json!({"dot":null,"work":[
                        {"id":"repeated","origin":"user","status":"needsYou","dot":"needsYou"},
                        {"id":"repeated","origin":"user","status":"done","dot":null},
                        {"id":"same","origin":"user","status":"needsYou","dot":"needsYou"},
                        {"id":"bot-task","origin":"bot","status":"needsYou","dot":"needsYou"},
                        {"id":"legacy","status":"needsYou"},
                        {"id":"working","origin":"user","status":"working"},
                        {"origin":"user","status":"needsYou","dot":"needsYou"},
                        {"id":"future","origin":"user","status":"future","dot":"needsYou"}
                    ]}),
                ),
                bot(
                    "b",
                    json!({"dot":"unread","work":[{"id":"same","origin":"user","status":"needsYou","dot":"needsYou"}]}),
                ),
                bot(
                    "plain-box",
                    json!({"hidden":true,"plain":true,"dot":"needsYou","work":[{"id":"plain","origin":"user","status":"needsYou","dot":"needsYou"}]}),
                ),
            ],
            ..Snapshot::default()
        };
        assert_eq!(
            Marks::from_snapshot(&snapshot),
            Marks {
                bots: Some(Dot::Unread),
                threads: Some(Dot::NeedsYou),
                known_pending_threads: 3
            }
        );
        assert!(
            Marks::threads_status(&snapshot)
                .label
                .contains("已知待处理 3 个自建线程")
        );
    }

    #[test]
    fn read_and_attention_snapshots_clear_marks_without_reusing_paged_cards() {
        let mut snapshot = Snapshot {
            online: true,
            selected_bot: Some("other".into()),
            bots: vec![bot(
                "a",
                json!({"dot":"needsYou","work":[{"id":"x","origin":"user","status":"needsYou","dot":"needsYou"}]}),
            )],
            ..Snapshot::default()
        };
        snapshot.page_data.insert("threads".into(), json!({"threads":[{"botId":"a","id":"x","origin":"user","status":"needsYou","dot":"needsYou"}],"more":true}).to_string());
        assert_eq!(Marks::from_snapshot(&snapshot).bots, Some(Dot::NeedsYou));
        snapshot.bots[0] = bot(
            "a",
            json!({"dot":null,"unread":4,"work":[{"id":"x","origin":"user","status":"done","dot":"unread"}]}),
        );
        assert_eq!(
            Marks::from_snapshot(&snapshot),
            Marks {
                bots: None,
                threads: Some(Dot::Unread),
                known_pending_threads: 0
            }
        );
        snapshot.bots[0] = bot("a", json!({"dot":null,"work":[]}));
        assert_eq!(Marks::from_snapshot(&snapshot), Marks::default());
        assert_eq!(snapshot.selected_bot.as_deref(), Some("other"));
        snapshot.bots.clear();
        assert_eq!(Marks::from_snapshot(&snapshot), Marks::default());
    }

    #[test]
    fn priority_and_accessible_offline_status_follow_the_current_snapshot() {
        let mut snapshot = Snapshot {
            bots: vec![bot(
                "a",
                json!({"work":[
                    {"id":"unread","origin":"user","status":"done","dot":"unread"},
                    {"id":"failure","origin":"user","status":"failed","dot":"failed"}
                ]}),
            )],
            ..Snapshot::default()
        };
        assert_eq!(Marks::from_snapshot(&snapshot).threads, Some(Dot::Failed));
        let status = Marks::threads_status(&snapshot);
        assert!(status.label.contains("有未查看的失败"));
        assert!(status.label.contains("Host 离线"));
        snapshot.online = true;
        assert!(!Marks::threads_status(&snapshot).label.contains("离线"));
        snapshot.bots[0].config["work"][1]["dot"] = Value::Null;
        assert_eq!(Marks::from_snapshot(&snapshot).threads, Some(Dot::Unread));
        snapshot.bots[0].config["work"][0]["dot"] = Value::Null;
        assert_eq!(Marks::from_snapshot(&snapshot).threads, None);
    }
}
