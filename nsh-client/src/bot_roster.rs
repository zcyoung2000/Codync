use crate::navigation_badges::{Dot, chat_dot};
use codync_nshm::BotSummary;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub by_status: bool,
    folded: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Pinned,
    Section(String),
    Other,
}

impl Group {
    fn of(bot: &BotSummary) -> Self {
        if bot.config["pinned"] == true {
            Self::Pinned
        } else if let Some(name) = bot.config["section"]
            .as_str()
            .filter(|name| !name.is_empty())
        {
            Self::Section(name.into())
        } else {
            Self::Other
        }
    }

    fn key(&self) -> String {
        match self {
            Self::Pinned => json!(["local-host", "pinned"]).to_string(),
            Self::Section(name) => json!(["local-host", "section", name]).to_string(),
            Self::Other => json!(["local-host", "unsectioned"]).to_string(),
        }
    }

    fn title(&self) -> &str {
        match self {
            Self::Pinned => "已固定",
            Self::Section(name) => name,
            Self::Other => "对话",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub key: String,
    pub title: String,
    pub count: usize,
    pub folded: bool,
    pub foldable: bool,
    pub searching: bool,
    pub dot: Option<Dot>,
}

impl Heading {
    pub fn accessibility_label(&self) -> String {
        let state = if self.searching && self.foldable {
            "搜索时临时展开"
        } else if self.folded {
            "已折叠"
        } else {
            "已展开"
        };
        let dot = self.dot.map_or("", Dot::label);
        format!(
            "Bot 分区:{}，{} 个匹配 Bot，{state} {dot}",
            self.title, self.count
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub bot: BotSummary,
    pub heading: Option<Heading>,
    pub folded: bool,
}

fn number(bot: &BotSummary, key: &str, fallback: f64) -> f64 {
    bot.config[key]
        .as_f64()
        .filter(|value| value.is_finite())
        .unwrap_or(fallback)
}

fn status_rank(bot: &BotSummary) -> u8 {
    let tasks = bot.config["work"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if bot.status == "needsInput" || tasks.iter().any(|task| task["status"] == "needsYou") {
        0
    } else if bot.status == "working" {
        1
    } else if tasks
        .iter()
        .any(|task| matches!(task["status"].as_str(), Some("working" | "waiting")))
    {
        2
    } else {
        3
    }
}

pub fn sort(rows: &mut [BotSummary], by_status: bool) {
    rows.sort_by(|left, right| {
        Group::of(left)
            .cmp(&Group::of(right))
            .then_with(|| {
                if by_status {
                    status_rank(left).cmp(&status_rank(right))
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| number(left, "position", 0.0).total_cmp(&number(right, "position", 0.0)))
            .then_with(|| {
                number(right, "lastAt", number(right, "createdAt", 0.0)).total_cmp(&number(
                    left,
                    "lastAt",
                    number(left, "createdAt", 0.0),
                ))
            })
            .then_with(|| left.id.cmp(&right.id))
    });
}

impl Preferences {
    pub fn from_json(value: &Value) -> Self {
        let folded = if let Some(keys) = value["foldedBotGroups"].as_array() {
            keys.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        } else {
            value["collapsedRosterSections"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|name| !name.is_empty() && !matches!(*name, "已固定" | "对话"))
                .map(|name| Group::Section(name.into()).key())
                .collect()
        };
        Self {
            by_status: value["botsByStatus"].as_bool().unwrap_or(false),
            folded,
        }
    }

    pub fn write_json(&self, value: &mut Value) {
        value["botsByStatus"] = json!(self.by_status);
        value["foldedBotGroups"] = json!(self.folded);
    }

    pub fn rows(&self, bots: &[BotSummary], query: &str, filter: &str) -> Vec<Row> {
        let mut bots = crate::chat_ui::filtered_bots(bots, query, filter);
        if self.by_status {
            sort(&mut bots, true);
        }
        let searching = !query.trim().is_empty();
        let mut result = Vec::with_capacity(bots.len());
        let mut start = 0;
        while start < bots.len() {
            let group = Group::of(&bots[start]);
            let end = start
                + bots[start..]
                    .iter()
                    .take_while(|bot| Group::of(bot) == group)
                    .count();
            let key = group.key();
            let foldable = matches!(group, Group::Section(_));
            let folded = foldable && !searching && self.folded.contains(&key);
            let heading = Heading {
                key,
                title: group.title().into(),
                count: end - start,
                folded,
                foldable,
                searching,
                dot: bots[start..end].iter().filter_map(chat_dot).min(),
            };
            for (index, bot) in bots[start..end].iter().enumerate() {
                result.push(Row {
                    bot: bot.clone(),
                    heading: (index == 0).then(|| heading.clone()),
                    folded,
                });
            }
            start = end;
        }
        result
    }

    pub fn toggle(&mut self, bots: &[BotSummary], query: &str, filter: &str, key: &str) -> bool {
        if !query.trim().is_empty()
            || !self
                .rows(bots, query, filter)
                .iter()
                .filter_map(|row| row.heading.as_ref())
                .any(|heading| heading.key == key && heading.foldable)
        {
            return false;
        }
        if !self.folded.remove(key) {
            self.folded.insert(key.into());
        }
        true
    }

    pub fn set_order(&mut self, id: &str) -> bool {
        match id {
            "host-order" => self.by_status = false,
            "status-order" => self.by_status = true,
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
#[path = "bot_roster_tests.rs"]
mod tests;
