use codync_nshm::Snapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub bot_id: String,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controls {
    pub target: Option<Target>,
    pub label: &'static str,
    pub detail: String,
    pub enabled: bool,
    pub automatic: bool,
}

impl Controls {
    pub fn new(snapshot: &Snapshot) -> Self {
        let history = &snapshot.main_history;
        let target = history.belongs_to_main_chat(snapshot).then(|| Target {
            bot_id: history.bot_id.clone().expect("main chat target"),
            generation: snapshot.history_request_generation,
        });
        let label = if target.is_none() {
            "历史尚未就绪"
        } else if history.initial_loading {
            "正在加载聊天历史…"
        } else if history.loading {
            "正在加载更早消息…"
        } else if history.exhausted {
            "没有更早消息了"
        } else if history.error.is_some() {
            "重试加载更早消息"
        } else {
            "加载更早消息"
        };
        let enabled = history.can_load(snapshot);
        Self {
            target,
            label,
            detail: if !snapshot.online {
                format!(
                    "{}Host 未连接；现有消息已保留，连接恢复后可继续加载。",
                    history
                        .error
                        .as_ref()
                        .map(|error| format!("{error}\n"))
                        .unwrap_or_default()
                )
            } else {
                history.error.clone().unwrap_or_default()
            },
            enabled,
            automatic: enabled && history.error.is_none(),
        }
    }

    pub fn submit(
        &self,
        current: &Snapshot,
        automatic: bool,
        dispatch: impl FnOnce(&Target) -> bool,
    ) -> bool {
        let latest = Self::new(current);
        if self.target != latest.target || !latest.enabled || (automatic && !latest.automatic) {
            return false;
        }
        latest.target.as_ref().is_some_and(dispatch)
    }
}

pub fn row_keys(snapshot: &Snapshot) -> Vec<(String, String)> {
    snapshot
        .messages
        .iter()
        .map(|message| (message.bot_id.clone(), message.id.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use codync_nshm::main_history::MainHistory;

    fn ready() -> Snapshot {
        let mut history = MainHistory::initial("a".into(), 2);
        history.initial_loading = false;
        Snapshot {
            online: true,
            selected_bot: Some("a".into()),
            history_request_generation: 2,
            main_history: history,
            ..Snapshot::default()
        }
    }

    #[test]
    fn visible_controls_and_actual_callback_target_follow_loading_error_and_end() {
        let mut snapshot = ready();
        let controls = Controls::new(&snapshot);
        assert_eq!(controls.label, "加载更早消息");
        assert!(controls.submit(&snapshot, false, |target| {
            assert_eq!(target.bot_id, "a");
            assert_eq!(target.generation, 2);
            true
        }));
        snapshot.main_history.loading = true;
        assert_eq!(Controls::new(&snapshot).label, "正在加载更早消息…");
        assert!(!controls.submit(&snapshot, false, |_| panic!("duplicate dispatch")));
        snapshot.main_history.loading = false;
        snapshot.main_history.error = Some("controlled history error".into());
        let retry = Controls::new(&snapshot);
        assert_eq!(retry.label, "重试加载更早消息");
        assert_eq!(retry.detail, "controlled history error");
        assert!(!retry.submit(&snapshot, true, |_| panic!("automatic retry loop")));
        assert!(retry.submit(&snapshot, false, |_| true));
        snapshot.main_history.exhausted = true;
        assert_eq!(Controls::new(&snapshot).label, "没有更早消息了");
        assert!(!retry.submit(&snapshot, false, |_| panic!("exhausted dispatch")));
    }

    #[test]
    fn late_callback_does_not_retarget_a_different_selection_or_offline_chat() {
        let mut snapshot = ready();
        let controls = Controls::new(&snapshot);
        snapshot.main_history = MainHistory::initial("b".into(), 3);
        snapshot.main_history.initial_loading = false;
        snapshot.selected_bot = Some("b".into());
        snapshot.history_request_generation = 3;
        assert!(Controls::new(&snapshot).enabled);
        assert!(!controls.submit(&snapshot, false, |_| panic!("stale callback retargeted")));
        snapshot = ready();
        snapshot.online = false;
        assert!(!controls.submit(&snapshot, false, |_| panic!("offline dispatch")));
        assert!(Controls::new(&snapshot).detail.contains("Host 未连接"));
        snapshot.online = true;
        snapshot.selected_thread = Some(codync_nshm::ThreadSelection {
            bot_id: "a".into(),
            task_id: "task".into(),
            thread_id: "lane".into(),
        });
        assert!(controls.submit(&snapshot, false, |target| target.bot_id == "a"));
    }

    #[test]
    fn uninitialized_history_never_dispatches() {
        let snapshot = Snapshot::default();
        let controls = Controls::new(&snapshot);
        assert!(!controls.enabled);
        assert_eq!(controls.label, "历史尚未就绪");
        assert!(!controls.submit(&snapshot, false, |_| panic!("uninitialized dispatch")));
        assert_eq!(snapshot.main_history, MainHistory::default());
    }

    #[test]
    fn message_keys_keep_identity_when_history_prepends_and_bot_changes() {
        use codync_nshm::Message;
        use serde_json::json;
        let message = |bot: &str, id: &str, seq| Message {
            id: id.into(),
            bot_id: bot.into(),
            seq,
            kind: "user".into(),
            text: id.into(),
            status: String::new(),
            data: json!({}),
        };
        let mut snapshot = Snapshot {
            messages: vec![message("a", "same", 20)],
            ..Snapshot::default()
        };
        let original = row_keys(&snapshot);
        snapshot.messages.insert(0, message("a", "older", 10));
        assert_eq!(row_keys(&snapshot)[1], original[0]);
        snapshot.messages = vec![message("b", "same", 20)];
        assert_ne!(row_keys(&snapshot)[0], original[0]);
    }
}
