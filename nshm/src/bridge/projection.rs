use super::*;

fn bounded(value: Value, max: usize, identity: Value) -> Value {
    if serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() <= max) {
        value
    } else {
        identity
    }
}

pub(super) fn messages(rows: &[crate::Message]) -> Value {
    rows.iter().rev().take(200).collect::<Vec<_>>().into_iter().rev().map(|row| {
        bounded(json!({"id":row.id,"botId":row.bot_id,"seq":row.seq,"rev":row.rev,"kind":row.kind,
            "text":row.text,"status":row.status,"data":row.data}), 16 * 1024,
            json!({"id":row.id,"botId":row.bot_id,"seq":row.seq,"rev":row.rev,"kind":row.kind,"text":"","truncated":true}))
    }).collect()
}

fn main_history_window(snapshot: &Snapshot, messages: &Value) -> Value {
    let history = &snapshot.main_history;
    let Some(bot_id) = history.bot_id.as_deref().filter(|_| {
        history.window_id.is_some()
            && history.belongs_to_main_chat(snapshot)
            && snapshot.selected_thread.is_none()
    }) else {
        return Value::Null;
    };
    let window_id = history.window_id.expect("loaded main history window");
    let Some(rows) = messages.as_array() else {
        return json!({"botId":bot_id,"historyGeneration":snapshot.history_request_generation.to_string(),
            "windowId":window_id.to_string(),"beforeSeq":null});
    };
    let mut first_delivered = None;
    let mut first_hidden = None;
    let mut unlocated_row = false;
    let raw_floor = if history.before_seq == i64::MAX { 0 } else { history.before_seq };
    for row in rows {
        let id = row["id"].as_str();
        if id.is_some_and(|id| id.starts_with("local-")) {
            continue;
        }
        if row["botId"].as_str() != Some(bot_id) || id.is_none_or(str::is_empty) {
            unlocated_row = true;
            continue;
        }
        let Some(seq) = row["seq"].as_i64().filter(|seq| *seq > 0 && *seq <= 9_007_199_254_740_991) else {
            unlocated_row = true;
            continue;
        };
        if seq < raw_floor {
            continue;
        }
        if row["truncated"] == true {
            first_hidden = Some(first_hidden.map_or(seq, |hidden: i64| hidden.min(seq)));
        } else {
            first_delivered = Some(first_delivered.map_or(seq, |first: i64| first.min(seq)));
        }
    }
    let before_seq = if unlocated_row {
        None
    } else if let Some(first) = first_delivered {
        (first_hidden.is_none_or(|hidden| hidden >= first)).then(|| first.to_string())
    } else if first_hidden.is_none() {
        Some(i64::MAX.to_string())
    } else {
        None
    };
    json!({"botId":bot_id,"historyGeneration":snapshot.history_request_generation.to_string(),
        "windowId":window_id.to_string(),"beforeSeq":before_seq})
}

fn agent_commands(config: &Value) -> Option<Value> {
    if config["kind"] == "group" {
        return None;
    }
    let Some(commands) = config.get("agentCommands") else {
        return Some(json!([]));
    };
    let commands = commands
        .as_array()?
        .iter()
        .map(|command| {
            let mut row = json!({
                "name": command.get("name")?.as_str()?,
                "description": command.get("description")?.as_str()?,
            });
            if let Some(hint) = command.get("hint") {
                row["hint"] = hint.as_str()?.into();
            }
            Some(row)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Value::Array(commands))
}

fn public_config(config: &Value) -> Value {
    let mut result = super::features::public_config(config)
        .as_object()
        .expect("public config")
        .clone();
    if let Some(commands) = agent_commands(config) {
        result.insert("agentCommands".into(), commands);
    }
    for key in ["engine", "permissionMode"] {
        if let Some(value) = config
            .get(key)
            .filter(|value| value.is_string() || value.is_null())
        {
            result.insert(key.into(), value.clone());
        }
    }
    if let Some(work) = config["work"].as_array() {
        result.insert("workTruncated".into(), json!(work.len() > 200));
        result.insert(
            "work".into(),
            work.iter()
                .take(200)
                .map(|task| {
                    let mut row = serde_json::Map::new();
                    for key in ["id", "thread", "title", "status", "createdAt", "updatedAt"] {
                        if let Some(value) = task.get(key) {
                            row.insert(key.into(), value.clone());
                        }
                    }
                    for key in ["talk", "talkFiles", "seat"] {
                        if let Some(value) = task.get(key).filter(|value| value.is_boolean()) {
                            row.insert(key.into(), value.clone());
                        }
                    }
                    if let Some(value) = task.get("ownFolder").filter(|value| value.is_boolean()) {
                        row.insert("ownFolder".into(), value.clone());
                    }
                    if let Some(value) = task
                        .get("folder")
                        .filter(|value| value.is_string() || value.is_null())
                    {
                        row.insert("folder".into(), value.clone());
                    }
                    if let Some(value) = task.get("worktree") {
                        if value.is_null() {
                            row.insert("worktree".into(), Value::Null);
                        } else if let (Some(branch), Some(path)) = (
                            value.get("branch").and_then(Value::as_str),
                            value.get("path").and_then(Value::as_str),
                        ) {
                            row.insert("worktree".into(), json!({"branch":branch,"path":path}));
                        }
                    }
                    if let Some(value) = task
                        .get("endedAt")
                        .filter(|value| value.is_null() || value.as_i64().is_some())
                    {
                        row.insert("endedAt".into(), value.clone());
                    }
                    if let Some(model) = task
                        .get("model")
                        .filter(|model| super::thread_model::validate_model(model).is_ok())
                    {
                        row.insert("model".into(), model.clone());
                    }
                    for key in ["agent", "runsOn", "loginProfile"] {
                        if let Some(value) = task.get(key).filter(|_| string(task, key).is_ok()) {
                            row.insert(key.into(), value.clone());
                        }
                    }
                    if let Some(kind) = task["source"]["kind"].as_str() {
                        let mut source = json!({"kind":kind});
                        if let Some(id) = task["source"].get("id").filter(|id| {
                            id.is_null() || string(&task["source"], "id").is_ok()
                        }) {
                            source["id"] = id.clone();
                        }
                        row.insert("source".into(), source);
                    }
                    if let Some(origin) = task["origin"]
                        .as_str()
                        .filter(|origin| matches!(*origin, "bot" | "user"))
                    {
                        row.insert("origin".into(), json!(origin));
                    }
                    if let Some(started) = task.get("startedAt").filter(|value| {
                        value.is_null() || value.as_i64().is_some_and(|time| time >= 0)
                    }) {
                        row.insert("startedAt".into(), started.clone());
                    }
                    if let Some(kind) = task["wait"]["kind"].as_str().filter(|kind| {
                        matches!(*kind, "next" | "behind" | "after" | "usage")
                    }) {
                        let mut wait = json!({"kind":kind});
                        if let Some(ahead) = task["wait"]["ahead"].as_u64() {
                            wait["ahead"] = json!(ahead);
                        }
                        if let Some(agent) = task["wait"]
                            .get("agent")
                            .filter(|_| string(&task["wait"], "agent").is_ok())
                        {
                            wait["agent"] = agent.clone();
                        }
                        row.insert("wait".into(), wait);
                    }
                    Value::Object(row)
                })
                .collect(),
        );
    }
    Value::Object(result)
}

pub(super) fn project(shared: &Shared, snapshot: Option<&Snapshot>) -> Value {
    let commands = shared
        .results
        .lock()
        .expect("bridge commands")
        .iter()
        .map(|(id, value)| (id.to_string(), value.clone()))
        .collect::<serde_json::Map<_, _>>();
    let mut value = json!({"contract":1,"sessionId":shared.id,"closed":shared.closed.load(Ordering::Acquire),
        "connected":snapshot.is_some(),"generation":shared.generation.load(Ordering::Acquire).to_string(),
        "selecting":shared.selecting.load(Ordering::Acquire),"commands":commands,"snapshot":null});
    if let Some(snapshot) = snapshot {
        let projected_messages = messages(&snapshot.messages);
        let bots: Vec<_> = snapshot.bots.iter().take(200).map(|bot| {
            bounded(json!({"id":bot.id,"lead":bot.config.get("lead").and_then(Value::as_bool),
                "name":bot.name,"backend":bot.backend,"status":bot.status,
                "activity":bot.activity,"unread":bot.unread,"config":public_config(&bot.config)}),16*1024,
                json!({"id":bot.id,"name":bot.name.chars().take(200).collect::<String>(),"truncated":true}))
        }).collect();
        let sends: Vec<_> = snapshot.send_receipts.values().map(|receipt|json!({"id":receipt.id.to_string(),
            "botId":receipt.bot_id,"nonce":receipt.nonce,"entryId":receipt.entry_id,"outcome":format!("{:?}",receipt.outcome)})).collect();
        let apis: Vec<_> = snapshot.api_action_receipts.values().map(|receipt|json!({"id":receipt.id.to_string(),
            "botId":receipt.target_bot_id,"label":receipt.label,"outcome":format!("{:?}",receipt.outcome),
            "message":receipt.message.chars().take(1024).collect::<String>()})).collect();
        let reactions: Vec<_> = snapshot.reaction_actions.results.values().map(|slot| json!({
            "id":slot.request.id.to_string(),"generation":slot.request.generation.to_string(),
            "botId":slot.request.target.bot_id,"entryId":slot.request.target.entry_id,"seq":slot.request.target.seq,
            "pending":slot.completion.is_none(),"completion":slot.completion.as_ref().map(|result|json!({
                "outcome":format!("{:?}",result.outcome),"detail":result.detail,
                "observation":result.observation.as_ref().map(|observation|json!({"botId":observation.target.bot_id,
                    "entryId":observation.target.entry_id,"seq":observation.target.seq,"revision":observation.revision,
                    "reactions":observation.reactions,"source":format!("{:?}",observation.source)}))}))
        })).collect();
        let observations: Vec<_> = snapshot.reaction_actions.observations.values().map(|observation|json!({
            "botId":observation.target.bot_id,"entryId":observation.target.entry_id,"seq":observation.target.seq,
            "revision":observation.revision,"reactions":observation.reactions,"source":format!("{:?}",observation.source)
        })).collect();
        value["snapshot"] = json!({"online":snapshot.online,"hostStatus":snapshot.host_status,
            "hostVersion":snapshot.host_version,"computer":snapshot.computer_id.as_ref().zip(snapshot.computer_name.as_ref())
                .map(|(id,name)|json!({"id":id,"name":name})),
            "revision":snapshot.revision,"selectedBot":snapshot.selected_bot,
            "selectedThread":snapshot.selected_thread.as_ref().map(|thread|json!({"botId":thread.bot_id,"taskId":thread.task_id,"threadId":thread.thread_id})),
            "historyGeneration":snapshot.history_request_generation.to_string(),"responseState":snapshot.response_state,
            "responseBotId":snapshot.response_bot_id,"responseAfterSeq":snapshot.response_after_seq,
            "notice":snapshot.notice.chars().take(2048).collect::<String>(),"bots":bots,
            "messages":projected_messages,"threadMessages":messages(&snapshot.thread_messages),
            "traceMessages":messages(&snapshot.trace_messages),"threadTitle":snapshot.thread_title.chars().take(512).collect::<String>(),
            "threadStatus":snapshot.thread_status.chars().take(512).collect::<String>(),
            "history":{"beforeSeq":snapshot.main_history.before_seq.to_string(),"loading":snapshot.main_history.loading,
                "initialLoading":snapshot.main_history.initial_loading,"exhausted":snapshot.main_history.exhausted,
                "error":snapshot.main_history.error,"window":main_history_window(snapshot,&projected_messages),
                "updates":snapshot.main_history_updates.project()},
            "sendReceipts":sends,"apiReceipts":apis,"apiPending":snapshot.api_action_reservations.iter().map(|id|id.to_string()).collect::<Vec<_>>(),
            "reactions":reactions,"reactionObservations":observations,"libraryUpdates":bounded(snapshot.library_updates.clone(),128*1024,json!({"resync":true})),
            "truncated":{"bots":snapshot.bots.len()>200,"messages":snapshot.messages.len()>200,"threadMessages":snapshot.thread_messages.len()>200,"traceMessages":snapshot.trace_messages.len()>200}});
        if serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() > POLL_LIMIT) {
            for key in [
                "bots",
                "messages",
                "threadMessages",
                "traceMessages",
                "libraryUpdates",
                "reactionObservations",
            ] {
                value["snapshot"][key] = Value::Null;
            }
            value["snapshot"]["truncated"]["budget"] = true.into();
            value["snapshot"]["history"]["window"] = Value::Null;
        }
    }
    if serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() > POLL_LIMIT) {
        return json!({"contract":1,"sessionId":shared.id,"closed":shared.closed.load(Ordering::Acquire),
            "generation":shared.generation.load(Ordering::Acquire).to_string(),"error":{"code":"projection_budget","message":"receipts retained in Runtime; no acknowledgement or eviction performed"}});
    }
    value
}

#[cfg(test)]
mod agent_commands_projection_tests {
    use super::*;

    fn project_snapshot(snapshot: &Snapshot) -> Value {
        let shared = Shared {
            id: "projection-fixture".into(),
            closed: AtomicBool::new(false),
            generation: AtomicU64::new(7),
            next_id: AtomicU64::new(1),
            read_count: AtomicUsize::new(0),
            runtime: Mutex::new(None),
            cache: Mutex::new(Value::Null),
            results: Mutex::new(BTreeMap::new()),
            admission: Mutex::new(()),
            selecting: AtomicBool::new(false),
            uploads: Mutex::new(BTreeMap::new()),
        };
        project(&shared, Some(snapshot))
    }

    fn bot(id: &str, commands: Value) -> crate::BotSummary {
        crate::bot_from_value(&json!({
            "id": id,
            "name": "Fixture",
            "backend": "fixture",
            "kind": "agent",
            "agentCommands": commands,
        }))
        .unwrap()
    }

    #[test]
    fn preserves_order_strings_and_optional_hint_without_raw_fields() {
        let commands = json!([
            {"name":"review","description":" Review the changes\n","hint":"范围",
                "input":{"hint":"not the Host field"},"raw":{"token":"private"}},
            {"name":"compact","description":""},
            {"name":"review","description":"second occurrence","hint":"","skill":true},
        ]);
        let snapshot = Snapshot {
            selected_bot: Some("other".into()),
            bots: vec![
                bot("owner", commands.clone()),
                bot("other", json!([{"name":"other-command","description":"Other"}])),
            ],
            ..Snapshot::default()
        };
        let projected = project_snapshot(&snapshot);
        assert_eq!(projected["sessionId"], "projection-fixture");
        assert_eq!(projected["generation"], "7");
        assert_eq!(projected["snapshot"]["bots"][0]["id"], "owner");
        assert_eq!(projected["snapshot"]["bots"][0]["config"]["agentCommands"], json!([
            {"name":"review","description":" Review the changes\n","hint":"范围"},
            {"name":"compact","description":""},
            {"name":"review","description":"second occurrence","hint":""},
        ]));
        assert_eq!(projected["snapshot"]["bots"][1]["config"]["agentCommands"],
            json!([{"name":"other-command","description":"Other"}]));
        assert_eq!(snapshot.bots[0].config["agentCommands"], commands);
    }

    #[test]
    fn missing_legacy_field_and_explicit_empty_list_project_empty() {
        for config in [json!({}), json!({"kind":"agent"}), json!({"agentCommands":[]})] {
            assert_eq!(public_config(&config)["agentCommands"], json!([]));
        }
    }

    #[test]
    fn groups_never_project_agent_commands() {
        for config in [
            json!({"kind":"group"}),
            json!({"kind":"group","agentCommands":[]}),
            json!({"kind":"group","agentCommands":[{"name":"review","description":"Review"}]}),
        ] {
            assert!(public_config(&config).get("agentCommands").is_none());
        }
    }

    #[test]
    fn invalid_lists_or_any_invalid_entry_omit_the_entire_list() {
        for commands in [Value::Null, json!(false), json!(1), json!("commands"), json!({})] {
            assert!(public_config(&json!({"agentCommands":commands})).get("agentCommands").is_none());
        }
        let valid = json!({"name":"review","description":"Review"});
        for invalid in [
            Value::Null,
            json!("review"),
            json!([]),
            json!({}),
            json!({"name":12,"description":"Review"}),
            json!({"name":"review"}),
            json!({"name":"review","description":null}),
            json!({"name":"review","description":"","hint":null}),
            json!({"name":"review","description":"","hint":true}),
            json!({"name":"review","description":"","hint":{}}),
        ] {
            for position in 0..3 {
                let mut commands = vec![valid.clone(); 3];
                commands[position] = invalid.clone();
                let config = public_config(&json!({"agentCommands":commands}));
                assert!(config.get("agentCommands").is_none(), "{invalid} at {position}");
            }
        }
    }

    #[test]
    fn command_list_is_not_a_writable_config_field() {
        let commands = json!([{"name":"review","description":"Review"}]);
        assert!(features::validate_action("updateBot", &json!({
            "id":"owner","agentCommands":commands,
        })).is_err());
        assert!(features::public_config(&json!({"agentCommands":commands})).get("agentCommands").is_none());
    }

    #[test]
    fn command_count_is_not_limited_by_the_roster_row_count() {
        let commands: Vec<_> = (0..201)
            .map(|index| json!({"name":format!("command-{index}"),"description":""}))
            .collect();
        let snapshot = Snapshot {
            bots: vec![bot("owner", json!(commands))],
            ..Snapshot::default()
        };
        let projected = project_snapshot(&snapshot);
        assert_eq!(projected["snapshot"]["bots"][0]["config"]["agentCommands"], json!(commands));
        assert_ne!(projected["snapshot"]["bots"][0]["truncated"], true);
    }

    #[test]
    fn bot_byte_budget_keeps_the_whole_list_or_the_existing_stub() {
        let mut snapshot = Snapshot {
            bots: vec![bot("owner", json!([{"name":"review","description":"","hint":"范围"}]))],
            ..Snapshot::default()
        };
        let initial = project_snapshot(&snapshot);
        let initial_size = serde_json::to_vec(&initial["snapshot"]["bots"][0]).unwrap().len();
        let description = "x".repeat(16 * 1024 - initial_size);
        snapshot.bots[0].config["agentCommands"][0]["description"] = json!(description);
        let at_limit = project_snapshot(&snapshot);
        let row = &at_limit["snapshot"]["bots"][0];
        assert_eq!(serde_json::to_vec(row).unwrap().len(), 16 * 1024);
        assert_eq!(row["config"]["agentCommands"], snapshot.bots[0].config["agentCommands"]);
        snapshot.bots[0].config["agentCommands"][0]["description"] = json!(format!("{description}x"));
        let over_limit = project_snapshot(&snapshot);
        assert_eq!(over_limit["snapshot"]["bots"][0], json!({"id":"owner","name":"Fixture","truncated":true}));
    }

    #[test]
    fn roster_budget_keeps_200_ordered_bots_with_their_own_lists() {
        let snapshot = Snapshot {
            bots: (0..201)
                .map(|index| bot(&format!("bot-{index}"), json!([{
                    "name":format!("command-{index}"),"description":"",
                }])))
                .collect(),
            ..Snapshot::default()
        };
        let projected = project_snapshot(&snapshot);
        let rows = projected["snapshot"]["bots"].as_array().unwrap();
        assert_eq!(rows.len(), 200);
        assert_eq!(projected["snapshot"]["truncated"]["bots"], true);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row["id"], format!("bot-{index}"));
            assert_eq!(row["config"]["agentCommands"], snapshot.bots[index].config["agentCommands"]);
        }
    }

    #[test]
    fn poll_budget_omits_bots_as_unknown_and_preserves_receipts() {
        let commands = json!([{"name":"review","description":"x".repeat(12 * 1024)}]);
        let mut snapshot = Snapshot {
            bots: vec![bot("owner", commands.clone())],
            ..Snapshot::default()
        };
        let single = project_snapshot(&snapshot);
        assert_eq!(single["snapshot"]["bots"][0]["config"]["agentCommands"], commands);
        snapshot.bots = (0..200)
            .map(|index| bot(&format!("bot-{index}"), commands.clone()))
            .collect();
        snapshot.send_receipts.insert(1, crate::SendReceipt {
            id: 1,
            bot_id: "bot-0".into(),
            nonce: "fixture".into(),
            entry_id: None,
            outcome: crate::SendOutcome::Unknown,
        });
        let projected = project_snapshot(&snapshot);
        assert!(projected["snapshot"]["bots"].is_null());
        assert_eq!(projected["snapshot"]["truncated"]["budget"], true);
        assert_eq!(projected["snapshot"]["sendReceipts"][0]["outcome"], "Unknown");
        assert!(projected.get("error").is_none());
        assert!(serde_json::to_vec(&projected).unwrap().len() <= POLL_LIMIT);
    }
}

#[cfg(test)]
mod work_projection_tests {
    use super::*;

    #[test]
    fn work_projection_preserves_official_location_and_activity_fields() {
        let config = public_config(&json!({
            "work": [{
                "id": "task-1",
                "status": "working",
                "folder": "/checkout/.codync/worktrees/task-1/project",
                "ownFolder": true,
                "worktree": {
                    "branch": "codync/task-1",
                    "path": "/checkout/.codync/worktrees/task-1",
                    "cwd": "/private/thread-cwd",
                    "left": "present"
                },
                "endedAt": 1234,
                "cwd": "/private/task-cwd",
                "computerOf": "not-a-task-field"
            }]
        }));
        let task = &config["work"][0];

        assert_eq!(task["folder"], "/checkout/.codync/worktrees/task-1/project");
        assert_eq!(task["ownFolder"], true);
        assert_eq!(task["worktree"], json!({
            "branch": "codync/task-1",
            "path": "/checkout/.codync/worktrees/task-1"
        }));
        assert_eq!(task["endedAt"], 1234);
        assert!(task.get("cwd").is_none());
        assert!(task.get("computerOf").is_none());
    }

    #[test]
    fn work_projection_preserves_official_nulls_and_omits_malformed_metadata() {
        let config = public_config(&json!({
            "work": [
                {"id":"task-null","folder":null,"ownFolder":false,"worktree":null,"endedAt":null},
                {"id":"task-partial","folder":42,"ownFolder":"true","worktree":{"branch":"codync/partial"},"endedAt":"later"}
            ]
        }));
        let rows = config["work"].as_array().expect("projected work rows");

        assert_eq!(rows[0]["folder"], Value::Null);
        assert_eq!(rows[0]["ownFolder"], false);
        assert_eq!(rows[0]["worktree"], Value::Null);
        assert_eq!(rows[0]["endedAt"], Value::Null);
        assert!(rows[1].get("folder").is_none());
        assert!(rows[1].get("ownFolder").is_none());
        assert!(rows[1].get("worktree").is_none());
        assert!(rows[1].get("endedAt").is_none());
    }

    #[test]
    fn work_projection_keeps_host_order_and_existing_row_limit() {
        let work: Vec<_> = (0..201)
            .map(|index| json!({"id":format!("task-{index}"),"endedAt":index}))
            .collect();
        let config = public_config(&json!({"work":work}));
        let rows = config["work"].as_array().expect("projected work rows");

        assert_eq!(rows.len(), 200);
        assert_eq!(config["workTruncated"], true);
        assert_eq!(rows[0]["id"], "task-0");
        assert_eq!(rows[199]["id"], "task-199");
    }
}
