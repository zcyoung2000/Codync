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
        return Some(json!([]));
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
mod work_projection_tests {
    use super::*;

    #[test]
    fn agent_command_projection_keeps_only_documented_fields_and_order() {
        let config = public_config(&json!({
            "agentCommands": [
                {"name":"review","description":"Inspect changes","hint":"Check tests","private":"drop"},
                {"name":"refactor","description":"Improve structure"}
            ]
        }));

        assert_eq!(config["agentCommands"], json!([
            {"name":"review","description":"Inspect changes","hint":"Check tests"},
            {"name":"refactor","description":"Improve structure"}
        ]));
    }

    #[test]
    fn agent_command_projection_defaults_legacy_and_group_bots_to_empty() {
        assert_eq!(public_config(&json!({}))["agentCommands"], json!([]));
        assert_eq!(public_config(&json!({
            "kind":"group",
            "agentCommands":[{"name":"member-command","description":"Not group-owned"}]
        }))["agentCommands"], json!([]));
    }

    #[test]
    fn malformed_agent_command_list_is_omitted_as_a_whole() {
        let config = public_config(&json!({
            "agentCommands": [
                {"name":"valid","description":"Must not leak as a prefix"},
                {"name":"invalid","description":5}
            ]
        }));

        assert!(config.get("agentCommands").is_none());
        assert_eq!(agent_commands(&json!({"agentCommands":null})), None);
        assert_eq!(agent_commands(&json!({"agentCommands":[{"name":"x","description":"x","hint":false}]})), None);
    }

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
