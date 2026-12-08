use super::*;

pub(super) fn is_action(method: &str) -> bool {
    matches!(
        method,
        "stopWork" | "workFirst" | "workStartAnyway" | "workCutIn" | "retryWork"
    )
}

pub(super) fn validate(method: &str, body: &Value) -> Result<(), String> {
    exact(
        body,
        if method == "workCutIn" {
            &["botId", "taskId", "insteadOf"]
        } else {
            &["botId", "taskId"]
        },
    )?;
    string(body, "botId")?;
    string(body, "taskId")?;
    if body.get("insteadOf").is_some() {
        string(body, "insteadOf")?;
        if body["insteadOf"] == body["taskId"] {
            return Err("a task cannot give way to itself".into());
        }
    }
    Ok(())
}

fn task<'a>(rows: &'a [Value], bot_id: &str, task_id: &str) -> Result<&'a Value, String> {
    let mut matches = rows.iter().filter(|row| row["id"] == task_id);
    let row = matches
        .next()
        .ok_or("task is absent from the owner's current work")?;
    if matches.next().is_some() || row.get("botId").is_some_and(|owner| owner != bot_id) {
        return Err("task owner or identity is ambiguous".into());
    }
    Ok(row)
}

pub(super) fn check(snapshot: &Snapshot, method: &str, body: &Value) -> Result<(), String> {
    validate(method, body)?;
    if !snapshot.online {
        return Err("Host is offline; no work action sent".into());
    }
    let bot_id = body["botId"].as_str().ok_or("missing owner")?;
    let task_id = body["taskId"].as_str().ok_or("missing task")?;
    let mut owners = snapshot.bots.iter().filter(|bot| bot.id == bot_id);
    let owner = owners.next().ok_or("work owner is absent from this Runtime")?;
    if owners.next().is_some() || owner.config["offline"] == true || owner.config["deleted"] == true {
        return Err("work owner is ambiguous or unavailable".into());
    }
    let rows = owner.config["work"]
        .as_array()
        .ok_or("owner has no current work projection")?;
    let target = task(rows, bot_id, task_id)?;
    let eligible = match method {
        "stopWork" => matches!(
            target["status"].as_str(),
            Some("waiting" | "working" | "needsYou")
        ),
        "workFirst" | "workStartAnyway" | "workCutIn" => target["status"] == "waiting",
        "retryWork" => {
            matches!(target["status"].as_str(), Some("failed" | "stopped"))
                && (target["source"].is_null() || target["source"]["kind"] == "routine")
        }
        _ => false,
    };
    if !eligible {
        return Err("work status or source no longer permits this action".into());
    }
    if let Some(giver_id) = body["insteadOf"].as_str() {
        let giver = task(rows, bot_id, giver_id)?;
        if !matches!(giver["status"].as_str(), Some("working" | "needsYou"))
            || !giver["source"].is_null()
            || giver["seat"] != true
            || giver["origin"] != "bot"
        {
            return Err("only the same Bot's own live seated task can give way".into());
        }
    }
    Ok(())
}

pub(super) fn receipt(value: &Value) -> Result<(Value, &'static str), String> {
    exact(value, &[])?;
    Ok((json!({}), "accepted"))
}

pub(super) fn uncertain_http_error(method: &str, status: u16) -> bool {
    matches!(method, "stopWork" | "workCutIn" | "retryWork") && matches!(status, 400 | 409)
}
