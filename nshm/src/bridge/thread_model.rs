use super::*;

#[cfg(test)]
mod tests;

pub(super) fn validate_model(model: &Value) -> Result<(), String> {
    exact(model, &["id", "options"])?;
    match model.get("id") {
        Some(Value::Null) => {}
        Some(Value::String(id)) if id.len() <= 200 && !id.chars().any(char::is_control) => {}
        _ => return Err("model id must be null or a bounded string".into()),
    }
    let options = model["options"]
        .as_object()
        .filter(|options| options.len() <= 100)
        .ok_or("model options must be a bounded string map")?;
    for (key, value) in options {
        if key.is_empty() || key.len() > 200 || key.chars().any(char::is_control) {
            return Err("invalid model option name".into());
        }
        if value
            .as_str()
            .is_none_or(|text| text.len() > 200 || text.chars().any(char::is_control))
        {
            return Err("invalid model option value".into());
        }
    }
    Ok(())
}

pub(super) fn validate_action(body: &Value) -> Result<(), String> {
    exact(body, &["botId", "taskId", "model"])?;
    string(body, "botId")?;
    string(body, "taskId")?;
    validate_model(&body["model"])
}

pub(super) fn check(snapshot: &Snapshot, body: &Value) -> Result<(), String> {
    let target = snapshot
        .selected_thread
        .as_ref()
        .filter(|target| body["botId"] == target.bot_id && body["taskId"] == target.task_id)
        .ok_or("model change requires this exact selected thread")?;
    let task = thread_actions::task(snapshot, target)
        .ok_or("model change task no longer belongs to this thread")?;
    if task["talk"] != true || !task["source"].is_null() {
        return Err("Host has not granted editing this thread".into());
    }
    validate_model(&task["model"])
        .map_err(|_| "Host has not exposed a switchable model for this thread".into())
}

pub(super) fn receipt(value: &Value) -> Result<(Value, &'static str), String> {
    exact(value, &["agentChanged", "loginChanged"])?;
    if value["agentChanged"] != false || value["loginChanged"] != false {
        return Err("model-only switch requires both unchanged agent/login flags".into());
    }
    Ok((
        json!({"agentChanged":false,"loginChanged":false}),
        "accepted",
    ))
}
