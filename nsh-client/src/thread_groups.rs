use crate::threads::{Controls, ThreadRow};
use codync_nshm::Snapshot;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    #[default]
    Folder,
    Bot,
    None,
}

impl Grouping {
    pub const OPTIONS: [(&'static str, &'static str, Self); 3] = [
        ("folder", "按文件夹", Self::Folder),
        ("bot", "按 Bot", Self::Bot),
        ("none", "不分组", Self::None),
    ];

    pub fn label(self) -> &'static str {
        Self::OPTIONS
            .iter()
            .find(|option| option.2 == self)
            .expect("known thread grouping")
            .1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    NeedsYou,
    Folders,
    Routines,
    Bots,
    Recent,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "需要处理",
            Self::Folders => "文件夹",
            Self::Routines => "例行任务",
            Self::Bots => "Bots",
            Self::Recent => "最近",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::NeedsYou => "needs-you",
            Self::Folders => "folders",
            Self::Routines => "routines",
            Self::Bots => "bots",
            Self::Recent => "recent",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GroupKey(String);

impl GroupKey {
    fn new(source: &str, kind: &str, ids: &[&str]) -> Self {
        Self(json!([source, kind, ids]).to_string())
    }

    pub fn label(&self) -> String {
        format!("切换线程分组:{}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub key: GroupKey,
    pub title: String,
    pub count: usize,
    pub folded: bool,
    pub searching: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Section(Section),
    Group(Heading),
    Thread(ThreadRow),
}

impl Entry {
    pub fn key(&self) -> String {
        match self {
            Self::Section(section) => format!("section:{}", section.id()),
            Self::Group(heading) => format!("group:{}", heading.key.0),
            Self::Thread(row) => json!(["thread", row.bot_id, row.task_id]).to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub grouping: Grouping,
    folded: BTreeSet<GroupKey>,
}

impl State {
    pub fn toggle(&mut self, key: GroupKey, query: &str) {
        if query.trim().is_empty() && !self.folded.remove(&key) {
            self.folded.insert(key);
        }
    }

    pub fn entries(&self, controls: &Controls, snapshot: &Snapshot) -> Vec<Entry> {
        self.entries_in_source(controls, snapshot, "local-runtime")
    }

    fn entries_in_source(
        &self,
        controls: &Controls,
        snapshot: &Snapshot,
        source: &str,
    ) -> Vec<Entry> {
        let older = snapshot.page_data.get("threads").map_or("", String::as_str);
        let rows = controls.rows(&snapshot.bots, older);
        let mut metadata = BTreeMap::new();
        for bot in &snapshot.bots {
            if let Some(tasks) = bot.config["work"].as_array() {
                for task in tasks {
                    if let Some(id) = task["id"].as_str() {
                        metadata
                            .entry((bot.id.clone(), id.to_owned()))
                            .or_insert_with(|| task.clone());
                    }
                }
            }
        }
        if let Ok(page) = serde_json::from_str::<Value>(older)
            && let Some(tasks) = page["threads"].as_array()
        {
            for task in tasks {
                if let (Some(bot), Some(id)) = (task["botId"].as_str(), task["id"].as_str()) {
                    metadata
                        .entry((bot.to_owned(), id.to_owned()))
                        .or_insert_with(|| task.clone());
                }
            }
        }
        let mut needs_you = Vec::new();
        let mut recent = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        for row in rows {
            if row.status == "needsYou" {
                needs_you.push(row);
                continue;
            }
            let task = metadata.get(&(row.bot_id.clone(), row.task_id.clone()));
            let bot = snapshot.bots.iter().find(|bot| bot.id == row.bot_id);
            let group = match self.grouping {
                Grouping::None => None,
                Grouping::Bot => {
                    let plain = bot.is_some_and(|bot| bot.config["plain"] == true);
                    Some((
                        Section::Bots,
                        if plain {
                            GroupKey::new(source, "plain", &[])
                        } else {
                            GroupKey::new(source, "bot", &[&row.bot_id])
                        },
                        if plain {
                            "无 Bot".into()
                        } else {
                            row.bot_name.clone()
                        },
                    ))
                }
                Grouping::Folder => task.and_then(|task| {
                    if task["source"]["kind"] == "routine" {
                        return task["source"]["id"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .map(|id| {
                                (
                                    Section::Routines,
                                    GroupKey::new(source, "routine", &[&row.bot_id, id]),
                                    row.title.clone(),
                                )
                            });
                    }
                    if task["ownFolder"] == true {
                        return Some((
                            Section::Folders,
                            GroupKey::new(source, "own-folder", &[]),
                            "独立文件夹".into(),
                        ));
                    }
                    let folder = task["folder"]
                        .as_str()
                        .filter(|folder| !folder.is_empty())?;
                    let worktree = task["worktree"]["branch"]
                        .as_str()
                        .is_some_and(|branch| !branch.is_empty());
                    if worktree || bot.and_then(|bot| bot.config["cwd"].as_str()) == Some(folder) {
                        return None;
                    }
                    let title = folder
                        .rsplit(['/', '\\'])
                        .find(|part| !part.is_empty())
                        .unwrap_or(folder);
                    Some((
                        Section::Folders,
                        GroupKey::new(source, "folder", &[folder]),
                        title.to_owned(),
                    ))
                }),
            };
            if let Some((section, key, title)) = group {
                if let Some(group) = groups.iter_mut().find(|group| group.key == key) {
                    group.rows.push(row);
                } else {
                    groups.push(Group {
                        section,
                        key,
                        title,
                        rows: vec![row],
                    });
                }
            } else {
                recent.push(row);
            }
        }
        if self.grouping == Grouping::Bot {
            groups.sort_by_key(|group| {
                snapshot
                    .bots
                    .iter()
                    .position(|bot| {
                        let row = &group.rows[0];
                        bot.id == row.bot_id
                            || (bot.config["plain"] == true
                                && group.key == GroupKey::new(source, "plain", &[]))
                    })
                    .unwrap_or(usize::MAX)
            });
        }
        let searching = !controls.query.trim().is_empty();
        let mut entries = Vec::new();
        append_rows(&mut entries, Section::NeedsYou, needs_you);
        for section in [Section::Folders, Section::Routines, Section::Bots] {
            let mut in_section = groups
                .iter()
                .filter(|group| group.section == section)
                .peekable();
            if in_section.peek().is_none() {
                continue;
            }
            entries.push(Entry::Section(section));
            for group in in_section {
                let folded = !searching && self.folded.contains(&group.key);
                entries.push(Entry::Group(Heading {
                    key: group.key.clone(),
                    title: group.title.clone(),
                    count: group.rows.len(),
                    folded,
                    searching,
                }));
                if !folded {
                    entries.extend(group.rows.iter().cloned().map(Entry::Thread));
                }
            }
        }
        append_rows(&mut entries, Section::Recent, recent);
        entries
    }
}

struct Group {
    section: Section,
    key: GroupKey,
    title: String,
    rows: Vec<ThreadRow>,
}

fn append_rows(entries: &mut Vec<Entry>, section: Section, rows: Vec<ThreadRow>) {
    if !rows.is_empty() {
        entries.push(Entry::Section(section));
        entries.extend(rows.into_iter().map(Entry::Thread));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thread_composer::ThreadComposer;
    use crate::threads::Sort;
    use codync_nshm::{BotSummary, ThreadSelection};
    use serde_json::json;

    fn bot(id: &str, name: &str, tasks: Value) -> BotSummary {
        BotSummary {
            id: id.into(),
            name: name.into(),
            backend: "custom".into(),
            status: "idle".into(),
            activity: String::new(),
            unread: 0,
            config: json!({"cwd":"/home/bot", "work":tasks}),
        }
    }

    fn task(id: &str, created: i64, extra: Value) -> Value {
        let mut task = json!({"id":id,"thread":format!("thread-{id}"),"title":id,"status":"done","createdAt":created});
        task.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        task
    }

    fn snapshot(bots: Vec<BotSummary>) -> Snapshot {
        Snapshot {
            bots,
            ..Snapshot::default()
        }
    }

    fn headings(entries: &[Entry]) -> Vec<Heading> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Group(heading) => Some(heading.clone()),
                _ => None,
            })
            .collect()
    }

    fn rows(entries: &[Entry]) -> Vec<ThreadRow> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Thread(row) => Some(row.clone()),
                _ => None,
            })
            .collect()
    }

    fn ids(entries: &[Entry]) -> Vec<String> {
        rows(entries).into_iter().map(|row| row.task_id).collect()
    }

    #[test]
    fn real_folder_metadata_produces_a_group_at_the_list_entry() {
        let snapshot = snapshot(vec![bot(
            "bot-a",
            "Alpha",
            json!([task("task-a", 1, json!({"folder":"/projects/app"}))]),
        )]);
        let entries = State::default().entries(&Controls::default(), &snapshot);
        assert!(
            entries.iter().any(|entry| matches!(entry, Entry::Group(_))),
            "current list flattens a real external folder instead of exposing a collapsible group"
        );
    }

    #[test]
    fn official_sections_keep_needs_you_outside_foldable_groups() {
        let snapshot = snapshot(vec![bot(
            "a",
            "Alpha",
            json!([
                task("urgent", 1, json!({"status":"needsYou","folder":"/a/app"})),
                task("folder", 6, json!({"folder":"/a/app"})),
                task("child", 5, json!({"folder":"/a/app/sub"})),
                task(
                    "own",
                    4,
                    json!({"folder":"/generated/one","ownFolder":true})
                ),
                task(
                    "routine",
                    3,
                    json!({"title":"Nightly","source":{"kind":"routine","id":"r1"},"folder":"/a/app"})
                ),
                task("cwd", 8, json!({"folder":"/home/bot"})),
                task(
                    "worktree",
                    7,
                    json!({"folder":"/trees/one","worktree":{"branch":"topic","path":"/trees/one"}})
                )
            ]),
        )]);
        let controls = Controls::default();
        let mut state = State::default();
        let entries = state.entries(&controls, &snapshot);
        let sections: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Section(section) => Some(*section),
                _ => None,
            })
            .collect();
        assert_eq!(
            sections,
            [
                Section::NeedsYou,
                Section::Folders,
                Section::Routines,
                Section::Recent
            ]
        );
        let groups = headings(&entries);
        assert_eq!(
            groups
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            ["app", "sub", "独立文件夹", "Nightly"]
        );
        assert_eq!(
            ids(&entries),
            [
                "urgent", "folder", "child", "own", "routine", "cwd", "worktree"
            ]
        );
        for group in groups {
            state.toggle(group.key, "");
        }
        assert_eq!(
            ids(&state.entries(&controls, &snapshot)),
            ["urgent", "cwd", "worktree"]
        );
    }

    #[test]
    fn same_names_and_delimiters_do_not_alias_stable_bot_or_row_keys() {
        let mut snapshot = snapshot(vec![
            bot("a/b", "Same", json!([task("c", 1, json!({}))])),
            bot("a", "Same", json!([task("b/c", 2, json!({}))])),
        ]);
        let controls = Controls::default();
        let state = State {
            grouping: Grouping::Bot,
            ..State::default()
        };
        let entries = state.entries(&controls, &snapshot);
        let groups = headings(&entries);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].title, groups[1].title);
        assert_ne!(groups[0].key, groups[1].key);
        assert_eq!(
            entries
                .iter()
                .map(Entry::key)
                .collect::<BTreeSet<_>>()
                .len(),
            entries.len()
        );
        snapshot.bots[0].name = "Renamed".into();
        snapshot.bots.reverse();
        assert_eq!(
            headings(&state.entries(&controls, &snapshot))[1].key,
            groups[0].key
        );
    }

    #[test]
    fn group_identity_is_namespaced_by_source_not_computer_display_name() {
        let snapshot = snapshot(vec![bot(
            "a",
            "Same",
            json!([task("one", 1, json!({"folder":"/projects/app"}))]),
        )]);
        let controls = Controls::default();
        let mut state = State::default();
        let first = headings(&state.entries_in_source(&controls, &snapshot, "source-a"))[0]
            .key
            .clone();
        let second = headings(&state.entries_in_source(&controls, &snapshot, "source-b"))[0]
            .key
            .clone();
        assert_ne!(first, second);
        state.toggle(first, "");
        assert!(ids(&state.entries_in_source(&controls, &snapshot, "source-a")).is_empty());
        assert_eq!(
            ids(&state.entries_in_source(&controls, &snapshot, "source-b")),
            ["one"]
        );
        assert_eq!(
            Grouping::OPTIONS.map(|option| option.0),
            ["folder", "bot", "none"]
        );
    }

    #[test]
    fn folder_paths_and_routine_ids_not_titles_define_sibling_groups() {
        let snapshot = snapshot(vec![bot(
            "a",
            "Same",
            json!([
                task("left", 9, json!({"folder":"/left/app"})),
                task("right", 8, json!({"folder":"/right/app"})),
                task(
                    "run-1",
                    7,
                    json!({"title":"Same","source":{"kind":"routine","id":"r1"}})
                ),
                task(
                    "run-2",
                    6,
                    json!({"title":"Same","source":{"kind":"routine","id":"r2"}})
                ),
                task(
                    "run-3",
                    5,
                    json!({"title":"Renamed","source":{"kind":"routine","id":"r1"}})
                ),
                task(
                    "unknown-routine",
                    4,
                    json!({"title":"Same","source":{"kind":"routine"},"folder":"/left/app"})
                ),
                task("missing", 3, json!({"title":"/not/a/folder"}))
            ]),
        )]);
        let entries = State::default().entries(&Controls::default(), &snapshot);
        let groups = headings(&entries);
        assert_eq!(groups.len(), 4);
        assert_eq!(
            groups.iter().map(|group| group.count).collect::<Vec<_>>(),
            [1, 1, 2, 1]
        );
        assert_ne!(groups[0].key, groups[1].key);
        assert_ne!(groups[2].key, groups[3].key);
        assert_eq!(
            ids(&entries),
            [
                "left",
                "right",
                "run-1",
                "run-3",
                "run-2",
                "unknown-routine",
                "missing"
            ]
        );
    }

    #[test]
    fn search_temporarily_expands_matches_without_destroying_fold_state() {
        let snapshot = snapshot(vec![bot(
            "a",
            "Alpha",
            json!([
                task("match", 2, json!({"folder":"/project"})),
                task("other", 1, json!({"folder":"/project"}))
            ]),
        )]);
        let mut controls = Controls::default();
        let mut state = State::default();
        let key = headings(&state.entries(&controls, &snapshot))[0]
            .key
            .clone();
        state.toggle(key.clone(), "");
        assert!(rows(&state.entries(&controls, &snapshot)).is_empty());
        controls.query = "match".into();
        let entries = state.entries(&controls, &snapshot);
        assert_eq!(ids(&entries), ["match"]);
        assert_eq!(headings(&entries)[0].count, 1);
        assert!(headings(&entries)[0].searching);
        state.toggle(key, &controls.query);
        controls.query = "no matches".into();
        assert!(state.entries(&controls, &snapshot).is_empty());
        controls.query.clear();
        assert!(headings(&state.entries(&controls, &snapshot))[0].folded);
        assert!(rows(&state.entries(&controls, &snapshot)).is_empty());
    }

    #[test]
    fn folds_survive_disappearing_groups_mode_switches_and_new_groups() {
        let mut snapshot = snapshot(vec![bot(
            "a",
            "Alpha",
            json!([task("old", 1, json!({"folder":"/old"}))]),
        )]);
        let controls = Controls::default();
        let mut state = State::default();
        let key = headings(&state.entries(&controls, &snapshot))[0]
            .key
            .clone();
        state.toggle(key.clone(), "");
        state.grouping = Grouping::Bot;
        assert_eq!(ids(&state.entries(&controls, &snapshot)), ["old"]);
        state.grouping = Grouping::Folder;
        snapshot.bots[0].config["work"] = json!([]);
        assert!(state.entries(&controls, &snapshot).is_empty());
        snapshot.bots[0].config["work"] = json!([
            task("old", 1, json!({"folder":"/old"})),
            task("new", 2, json!({"folder":"/new"}))
        ]);
        let entries = state.entries(&controls, &snapshot);
        assert_eq!(ids(&entries), ["new"]);
        assert!(!headings(&entries)[0].folded);
        assert!(headings(&entries)[1].folded);
        state.toggle(key, "");
        assert_eq!(ids(&state.entries(&controls, &snapshot)), ["new", "old"]);
    }

    #[test]
    fn every_existing_sort_is_preserved_within_groups_and_ungrouped() {
        let snapshot = snapshot(vec![
            bot(
                "b",
                "Beta",
                json!([
                    task("old", 1, json!({"endedAt":90})),
                    task("working", 3, json!({"status":"working","startedAt":50})),
                    task("urgent", 0, json!({"status":"needsYou"}))
                ]),
            ),
            bot(
                "a",
                "Alpha",
                json!([task("tie-b", 2, json!({})), task("tie-a", 2, json!({}))]),
            ),
        ]);
        for (_, _, sort) in Sort::OPTIONS {
            let controls = Controls {
                sort,
                ..Controls::default()
            };
            let expected = controls.rows(&snapshot.bots, "");
            let state = State {
                grouping: Grouping::None,
                ..State::default()
            };
            assert_eq!(rows(&state.entries(&controls, &snapshot)), expected);
            let state = State {
                grouping: Grouping::Bot,
                ..State::default()
            };
            let actual = rows(&state.entries(&controls, &snapshot));
            for id in ["a", "b"] {
                assert_eq!(
                    actual
                        .iter()
                        .filter(|row| row.bot_id == id)
                        .collect::<Vec<_>>(),
                    expected
                        .iter()
                        .filter(|row| row.bot_id == id)
                        .collect::<Vec<_>>()
                );
            }
            assert_eq!(
                headings(&state.entries(&controls, &snapshot))[0].title,
                "Beta"
            );
        }
    }

    #[test]
    fn active_metadata_wins_over_archive_and_orphan_rows_are_not_dropped() {
        let mut snapshot = snapshot(vec![bot(
            "a",
            "Alpha",
            json!([task("same", 3, json!({"folder":"/current"}))]),
        )]);
        snapshot.page_data.insert(
            "threads".into(),
            json!({"threads":[
                task("same", 1, json!({"botId":"a","folder":"/stale"})),
                task("archived", 2, json!({"botId":"gone","folder":"/archive"}))
            ]})
            .to_string(),
        );
        let mut state = State::default();
        let controls = Controls::default();
        let entries = state.entries(&controls, &snapshot);
        assert_eq!(
            headings(&entries)
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            ["current", "archive"]
        );
        assert_eq!(ids(&entries), ["same", "archived"]);
        state.grouping = Grouping::Bot;
        assert_eq!(
            ids(&state.entries(&controls, &snapshot)),
            ["same", "archived"]
        );
        snapshot
            .page_data
            .insert("threads".into(), "invalid JSON".into());
        assert_eq!(ids(&state.entries(&controls, &snapshot)), ["same"]);
    }

    #[test]
    fn incomplete_worktree_metadata_does_not_invent_an_external_folder() {
        let snapshot = snapshot(vec![bot(
            "a",
            "Alpha",
            json!([
                task(
                    "unknown-worktree",
                    2,
                    json!({"worktree":{"path":"/unknown/tree"}})
                ),
                task(
                    "known-worktree",
                    1,
                    json!({"worktree":{"branch":"topic","path":"/known/tree"}})
                )
            ]),
        )]);
        let entries = State::default().entries(&Controls::default(), &snapshot);
        assert!(headings(&entries).is_empty());
        assert_eq!(ids(&entries), ["unknown-worktree", "known-worktree"]);
    }

    #[test]
    fn plain_and_own_folder_groups_use_explicit_metadata_only() {
        let mut plain = bot(
            "plain-1",
            "Custom name",
            json!([
                task("one", 2, json!({"ownFolder":true})),
                task(
                    "two",
                    1,
                    json!({"ownFolder":true,"folder":"/generated/two"})
                )
            ]),
        );
        plain.config["plain"] = true.into();
        let snapshot = snapshot(vec![
            plain,
            bot(
                "normal",
                "Custom name",
                json!([task("three", 3, json!({"folder":"/generated/three"}))]),
            ),
        ]);
        let controls = Controls::default();
        let groups = headings(&State::default().entries(&controls, &snapshot));
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[1].title, "独立文件夹");
        assert_eq!(groups[1].count, 2);
        let state = State {
            grouping: Grouping::Bot,
            ..State::default()
        };
        assert_eq!(
            headings(&state.entries(&controls, &snapshot))
                .iter()
                .map(|group| group.title.as_str())
                .collect::<Vec<_>>(),
            ["无 Bot", "Custom name"]
        );
    }

    #[test]
    fn list_transform_preserves_open_target_and_existing_drafts() {
        let selected = ThreadSelection {
            bot_id: "a".into(),
            task_id: "one".into(),
            thread_id: "thread-one".into(),
        };
        let other = ThreadSelection {
            task_id: "two".into(),
            thread_id: "thread-two".into(),
            ..selected.clone()
        };
        let mut snapshot = snapshot(vec![bot(
            "a",
            "Alpha",
            json!([
                task("one", 2, json!({"folder":"/project"})),
                task("two", 1, json!({"folder":"/project"}))
            ]),
        )]);
        snapshot.selected_thread = Some(selected.clone());
        snapshot.selected_bot = Some("main-chat-target".into());
        let before = snapshot.clone();
        let mut composer = ThreadComposer::default();
        composer.edit_text(&selected, "first draft".into());
        composer.edit_text(&other, "second draft".into());
        let drafts = composer.clone();
        let mut state = State::default();
        let mut controls = Controls::default();
        let expected = controls.rows(&snapshot.bots, "");
        for grouping in [Grouping::Folder, Grouping::Bot, Grouping::None] {
            state.grouping = grouping;
            let entries = state.entries(&controls, &snapshot);
            assert_eq!(rows(&entries), expected);
            let row = &rows(&entries)[0];
            assert_eq!(
                (&row.bot_id, &row.task_id, row.thread_id.as_ref()),
                (
                    &selected.bot_id,
                    &selected.task_id,
                    Some(&selected.thread_id)
                )
            );
            if let Some(group) = headings(&entries).first() {
                state.toggle(group.key.clone(), "");
            }
            controls.query = "one".into();
            assert_eq!(ids(&state.entries(&controls, &snapshot)), ["one"]);
            controls.query.clear();
        }
        assert_eq!(snapshot, before);
        assert_eq!(composer, drafts);
        assert_eq!(composer.draft(&other).text, "second draft");
    }
}
