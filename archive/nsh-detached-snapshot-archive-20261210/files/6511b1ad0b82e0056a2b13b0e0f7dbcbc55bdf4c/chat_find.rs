use codync_nshm::{Message, Snapshot};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub entry_id: String,
    pub excerpt: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OlderPageState {
    Stale,
    Unavailable,
    Loading,
    Offline,
    Exhausted,
    Retry,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SearchSession {
    bot_id: String,
    history_generation: u64,
    query: String,
    hits: Vec<Hit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    bot_id: String,
    history_generation: u64,
    query: String,
    entry_id: String,
}

impl SearchSession {
    pub(crate) fn new(snapshot: &Snapshot, query: &str) -> Option<Self> {
        let bot_id = snapshot.selected_bot.as_ref()?.clone();
        let query = normalize(query);
        if bot_id.trim().is_empty() || query.is_empty() {
            return None;
        }
        Some(Self {
            hits: find(&snapshot.messages, &bot_id, &query),
            bot_id,
            history_generation: snapshot.history_request_generation,
            query,
        })
    }

    pub(crate) fn bot_id(&self) -> &str {
        &self.bot_id
    }

    pub(crate) fn history_generation(&self) -> u64 {
        self.history_generation
    }

    pub(crate) fn hits(&self) -> &[Hit] {
        &self.hits
    }

    pub(crate) fn select_hit(&self, index: usize) -> Option<Selection> {
        Some(Selection {
            bot_id: self.bot_id.clone(),
            history_generation: self.history_generation,
            query: self.query.clone(),
            entry_id: self.hits.get(index)?.entry_id.clone(),
        })
    }

    pub(crate) fn selected_hit_index(&self, selection: &Selection) -> Option<usize> {
        if selection.bot_id != self.bot_id
            || selection.history_generation != self.history_generation
            || selection.query != self.query
        {
            return None;
        }
        hit_index(&self.hits, &selection.entry_id)
    }

    pub(crate) fn is_current(&self, snapshot: &Snapshot, query: &str) -> bool {
        snapshot.selected_bot.as_deref() == Some(self.bot_id.as_str())
            && snapshot.history_request_generation == self.history_generation
            && normalize(query) == self.query
    }

    pub(crate) fn older_page_state(
        &self,
        snapshot: &Snapshot,
        query: &str,
    ) -> OlderPageState {
        if !self.is_current(snapshot, query) {
            return OlderPageState::Stale;
        }
        if !snapshot.main_history.belongs_to_main_chat(snapshot) {
            return OlderPageState::Unavailable;
        }
        if snapshot.main_history.initial_loading || snapshot.main_history.loading {
            return OlderPageState::Loading;
        }
        if !snapshot.online {
            return OlderPageState::Offline;
        }
        if snapshot.main_history.exhausted {
            return OlderPageState::Exhausted;
        }
        if snapshot.main_history.error.is_some() {
            return OlderPageState::Retry;
        }
        if snapshot.main_history.can_load(snapshot) {
            OlderPageState::Ready
        } else {
            OlderPageState::Unavailable
        }
    }

    pub(crate) fn can_request_older(&self, snapshot: &Snapshot, query: &str) -> bool {
        matches!(
            self.older_page_state(snapshot, query),
            OlderPageState::Ready | OlderPageState::Retry
        )
    }
}

fn normalize(query: &str) -> String {
    query.trim().to_lowercase()
}

pub(crate) fn find(messages: &[Message], bot_id: &str, query: &str) -> Vec<Hit> {
    let needle = normalize(query);
    if needle.is_empty() || bot_id.is_empty() {
        return Vec::new();
    }

    messages
        .iter()
        .filter(|message| {
            message.bot_id == bot_id && matches!(message.kind.as_str(), "user" | "agent")
        })
        .filter_map(|message| {
            let text = message.text.trim();
            (!text.is_empty() && text.to_lowercase().contains(&needle)).then(|| Hit {
                entry_id: message.id.clone(),
                excerpt: text.chars().take(96).collect(),
            })
        })
        .collect()
}

pub(crate) fn loaded_index(messages: &[Message], bot_id: &str, entry_id: &str) -> Option<usize> {
    messages
        .iter()
        .position(|message| message.bot_id == bot_id && message.id == entry_id)
}

pub(crate) fn hit_index(hits: &[Hit], entry_id: &str) -> Option<usize> {
    hits.iter().position(|hit| hit.entry_id == entry_id)
}

pub(crate) fn next_index(current: usize, count: usize, direction: isize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(if current >= count {
        if direction < 0 { count - 1 } else { 0 }
    } else if direction < 0 {
        if current == 0 { count - 1 } else { current - 1 }
    } else if current + 1 >= count {
        0
    } else {
        current + 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search_snapshot() -> Snapshot {
        let mut snapshot = Snapshot::default();
        snapshot.online = true;
        snapshot.selected_bot = Some("a".into());
        snapshot.history_request_generation = 7;
        snapshot.main_history = codync_nshm::main_history::MainHistory::initial("a".into(), 7);
        snapshot.main_history.initial_loading = false;
        snapshot.messages = vec![message("one", "a", "user", "Needle in loaded page")];
        snapshot
    }

    fn message(id: &str, bot: &str, kind: &str, text: &str) -> Message {
        Message {
            id: id.into(),
            bot_id: bot.into(),
            seq: 0,
            kind: kind.into(),
            text: text.into(),
            status: String::new(),
            data: serde_json::Value::Null,
        }
    }

    #[test]
    fn search_is_case_insensitive_and_returns_loaded_entry_identity_in_order() {
        let messages = vec![
            message("one", "a", "user", "Please Check this item"),
            message("trace", "a", "thought", "check hidden trace"),
            message("other", "b", "agent", "check another bot"),
            message("two", "a", "agent", "A second CHECK result"),
        ];
        let hits = find(&messages, "a", " check ");
        assert_eq!(
            hits.iter().map(|hit| hit.entry_id.as_str()).collect::<Vec<_>>(),
            ["one", "two"]
        );
        assert_eq!(hits[0].excerpt, "Please Check this item");
    }

    #[test]
    fn empty_query_or_missing_bot_has_no_hits() {
        let messages = vec![message("one", "a", "user", "needle")];
        assert!(find(&messages, "a", "  ").is_empty());
        assert!(find(&messages, "", "needle").is_empty());
    }

    #[test]
    fn navigation_wraps_and_revalidates_owner_and_entry_identity() {
        let messages = vec![
            message("same", "other", "user", "needle"),
            message("one", "a", "user", "needle"),
            message("two", "a", "agent", "needle"),
        ];
        assert_eq!(next_index(usize::MAX, 2, 1), Some(0));
        assert_eq!(next_index(usize::MAX, 2, -1), Some(1));
        assert_eq!(next_index(1, 2, 1), Some(0));
        assert_eq!(next_index(0, 2, -1), Some(1));
        assert_eq!(next_index(0, 0, 1), None);
        assert_eq!(loaded_index(&messages, "a", "one"), Some(1));
        assert_eq!(loaded_index(&messages, "a", "same"), None);
    }

    #[test]
    fn search_session_is_bound_to_bot_history_generation_and_query() {
        let snapshot = search_snapshot();
        let session = SearchSession::new(&snapshot, " Needle ").unwrap();
        assert!(session.is_current(&snapshot, "needle"));
        assert_eq!(session.hits()[0].entry_id, "one");

        let mut other_bot = snapshot.clone();
        other_bot.selected_bot = Some("b".into());
        assert!(!session.is_current(&other_bot, "needle"));

        let mut new_history = snapshot.clone();
        new_history.history_request_generation += 1;
        assert!(!session.is_current(&new_history, "needle"));
        assert!(!session.is_current(&snapshot, "different"));
        assert!(SearchSession::new(&snapshot, "  ").is_none());
    }

    #[test]
    fn older_page_state_is_explicit_and_allows_only_one_request() {
        let mut snapshot = search_snapshot();
        let session = SearchSession::new(&snapshot, "needle").unwrap();
        assert_eq!(
            session.older_page_state(&snapshot, "needle"),
            OlderPageState::Ready
        );

        snapshot.main_history.loading = true;
        assert_eq!(
            session.older_page_state(&snapshot, "needle"),
            OlderPageState::Loading
        );
        assert!(!session.can_request_older(&snapshot, "needle"));

        snapshot.main_history.loading = false;
        snapshot.main_history.error = Some("temporary failure".into());
        assert_eq!(
            session.older_page_state(&snapshot, "needle"),
            OlderPageState::Retry
        );
        assert!(session.can_request_older(&snapshot, "needle"));

        snapshot.main_history.error = None;
        snapshot.main_history.exhausted = true;
        assert_eq!(
            session.older_page_state(&snapshot, "needle"),
            OlderPageState::Exhausted
        );
        assert!(!session.can_request_older(&snapshot, "needle"));
    }

    #[test]
    fn stale_target_offline_and_uninitialized_history_cannot_request_pages() {
        let snapshot = search_snapshot();
        let session = SearchSession::new(&snapshot, "needle").unwrap();

        let mut stale_bot = snapshot.clone();
        stale_bot.selected_bot = Some("b".into());
        assert_eq!(
            session.older_page_state(&stale_bot, "needle"),
            OlderPageState::Stale
        );

        let mut offline = snapshot.clone();
        offline.online = false;
        assert_eq!(
            session.older_page_state(&offline, "needle"),
            OlderPageState::Offline
        );

        let mut unavailable = snapshot.clone();
        unavailable.main_history = codync_nshm::main_history::MainHistory::default();
        assert_eq!(
            session.older_page_state(&unavailable, "needle"),
            OlderPageState::Unavailable
        );
    }

    #[test]
    fn selected_hit_identity_survives_older_matches_being_prepended() {
        let mut snapshot = search_snapshot();
        snapshot.messages[0] = message("selected", "a", "user", "needle current");
        let before = SearchSession::new(&snapshot, "needle").unwrap();
        let selected = before.select_hit(0).unwrap();
        assert_eq!(before.selected_hit_index(&selected), Some(0));

        snapshot.messages.insert(0, message("older", "a", "agent", "needle older"));
        let after = SearchSession::new(&snapshot, "needle").unwrap();
        assert_eq!(after.selected_hit_index(&selected), Some(1));

        let other_query = SearchSession::new(&snapshot, "older").unwrap();
        assert_eq!(other_query.selected_hit_index(&selected), None);
    }
}
