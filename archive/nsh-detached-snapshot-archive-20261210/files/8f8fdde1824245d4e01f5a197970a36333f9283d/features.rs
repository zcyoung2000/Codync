use super::*;
use std::io::Read as _;

mod schema;
#[cfg(test)]
mod tests;

pub(super) fn bot_scoped(method: &str, body: &Value) -> bool {
    schema::bot_scoped(method, body)
}
pub(super) fn public_config(value: &Value) -> Value {
    schema::public_config(value)
}
pub(super) fn validate_action(method: &str, body: &Value) -> Result<(), String> {
    schema::validate_action(method, body)
}
pub(super) fn validate_read(method: &str, body: &Value) -> Result<(), String> {
    schema::validate_read(method, body)
}
pub(super) fn workflow_method(method: &str) -> bool {
    schema::workflow_method(method)
}

pub(super) fn read_scope(method: &str, body: &Value) -> Value {
    if bot_scoped(method, body) {
        json!({"kind":"bot","botId":body["botId"]})
    } else if workflow_method(method) && method != "workflows" {
        json!({"kind":"workflow","id":body["id"],"runId":body["runId"],"versionId":body["versionId"]})
    } else {
        json!({"kind":"global"})
    }
}

pub(super) fn context(snapshot: &Value, scoped: bool) -> Value {
    if scoped {
        selection_context(snapshot)
    } else {
        json!({"online":snapshot["online"]})
    }
}

pub(super) fn current_context(snapshot: &Snapshot, scoped: bool) -> Value {
    if scoped {
        runtime_context(snapshot)
    } else {
        json!({"online":snapshot.online})
    }
}

pub(super) fn scope(method: &str, body: &Value) -> String {
    let family = match method {
        "createBot" => "roster",
        "updateBot" | "deleteBot" | "stop" | "renameWork" | "dropWork" | "startWork"
        | "saveRoutine" | "setRoutineEnabled" | "deleteRoutine" | "runRoutine"
        | "cancelFollowUp" => "bot",
        "createWorkflow" => "workflowList",
        "renameWorkflow"
        | "deleteWorkflow"
        | "setWorkflowEnabled"
        | "saveWorkflowGraph"
        | "saveWorkflowScript"
        | "restoreWorkflowVersion"
        | "startWorkflowRun"
        | "runWorkflowStep"
        | "stopWorkflowRun"
        | "retryWorkflowStep"
        | "decideWorkflowStep" => "workflows",
        "setUsageShown" | "setUsageOrder" => "usage",
        "networkCreate" | "networkJoin" | "networkInvite" | "networkLeave" => "network",
        "agentAuth" => "agentAuth",
        _ => "extensions",
    };
    let target = match family {
        "bot" => body.get("botId").or_else(|| body.get("id")).cloned(),
        "agentAuth" => Some(json!([body["backend"], body["loginProfile"]])),
        _ => None,
    };
    json!([family, target]).to_string()
}

pub(super) fn action_identity(job: &Job) -> Value {
    let body = &job.payload["body"];
    let target: serde_json::Map<_, _> = [
        "botId",
        "id",
        "taskId",
        "versionId",
        "requestId",
        "nodeId",
        "runId",
        "stepId",
        "baseRevision",
        "backend",
        "loginProfile",
        "network",
    ]
    .iter()
    .filter_map(|key| body.get(*key).map(|value| ((*key).into(), value.clone())))
    .collect();
    json!({"method":job.payload["method"],"scope":scope(job.payload["method"].as_str().unwrap_or_default(), body),"target":target})
}

pub(super) fn run(shared: Arc<Shared>, receiver: mpsc::Receiver<Job>) {
    loop {
        match receiver.recv_timeout(Duration::from_millis(25)) {
            Ok(job) => {
                drop(shared.admission.lock().expect("bridge admission"));
                let mut result = execute(&shared, &job);
                let identity = command_identity(&job);
                for key in [
                    "command",
                    "generation",
                    "botId",
                    "context",
                    "method",
                    "scope",
                    "target",
                ] {
                    if let Some(value) = identity.get(key) {
                        result[key] = value.clone();
                    }
                }
                result["pending"] = false.into();
                shared
                    .results
                    .lock()
                    .expect("bridge commands")
                    .insert(job.id, result);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if !shared.closed.load(Ordering::Acquire) => {}
            Err(_) => break,
        }
    }
}

fn result(outcome: &str, message: &str) -> Value {
    json!({"ok":true,"kind":"featureAction","outcome":outcome,"message":message})
}

fn check(shared: &Shared, job: &Job, runtime: &Runtime) -> Result<(), String> {
    if shared.closed.load(Ordering::Acquire)
        || job.generation != shared.generation.load(Ordering::Acquire)
    {
        return Err("Session closed or epoch changed before dispatch".into());
    }
    let scoped = bot_scoped(
        job.payload["method"].as_str().unwrap_or_default(),
        &job.payload["body"],
    );
    let snapshot = runtime.snapshot();
    if !snapshot.online || job.context.as_ref() != Some(&current_context(&snapshot, scoped)) {
        return Err("captured Runtime context changed before dispatch".into());
    }
    if scoped {
        let body = &job.payload["body"];
        let owner = body
            .get("botId")
            .or_else(|| body.get("id"))
            .and_then(Value::as_str);
        if shared.selecting.load(Ordering::Acquire)
            || owner != snapshot.selected_bot.as_deref()
            || !snapshot
                .bots
                .iter()
                .any(|row| Some(row.id.as_str()) == owner)
        {
            return Err("selected owner changed or unavailable".into());
        }
        if matches!(job.payload["method"].as_str(), Some("stop"))
            && snapshot.selected_thread.is_some()
        {
            return Err("thread stop uses the identity-bound chat stop command".into());
        }
        if matches!(
            job.payload["method"].as_str(),
            Some("renameWork" | "dropWork" | "startWork")
        ) && crate::thread_actions::task_by_id(
            &snapshot,
            owner.unwrap_or_default(),
            body["taskId"].as_str().unwrap_or_default(),
        )
        .is_none()
        {
            return Err("task does not belong to the selected Bot".into());
        }
    }
    Ok(())
}

fn execute(shared: &Shared, job: &Job) -> Value {
    if Instant::now() >= job.deadline {
        return result("notSent", "Action expired in queue; no retry");
    }
    let Some((runtime, config)) = shared
        .runtime
        .lock()
        .expect("bridge runtime")
        .as_ref()
        .cloned()
    else {
        return result("notSent", "Connect explicitly before this action");
    };
    if let Err(message) = check(shared, job, &runtime) {
        return result("notSent", &message);
    }
    let method = job.payload["method"].as_str().expect("validated method");
    let body = &job.payload["body"];
    let deadline = job.deadline;
    if workflow_method(method) {
        match super::reads::bounded_call(&config, "hello", json!({}), deadline) {
            Ok(value) if value["workflows"] == true => {}
            _ => {
                return result(
                    "notSent",
                    "Host workflow capability unavailable; no mutation sent",
                );
            }
        }
    }
    if let Err(message) = check(shared, job, &runtime) {
        return result("notSent", &message);
    }
    match call(&config, method, body.clone(), deadline, || {
        check(shared, job, &runtime)
    }) {
        Ok(value) => match schema::action_value(method, body, &value) {
            Ok((value, evidence)) => {
                if serde_json::to_vec(&value).map_or(true, |bytes| bytes.len() > 64 * 1024) {
                    return result(
                        "unknown",
                        "Canonical action result exceeds the receipt budget; do not retry automatically",
                    );
                }
                let conflict = value["conflict"] == true || value["ok"] == false;
                let mut answer = result(
                    if conflict { "failed" } else { "succeeded" },
                    if conflict {
                        "Host refused the change; draft retained"
                    } else {
                        "Host returned this request's result"
                    },
                );
                answer["value"] = value;
                answer["evidence"] =
                    json!({"kind":evidence,"method":method,"scope":scope(method,body)});
                answer
            }
            Err(_) => result(
                "unknown",
                "Host response identity or schema could not be confirmed; do not retry automatically",
            ),
        },
        Err((outcome, message)) => result(outcome, &message),
    }
}

fn call(
    config: &Config,
    method: &str,
    body: Value,
    deadline: Instant,
    before_send: impl FnOnce() -> Result<(), String>,
) -> Result<Value, (&'static str, String)> {
    let not_sent = |message: &str| ("notSent", message.to_owned());
    let endpoint = crate::remote::endpoint(&config.base_url)
        .map_err(|_| not_sent("Invalid local Host address"))?;
    if !crate::remote::loopback(&endpoint) {
        return Err(not_sent("Local Host must use loopback"));
    }
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .filter(|time| !time.is_zero())
        .ok_or_else(|| not_sent("Action expired before dispatch"))?;
    let token =
        crate::read_token(config).ok_or_else(|| not_sent("Local authentication unavailable"))?;
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(remaining)
        .connect_timeout(remaining.min(Duration::from_secs(3)))
        .build()
        .map_err(|_| not_sent("Action client unavailable"))?;
    before_send().map_err(|message| ("notSent", message))?;
    let response = client
        .post(
            endpoint
                .join(&format!("api/{method}"))
                .map_err(|_| not_sent("Invalid action endpoint"))?,
        )
        .bearer_auth(token)
        .json(&body)
        .send()
        .map_err(|_| {
            (
                "unknown",
                "Host action transport ended without a verified receipt".into(),
            )
        })?;
    let status = response.status();
    const MAX: usize = 4 * 1024 * 1024;
    if response
        .content_length()
        .is_some_and(|size| size > MAX as u64)
    {
        return Err(("unknown", "Host action response exceeded budget".into()));
    }
    let mut bytes = Vec::new();
    response
        .take(MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ("unknown", "Host action receipt incomplete".into()))?;
    if bytes.len() > MAX {
        return Err(("unknown", "Host action response exceeded budget".into()));
    }
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| ("unknown", "Host action receipt malformed".into()))?;
    if !status.is_success() {
        return Err((
            if status.is_client_error() {
                "failed"
            } else {
                "unknown"
            },
            format!(
                "Host action returned HTTP {}; no automatic retry",
                status.as_u16()
            ),
        ));
    }
    if !value.is_object() {
        return Err(("unknown", "Host action receipt is not an object".into()));
    }
    Ok(value)
}

pub(super) fn read_value(method: &str, body: &Value, value: &Value) -> Result<Value, String> {
    schema::read_value(method, body, value)
}
