use codync_nshm::Message;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub entry_id: String,
    pub excerpt: String,
}

pub(crate) fn find(messages: &[Message], bot_id: &str, query: &str) -> Vec<Hit> {
    let needle = query.trim().to_lowercase();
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
}
