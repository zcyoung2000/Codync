use super::*;
use codync_nshm::Snapshot;

fn bot(id: &str, config: Value) -> BotSummary {
    BotSummary {
        id: id.into(),
        name: id.into(),
        backend: "pi".into(),
        status: "idle".into(),
        activity: String::new(),
        unread: 0,
        config,
    }
}

fn ids(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.bot.id.as_str()).collect()
}

fn heading<'a>(rows: &'a [Row], id: &str) -> &'a Heading {
    rows.iter()
        .find(|row| row.bot.id == id)
        .unwrap()
        .heading
        .as_ref()
        .unwrap()
}

#[test]
fn pinned_and_default_labels_cannot_collide_with_real_section_names() {
    let bots = vec![
        bot("pin", json!({"pinned":true, "section":"对话"})),
        bot("named-pin", json!({"section":"已固定"})),
        bot("named-other", json!({"section":"对话"})),
        bot("plain", json!({})),
    ];
    let mut prefs = Preferences::default();
    let rows = prefs.rows(&bots, "", "all");
    let keys: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| row.heading.as_ref().map(|heading| &heading.key))
        .collect();
    assert_eq!(keys.len(), 4);
    assert!(!prefs.toggle(&bots, "", "all", &heading(&rows, "pin").key));
    assert!(!prefs.toggle(&bots, "", "all", &heading(&rows, "plain").key));
    assert!(prefs.toggle(&bots, "", "all", &heading(&rows, "named-other").key));
    let after = prefs.rows(&bots, "", "all");
    assert!(
        after
            .iter()
            .find(|row| row.bot.id == "named-other")
            .unwrap()
            .folded
    );
    assert!(
        after
            .iter()
            .filter(|row| row.bot.id != "named-other")
            .all(|row| !row.folded)
    );
}

#[test]
fn search_temporarily_expands_sections_and_stale_headings_cannot_toggle() {
    let bots = vec![
        bot("a", json!({"section":"Work"})),
        bot("b", json!({"section":"Work"})),
    ];
    let mut prefs = Preferences::default();
    let key = heading(&prefs.rows(&bots, "", "all"), "a").key.clone();
    assert!(prefs.toggle(&bots, "", "all", &key));
    let saved = prefs.clone();
    let search = prefs.rows(&bots, "a", "all");
    assert_eq!(ids(&search), ["a"]);
    assert!(!search[0].folded);
    assert!(heading(&search, "a").searching);
    assert!(!prefs.toggle(&bots, "a", "all", &key));
    assert!(!prefs.toggle(&[], "", "all", &key));
    assert_eq!(prefs, saved);
    assert!(prefs.rows(&bots, "", "all").iter().all(|row| row.folded));
    assert_eq!(heading(&search, "a").count, 1);
    assert!(prefs.rows(&bots, "no match", "all").is_empty());
}

#[test]
fn host_position_and_activity_order_survives_refresh_arrival_order() {
    let mut bots = vec![
        bot("z", json!({"position":0,"lastAt":10})),
        bot("a", json!({"position":0,"lastAt":10})),
        bot("older", json!({"position":0,"lastAt":1})),
        bot("placed", json!({"position":-1,"lastAt":0})),
        bot("created", json!({"position":0,"createdAt":9})),
    ];
    let prefs = Preferences::default();
    let before = prefs.rows(&bots, "", "all");
    assert_eq!(ids(&before), ["placed", "a", "z", "created", "older"]);
    bots.reverse();
    assert_eq!(prefs.rows(&bots, "", "all"), before);
}

#[test]
fn status_order_matches_official_ranks_inside_pinned_and_section_bands() {
    let mut working = bot("working", json!({"section":"W","position":10}));
    working.status = "working".into();
    let mut failed = bot("failed", json!({"section":"W","position":0}));
    failed.status = "failed".into();
    let bots = vec![
        failed,
        working,
        bot(
            "background",
            json!({"section":"W","position":20,"work":[{"status":"waiting"}]}),
        ),
        bot(
            "needs",
            json!({"section":"W","position":30,"work":[{"status":"needsYou"}]}),
        ),
        bot("pin", json!({"pinned":true})),
        bot("other-section", json!({"section":"A"})),
    ];
    let mut prefs = Preferences::default();
    let original = prefs.rows(&bots, "", "all");
    assert!(prefs.set_order("status-order"));
    assert_eq!(
        ids(&prefs.rows(&bots, "", "all")),
        [
            "pin",
            "other-section",
            "needs",
            "working",
            "background",
            "failed"
        ]
    );
    assert!(!prefs.set_order("drag-order"));
    assert!(prefs.set_order("host-order"));
    assert_eq!(prefs.rows(&bots, "", "all"), original);
}

#[test]
fn hidden_filter_restores_hidden_bots_without_folding_or_losing_pins() {
    let bots = vec![
        bot("hidden", json!({"hidden":true,"section":"Work"})),
        bot("pinned", json!({"pinned":true,"section":"Work"})),
        bot("ordinary", json!({"section":"Work"})),
        bot("box", json!({"plain":true})),
        bot("deleted", json!({"deleted":true})),
    ];
    let mut prefs = Preferences::default();
    let rows = prefs.rows(&bots, "", "all");
    assert_eq!(ids(&rows), ["pinned", "ordinary"]);
    let key = heading(&rows, "ordinary").key.clone();
    assert!(prefs.toggle(&bots, "", "all", &key));
    let hidden = prefs.rows(&bots, "", "hidden");
    assert_eq!(ids(&hidden), ["hidden"]);
    assert!(hidden[0].folded);
    assert!(prefs.toggle(&bots, "", "hidden", &key));
    assert!(!prefs.rows(&bots, "", "hidden")[0].folded);
    assert!(!prefs.rows(&bots, "", "all")[0].folded);
}

#[test]
fn folded_heading_exposes_authoritative_dot_and_matching_count() {
    let bots = vec![
        bot("a", json!({"section":"W","dot":"unread"})),
        bot("b", json!({"section":"W","dot":"needsYou"})),
        bot(
            "hidden",
            json!({"section":"W","hidden":true,"dot":"needsYou"}),
        ),
    ];
    let mut prefs = Preferences::default();
    let initial = prefs.rows(&bots, "", "all");
    let group = heading(&initial, "a");
    assert_eq!(group.count, 2);
    assert_eq!(group.dot, Some(Dot::NeedsYou));
    assert!(prefs.toggle(&bots, "", "all", &group.key));
    let rows = prefs.rows(&bots, "", "all");
    let label = heading(&rows, "a").accessibility_label();
    assert!(
        label.contains("已折叠") && label.contains("需要处理") && label.contains("2 个匹配 Bot")
    );
}

#[test]
fn display_changes_do_not_mutate_selection_messages_or_bot_configuration() {
    let snapshot = Snapshot {
        online: false,
        selected_bot: Some("chosen".into()),
        selected_thread: Some(codync_nshm::ThreadSelection {
            bot_id: "chosen".into(),
            task_id: "task".into(),
            thread_id: "lane".into(),
        }),
        bots: vec![bot(
            "chosen",
            json!({"section":"W","pinned":false,"hidden":false}),
        )],
        notice: "existing notice".into(),
        ..Default::default()
    };
    let before = snapshot.clone();
    let mut prefs = Preferences::default();
    let key = heading(&prefs.rows(&snapshot.bots, "", "all"), "chosen")
        .key
        .clone();
    assert!(prefs.toggle(&snapshot.bots, "", "all", &key));
    assert!(prefs.set_order("status-order"));
    prefs.rows(&snapshot.bots, "chosen", "all");
    assert_eq!(snapshot, before);
}

#[test]
fn disappeared_and_reappeared_sections_keep_their_own_fold_identity() {
    let bots = vec![
        bot("a", json!({"section":"Work"})),
        bot("b", json!({"section":"work"})),
    ];
    let mut prefs = Preferences::default();
    let rows = prefs.rows(&bots, "", "all");
    assert_ne!(heading(&rows, "a").key, heading(&rows, "b").key);
    assert!(prefs.toggle(&bots, "", "all", &heading(&rows, "a").key));
    assert!(prefs.rows(&[], "", "all").is_empty());
    let rows = prefs.rows(&bots, "", "all");
    assert!(rows[0].folded);
    assert!(!rows[1].folded);
}

#[test]
fn local_prefs_round_trip_uses_real_loader_and_writer_without_host_fields() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("nsh-prefs.json");
    std::fs::write(
        &path,
        json!({"textSize":16,"language":"en","collapsedRosterSections":["Work"]}).to_string(),
    )
    .unwrap();
    let mut prefs = crate::pages::load_prefs_from(&path);
    let bots = vec![bot("a", json!({"section":"Work"}))];
    assert!(prefs.bot_roster.rows(&bots, "", "all")[0].folded);
    assert!(prefs.bot_roster.set_order("status-order"));
    prefs
        .uncertain_routine_retries
        .insert(("bot-a".into(), "run-a".into()));
    crate::pages::save_prefs_to(&prefs, &path).unwrap();
    let restored = crate::pages::load_prefs_from(&path);
    assert_eq!(restored.text_size, 16);
    assert_eq!(restored.language, "en");
    assert_eq!(restored.bot_roster, prefs.bot_roster);
    assert_eq!(restored.uncertain_routine_retries, prefs.uncertain_routine_retries);
    let value: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(value["botsByStatus"], true);
    assert!(value.get("position").is_none() && value.get("botId").is_none());
}

#[test]
fn legacy_reserved_labels_do_not_hide_pinned_or_unsectioned_bots() {
    let prefs =
        Preferences::from_json(&json!({"collapsedRosterSections":["已固定","对话","Work"]}));
    let bots = vec![
        bot("pin", json!({"pinned":true})),
        bot("section", json!({"section":"Work"})),
        bot("other", json!({})),
    ];
    let rows = prefs.rows(&bots, "", "all");
    assert_eq!(
        rows.iter().map(|row| row.folded).collect::<Vec<_>>(),
        [false, true, false]
    );
    let authoritative =
        Preferences::from_json(&json!({"foldedBotGroups":[],"collapsedRosterSections":["Work"]}));
    assert!(
        authoritative
            .rows(&bots, "", "all")
            .iter()
            .all(|row| !row.folded)
    );
}

#[test]
fn saving_to_an_unwritable_destination_reports_failure() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("file");
    std::fs::write(&file, "unchanged").unwrap();
    let error = crate::pages::save_prefs_to(
        &crate::pages::LocalPrefs::default(),
        &file.join("prefs.json"),
    )
    .unwrap_err();
    assert!(error.contains("无法保存本机显示偏好"));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "unchanged");
}
