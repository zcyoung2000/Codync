use super::*;

pub(super) fn writable(snapshot: &Snapshot, files: bool) -> Result<(), String> {
    if let Some(target) = &snapshot.selected_thread {
        let task =
            thread_actions::task(snapshot, target).ok_or("thread association unavailable")?;
        if task["talk"] != true || files && task["talkFiles"] != true {
            return Err("Host has not granted writing or attachments to this thread".into());
        }
    }
    Ok(())
}

pub(super) fn rows(snapshot: &Snapshot) -> &[crate::Message] {
    if snapshot.selected_thread.is_some() {
        &snapshot.thread_messages
    } else {
        &snapshot.messages
    }
}

pub(super) fn reply(snapshot: &Snapshot, value: &Value) -> Result<Option<Value>, String> {
    if value.is_null() {
        return Ok(None);
    }
    if snapshot.selected_thread.is_some() {
        return Err("official task threads do not accept quotes".into());
    }
    exact(value, &["id", "author", "text", "part", "artifact"])?;
    let id = string(value, "id")?;
    let row = rows(snapshot)
        .iter()
        .find(|row| row.id == id && Some(&row.bot_id) == snapshot.selected_bot.as_ref())
        .filter(|row| row.data["removed"] != true)
        .ok_or("quoted entry is absent from this chat")?;
    if value.get("part").is_some_and(|part| !part.is_boolean()) {
        return Err("invalid quote part flag".into());
    }
    let mut quote = json!({"id":id});
    if value["part"] == true {
        let part = value["text"]
            .as_str()
            .filter(|text| {
                !text.trim().is_empty() && text.len() <= 4096 && row.text.contains(*text)
            })
            .ok_or("selected quote is no longer part of this entry")?;
        quote["part"] = true.into();
        quote["text"] = part.into();
    }
    Ok(Some(quote))
}

pub(super) fn entry_action(method: &str) -> bool {
    matches!(
        method,
        "respondPermission" | "respondDecision" | "steer" | "unqueue"
    )
}

pub(super) fn validate_action(method: &str, body: &Value) -> Result<(), String> {
    let mut allowed = vec!["botId", "taskId", "entryId", "seq", "expectedRev"];
    match method {
        "respondPermission" => allowed.push("optionId"),
        "respondDecision" => allowed.push("option"),
        "steer" | "unqueue" => {}
        _ => return Err("unsupported entry action".into()),
    }
    exact(body, &allowed)?;
    string(body, "botId")?;
    string(body, "entryId")?;
    body["seq"].as_i64().ok_or("entry seq must be an integer")?;
    if let Some(task) = body.get("taskId") {
        if !task.is_string() {
            return Err("invalid task ID".into());
        }
        string(body, "taskId")?;
    }
    if body
        .get("expectedRev")
        .is_some_and(|rev| rev.as_i64().is_none_or(|rev| rev < 0))
    {
        return Err("invalid expected revision".into());
    }
    if method == "respondPermission" {
        match body.get("optionId") {
            Some(Value::Null) => {}
            Some(Value::String(_)) => {
                string(body, "optionId")?;
            }
            _ => return Err("permission must name an option or explicitly deny with null".into()),
        }
    }
    if method == "respondDecision" {
        string(body, "option")?;
    }
    Ok(())
}

pub(super) fn check_action(snapshot: &Snapshot, method: &str, body: &Value) -> Result<(), String> {
    if !entry_action(method) {
        return Ok(());
    }
    let destination = snapshot
        .selected_thread
        .as_ref()
        .map(|thread| thread.thread_id.as_str())
        .or(snapshot.selected_bot.as_deref())
        .ok_or("no selected chat")?;
    let task = snapshot
        .selected_thread
        .as_ref()
        .map(|thread| thread.task_id.as_str());
    if body.get("taskId").and_then(Value::as_str) != task {
        return Err("entry action task identity changed".into());
    }
    let row = rows(snapshot)
        .iter()
        .find(|row| {
            row.id == body["entryId"]
                && row.bot_id == destination
                && Some(row.seq) == body["seq"].as_i64()
                && row.data["removed"] != true
        })
        .ok_or("entry does not belong to the selected chat")?;
    if row.rev != body.get("expectedRev").and_then(Value::as_i64) {
        return Err("entry revision changed or was not supplied".into());
    }
    match method {
        "steer" | "unqueue" => {
            writable(snapshot, false)?;
            if row.kind != "user" || row.data["status"] != "queued" {
                return Err("message is no longer queued".into());
            }
        }
        "respondPermission" => {
            if row.kind != "permission"
                || row.data["status"] != "pending"
                || !row.data["connectionRequest"].is_null()
            {
                return Err(
                    "permission is no longer pending or requires the Remote approval channel"
                        .into(),
                );
            }
            if !body["optionId"].is_null()
                && row.data["options"].as_array().is_none_or(|options| {
                    !options
                        .iter()
                        .any(|option| option["optionId"] == body["optionId"])
                })
            {
                return Err("permission option does not belong to this card".into());
            }
        }
        "respondDecision" => {
            if row.data["decision"] != true
                || row.data["status"] != "pending"
                || row.data["choices"]
                    .as_array()
                    .is_none_or(|choices| !choices.contains(&body["option"]))
            {
                return Err("decision or option is no longer pending".into());
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

pub(super) fn wire(method: &str, body: &Value) -> Value {
    if !entry_action(method) {
        return body.clone();
    }
    let keys: &[&str] = match method {
        "respondPermission" => &["entryId", "optionId"],
        "respondDecision" => &["entryId", "option"],
        _ => &["botId", "taskId", "entryId"],
    };
    Value::Object(
        keys.iter()
            .filter_map(|key| body.get(*key).map(|value| ((*key).into(), value.clone())))
            .collect(),
    )
}
