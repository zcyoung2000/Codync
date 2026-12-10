use super::*;

fn text(value: &Value, max: usize, empty: bool) -> Result<(), String> {
    if value.as_str().is_some_and(|value| {
        value.len() <= max && (empty || !value.trim().is_empty()) && !value.contains('\0')
    }) {
        Ok(())
    } else {
        Err("invalid string field".into())
    }
}

fn integer(value: &Value, minimum: i64, maximum: i64) -> Result<(), String> {
    value
        .as_i64()
        .filter(|value| (minimum..=maximum).contains(value))
        .map(|_| ())
        .ok_or("integer outside budget".into())
}

fn strings(value: &Value, max: usize) -> Result<(), String> {
    let rows = value
        .as_array()
        .filter(|rows| rows.len() <= max)
        .ok_or("invalid string list")?;
    for row in rows {
        text(row, 4096, false)?;
    }
    Ok(())
}

fn string_map(value: &Value) -> Result<(), String> {
    let object = value
        .as_object()
        .filter(|object| object.len() <= 100)
        .ok_or("invalid string map")?;
    for (key, value) in object {
        text(&json!(key), 200, false)?;
        text(value, 4096, true)?;
    }
    Ok(())
}

fn optional(
    body: &Value,
    key: &str,
    check: impl FnOnce(&Value) -> Result<(), String>,
) -> Result<(), String> {
    if let Some(value) = body.get(key) {
        check(value)?;
    }
    Ok(())
}

fn required(body: &Value, keys: &[&str]) -> Result<(), String> {
    if keys.iter().any(|key| body.get(key).is_none()) {
        return Err("missing required fields".into());
    }
    Ok(())
}

fn shape(body: &Value, fields: &[&str], required_fields: &[&str]) -> Result<(), String> {
    exact(body, fields)?;
    required(body, required_fields)
}

fn bounded_data(value: &Value, depth: usize) -> Result<(), String> {
    if depth > 8 {
        return Err("nested data too deep".into());
    }
    match value {
        Value::Array(rows) => {
            if rows.len() > 500 {
                return Err("nested array exceeds budget".into());
            }
            for row in rows {
                bounded_data(row, depth + 1)?;
            }
        }
        Value::Object(fields) => {
            if fields.len() > 100 {
                return Err("nested object exceeds budget".into());
            }
            for (key, value) in fields {
                if key.len() > 200 {
                    return Err("nested key exceeds budget".into());
                }
                bounded_data(value, depth + 1)?;
            }
        }
        Value::String(value) if value.len() > 32_000 => {
            return Err("nested string exceeds budget".into());
        }
        _ => {}
    }
    Ok(())
}

fn triggers(value: &Value) -> Result<(), String> {
    let rows = value
        .as_array()
        .filter(|rows| rows.len() <= 20)
        .ok_or("invalid triggers")?;
    for row in rows {
        match row["type"].as_str() {
            Some("interval") => {
                shape(row, &["type", "seconds"], &["seconds"])?;
                integer(&row["seconds"], 1, 31_536_000)?;
            }
            Some("once") => {
                shape(row, &["type", "at"], &["at"])?;
                integer(&row["at"], 0, i64::MAX)?;
            }
            Some("webhook") => shape(row, &["type"], &[])?,
            Some("cron") => {
                shape(
                    row,
                    &["type", "expression", "timeZone"],
                    &["expression", "timeZone"],
                )?;
                text(&row["expression"], 200, false)?;
                text(&row["timeZone"], 200, false)?;
            }
            Some("event") => {
                shape(
                    row,
                    &["type", "source", "event", "filters"],
                    &["source", "event"],
                )?;
                text(&row["source"], 200, false)?;
                text(&row["event"], 200, false)?;
                optional(row, "filters", string_map)?;
            }
            _ => return Err("unsupported trigger type".into()),
        }
    }
    Ok(())
}

fn schedule(value: &Value) -> Result<(), String> {
    shape(
        value,
        &[
            "kind",
            "amount",
            "unit",
            "calendarStyle",
            "weekday",
            "selectedDays",
            "monthDay",
            "minuteStep",
            "hour",
            "minute",
            "at",
            "expression",
            "zone",
            "original",
        ],
        &["kind"],
    )?;
    for key in ["kind", "amount", "calendarStyle", "expression", "zone"] {
        optional(value, key, |value| text(value, 200, true))?;
    }
    for key in [
        "unit",
        "weekday",
        "monthDay",
        "minuteStep",
        "hour",
        "minute",
        "at",
    ] {
        optional(value, key, |value| integer(value, 0, i64::MAX))?;
    }
    optional(value, "selectedDays", |value| {
        let rows = value
            .as_array()
            .filter(|rows| rows.len() <= 7)
            .ok_or("invalid weekdays")?;
        for row in rows {
            integer(row, 0, 6)?;
        }
        Ok(())
    })?;
    optional(value, "original", triggers)
}

fn graph(value: &Value) -> Result<(), String> {
    shape(value, &["nodes", "edges", "strokes"], &["nodes", "edges"])?;
    bounded_data(value, 0)?;
    let nodes = value["nodes"]
        .as_array()
        .filter(|rows| rows.len() <= 200)
        .ok_or("invalid graph nodes")?;
    let edges = value["edges"]
        .as_array()
        .filter(|rows| rows.len() <= 500)
        .ok_or("invalid graph edges")?;
    let mut identities = std::collections::BTreeSet::new();
    for node in nodes {
        shape(
            node,
            &["id", "kind", "at", "size", "locked", "fields", "schedule"],
            &["id", "kind", "at", "fields"],
        )?;
        string(node, "id")?;
        if !identities.insert(node["id"].as_str().expect("validated id")) {
            return Err("duplicate graph node".into());
        }
        if ![
            "trigger",
            "prompt",
            "agent",
            "condition",
            "approval",
            "output",
            "text",
            "note",
            "shape",
        ]
        .iter()
        .any(|kind| node["kind"] == *kind)
        {
            return Err("unknown graph node kind".into());
        }
        shape(&node["at"], &["x", "y"], &["x", "y"])?;
        for key in ["x", "y"] {
            if node["at"][key]
                .as_f64()
                .is_none_or(|value| !value.is_finite())
            {
                return Err("invalid graph position".into());
            }
        }
        if !node["fields"].is_object() {
            return Err("graph fields must be an object".into());
        }
        optional(node, "locked", |value| {
            value
                .as_bool()
                .map(|_| ())
                .ok_or("locked must be boolean".into())
        })?;
        optional(node, "schedule", |value| {
            if value.is_null() {
                Ok(())
            } else {
                triggers(&json!([value]))
            }
        })?;
        optional(node, "size", |value| {
            if value.is_null() {
                return Ok(());
            }
            shape(value, &["width", "height"], &["width", "height"])?;
            if ["width", "height"].iter().any(|key| {
                value[key]
                    .as_f64()
                    .is_none_or(|value| !value.is_finite() || value <= 0.0)
            }) {
                return Err("invalid graph size".into());
            }
            Ok(())
        })?;
    }
    for edge in edges {
        shape(
            edge,
            &["id", "from", "to", "type", "branch"],
            &["id", "from", "to", "type"],
        )?;
        string(edge, "id")?;
        if edge["type"] != "text"
            || !edge["branch"].is_null() && edge["branch"] != "yes" && edge["branch"] != "no"
        {
            return Err("invalid graph edge type".into());
        }
        for key in ["from", "to"] {
            if !identities.contains(edge[key].as_str().ok_or("invalid edge node")?) {
                return Err("graph edge names missing node".into());
            }
        }
    }
    optional(value, "strokes", |value| {
        let rows = value
            .as_array()
            .filter(|rows| rows.len() <= 100)
            .ok_or("invalid strokes")?;
        for row in rows {
            shape(
                row,
                &["id", "brush", "color", "width", "points"],
                &["id", "brush", "color", "width", "points"],
            )?;
            for key in ["id", "brush", "color"] {
                string(row, key)?;
            }
            if row["width"]
                .as_f64()
                .is_none_or(|value| !value.is_finite() || value <= 0.0)
            {
                return Err("invalid stroke width".into());
            }
            let points = row["points"].as_array().ok_or("invalid stroke points")?;
            for point in points {
                shape(point, &["x", "y"], &["x", "y"])?;
                for key in ["x", "y"] {
                    if point[key].as_f64().is_none_or(|value| !value.is_finite()) {
                        return Err("invalid stroke point".into());
                    }
                }
            }
        }
        Ok(())
    })
}

pub(super) fn workflow_method(method: &str) -> bool {
    method.to_ascii_lowercase().contains("workflow")
}

pub(super) fn bot_scoped(method: &str, body: &Value) -> bool {
    matches!(
        method,
        "memory"
            | "memoryFile"
            | "library"
            | "readFile"
            | "readArtifact"
            | "readUpload"
            | "routines"
            | "updateBot"
            | "deleteBot"
            | "stop"
            | "renameWork"
            | "dropWork"
            | "startWork"
            | "saveRoutine"
            | "setRoutineEnabled"
            | "deleteRoutine"
            | "runRoutine"
            | "cancelFollowUp"
    ) || method == "olderThreads" && body.get("botId").is_some()
}

pub(super) fn validate_read(method: &str, body: &Value) -> Result<(), String> {
    let (fields, needed): (&[&str], &[&str]) = match method {
        "hello" | "connectors" | "skills" | "credentialLogins" | "networkView" | "workflows"
        | "marketSkills" => (&[], &[]),
        "agentModels" => (&["backend", "loginProfile", "refresh"], &["backend"]),
        "usage" => (&["refresh"], &[]),
        "marketConnectors" => (&["search", "cursor"], &[]),
        "skillDetails" => (&["id", "source"], &[]),
        "routines" => (&["botId"], &["botId"]),
        "routineSchedule" => (&["draft", "triggers", "timeZone"], &[]),
        "workflow" => (&["id", "reveal"], &["id"]),
        "workflowVersions" => (&["id"], &["id"]),
        "workflowVersion" => (&["id", "versionId"], &["id", "versionId"]),
        "workflowRuns" => (&["id", "limit", "before"], &["id"]),
        "workflowRun" => (&["runId"], &["runId"]),
        "olderThreads" => (&["botId", "before"], &[]),
        "agentAuth" => {
            return Err("agentAuth may resume pending chats; use the tracked action seam".into());
        }
        _ => return Err("unsupported read method".into()),
    };
    let mut allowed = fields.to_vec();
    allowed.push("generation");
    shape(body, &allowed, needed)?;
    numeric(body, "generation")?;
    for key in ["id", "versionId", "runId", "botId", "backend"] {
        if body.get(key).is_some() {
            string(body, key)?;
        }
    }
    for key in ["search", "cursor", "timeZone"] {
        optional(body, key, |value| text(value, 4096, true))?;
    }
    optional(body, "source", |value| text(value, 512, false))?;
    optional(body, "loginProfile", |value| {
        if value.is_null() {
            Ok(())
        } else {
            text(value, 512, true)
        }
    })?;
    optional(body, "refresh", |value| {
        value
            .as_bool()
            .map(|_| ())
            .ok_or("refresh must be boolean".into())
    })?;
    if method == "agentModels" && body["refresh"] == true {
        return Err("forced model refresh is not admitted as a read".into());
    }
    optional(body, "reveal", |value| {
        if value == false {
            Ok(())
        } else {
            Err("workflow secret reveal is unavailable".into())
        }
    })?;
    optional(body, "limit", |value| integer(value, 1, 100))?;
    if method == "workflowRuns" {
        optional(body, "before", |value| {
            shape(value, &["startedAt", "id"], &["startedAt", "id"])?;
            integer(&value["startedAt"], 0, i64::MAX)?;
            string(value, "id")?;
            Ok(())
        })?;
    }
    if method == "olderThreads" {
        optional(body, "before", |value| integer(value, 0, i64::MAX))?;
    }
    if method == "skillDetails" && (body.get("id").is_some() == body.get("source").is_some()) {
        return Err("exactly one skill identity is required".into());
    }
    if method == "routineSchedule" {
        if body.get("draft").is_some() == body.get("triggers").is_some() {
            return Err("supply a draft or triggers, not both".into());
        }
        optional(body, "draft", schedule)?;
        optional(body, "triggers", triggers)?;
    }
    Ok(())
}

const BOT_FIELDS: &[&str] = &[
    "name",
    "description",
    "backend",
    "command",
    "loginProfile",
    "cwd",
    "permission",
    "mode",
    "model",
    "modelOptions",
    "fastMode",
    "fallbacks",
    "selfFallbacks",
    "threadAgent",
    "threadFallbacks",
    "pinned",
    "section",
    "hidden",
    "notify",
    "connectors",
    "skills",
    "computer",
    "manageTeam",
    "offeredToNetwork",
    "reachableByAssistants",
    "sharedMemory",
    "harnessMemory",
    "compaction",
    "maxThreads",
    "threadWorktrees",
    "slowNearLimit",
    "projects",
    "worktreeMode",
    "sharedFolders",
    "avatarColor",
    "avatarShape",
    "kind",
    "members",
];

fn fallback(value: &Value) -> Result<(), String> {
    shape(
        value,
        &[
            "backend",
            "command",
            "loginProfile",
            "model",
            "modelOptions",
        ],
        &["backend"],
    )?;
    string(value, "backend")?;
    for key in ["command", "loginProfile", "model"] {
        optional(value, key, |value| {
            if value.is_null() {
                Ok(())
            } else {
                text(value, 4096, true)
            }
        })?;
    }
    optional(value, "modelOptions", string_map)
}

fn config_field(key: &str, value: &Value) -> Result<(), String> {
    match key {
        "name" => text(value, 200, false),
        "description" => text(value, 32_000, true),
        "backend" => text(value, 200, false),
        "command" | "loginProfile" | "cwd" | "mode" | "model" | "section" | "avatarColor"
        | "avatarShape" => {
            if value.is_null() {
                Ok(())
            } else {
                text(value, 4096, true)
            }
        }
        "permission" => {
            if value == "ask" || value == "auto" {
                Ok(())
            } else {
                Err("unsupported permission".into())
            }
        }
        "worktreeMode" => {
            if ["off", "sideBySide", "always"]
                .iter()
                .any(|mode| value == *mode)
            {
                Ok(())
            } else {
                Err("unsupported worktree mode".into())
            }
        }
        "kind" => {
            if value == "agent" || value == "group" {
                Ok(())
            } else {
                Err("unsupported Bot kind".into())
            }
        }
        "modelOptions" => string_map(value),
        "sharedFolders" => {
            let folders = value
                .as_object()
                .filter(|rows| rows.len() <= 100)
                .ok_or("invalid project folders")?;
            for (project, paths) in folders {
                text(&json!(project), 4096, false)?;
                strings(paths, 100)?;
            }
            Ok(())
        }
        "threadAgent" => {
            if value.is_null() {
                Ok(())
            } else {
                fallback(value)
            }
        }
        "fallbacks" | "threadFallbacks" => {
            let rows = value
                .as_array()
                .filter(|rows| rows.len() <= 20)
                .ok_or("invalid fallback chain")?;
            for row in rows {
                fallback(row)?;
            }
            Ok(())
        }
        "connectors" | "skills" | "projects" | "members" => strings(value, 100),
        "sharedMemory" => {
            if value.is_null() {
                Ok(())
            } else {
                value
                    .as_bool()
                    .map(|_| ())
                    .ok_or("sharedMemory must be bool/null".into())
            }
        }
        "harnessMemory" | "notify" => {
            if value.is_null() {
                Ok(())
            } else {
                value
                    .as_bool()
                    .map(|_| ())
                    .ok_or("expected boolean or null".into())
            }
        }
        "maxThreads" => {
            if value.is_null() {
                Ok(())
            } else {
                integer(value, 1, 6)
            }
        }
        "compaction" => {
            if value.is_null() || value == "early" || value == "off" {
                Ok(())
            } else {
                integer(value, 1, i64::MAX)
            }
        }
        _ => value
            .as_bool()
            .map(|_| ())
            .ok_or("configuration flag must be boolean".into()),
    }
}

pub(super) fn validate_action(method: &str, body: &Value) -> Result<(), String> {
    let (fields, needed): (&[&str], &[&str]) = match method {
        "createBot" | "updateBot" => {
            let mut fields = BOT_FIELDS.to_vec();
            if method == "updateBot" {
                fields.push("id");
            }
            shape(
                body,
                &fields,
                if method == "updateBot" {
                    &["id"]
                } else {
                    &["name"]
                },
            )?;
            if method == "updateBot" {
                string(body, "id")?;
            } else if body["kind"] != "group" {
                string(body, "backend")?;
            }
            for (key, value) in body.as_object().expect("validated object") {
                if key != "id" {
                    config_field(key, value)?;
                }
            }
            if body["kind"] == "group"
                && body["members"]
                    .as_array()
                    .is_none_or(|members| members.len() < 2)
            {
                return Err("group needs at least two members".into());
            }
            return Ok(());
        }
        "deleteBot" | "stop" => (&["botId"], &["botId"]),
        "renameWork" => (&["botId", "taskId", "title"], &["botId", "taskId", "title"]),
        "dropWork" => (&["botId", "taskId"], &["botId", "taskId"]),
        "startWork" => {
            return Err(
                "official Host has no startWork method; use a separately reviewed thread action"
                    .into(),
            );
        }
        "saveRoutine" => (
            &[
                "botId",
                "id",
                "name",
                "instruction",
                "triggers",
                "enabled",
                "timeoutSeconds",
                "folder",
            ],
            &["botId", "name", "instruction", "triggers"],
        ),
        "setRoutineEnabled" => (&["botId", "id", "enabled"], &["botId", "id", "enabled"]),
        "deleteRoutine" | "runRoutine" | "cancelFollowUp" => (&["botId", "id"], &["botId", "id"]),
        "createWorkflow" => (&["title", "graph", "script", "triggers"], &["title"]),
        "renameWorkflow" => (&["id", "title"], &["id", "title"]),
        "deleteWorkflow" => (&["id"], &["id"]),
        "setWorkflowEnabled" => (&["id", "enabled"], &["id", "enabled"]),
        "saveWorkflowGraph" => (
            &["id", "baseRevision", "graph"],
            &["id", "baseRevision", "graph"],
        ),
        "saveWorkflowScript" => (
            &["id", "baseRevision", "script", "triggers"],
            &["id", "baseRevision"],
        ),
        "restoreWorkflowVersion" => (&["id", "versionId"], &["id", "versionId"]),
        "startWorkflowRun" => (
            &["id", "requestId", "fromNodeId", "input"],
            &["id", "requestId"],
        ),
        "runWorkflowStep" => (
            &["id", "nodeId", "requestId"],
            &["id", "nodeId", "requestId"],
        ),
        "stopWorkflowRun" => (&["runId"], &["runId"]),
        "retryWorkflowStep" => (&["stepId"], &["stepId"]),
        "decideWorkflowStep" => (&["stepId", "approved"], &["stepId", "approved"]),
        "setUsageShown" => (&["id", "shown"], &["id", "shown"]),
        "setUsageOrder" => (&["ids"], &["ids"]),
        "networkCreate" => (&["network", "name", "connector"], &[]),
        "networkJoin" => (&["network", "name", "connector", "invite"], &["invite"]),
        "networkInvite" | "networkLeave" => (&["network"], &["network"]),
        "credentialRemoveLogin" | "removeConnector" | "removeSkill" => (&["id"], &["id"]),
        "importConnectors" => (&["config"], &["config"]),
        "installConnector" => {
            if body.get("registryName").is_some() {
                shape(
                    body,
                    &["registryName", "option", "inputs"],
                    &["registryName", "option", "inputs"],
                )?;
                string(body, "registryName")?;
                string(body, "option")?;
                return string_map(&body["inputs"]);
            }
            shape(
                body,
                &["name", "command", "url", "env", "headers"],
                &["name"],
            )?;
            text(&body["name"], 200, false)?;
            let command = body["command"]
                .as_str()
                .filter(|value| !value.trim().is_empty());
            let url = body["url"]
                .as_str()
                .filter(|value| !value.trim().is_empty());
            if command.is_some() == url.is_some() {
                return Err("one connector command or URL is required".into());
            }
            if let Some(command) = command {
                text(&json!(command), 4096, false)?;
            }
            if let Some(url) = url {
                let parsed = url::Url::parse(url).map_err(|_| "invalid connector URL")?;
                if parsed.scheme() != "https"
                    || !parsed.username().is_empty()
                    || parsed.password().is_some()
                {
                    return Err("connector URL requires HTTPS without userinfo".into());
                }
            }
            optional(body, "env", string_map)?;
            optional(body, "headers", string_map)?;
            return Ok(());
        }
        "installSkill" => {
            if body.get("source").is_some() {
                (&["source"], &["source"])
            } else {
                (
                    &["name", "description", "instructions"],
                    &["name", "description", "instructions"],
                )
            }
        }
        "agentAuth" => (&["backend", "loginProfile"], &["backend"]),
        _ => return Err("unsupported action method".into()),
    };
    shape(body, fields, needed)?;
    for key in [
        "botId",
        "id",
        "taskId",
        "versionId",
        "requestId",
        "nodeId",
        "runId",
        "stepId",
        "backend",
    ] {
        if body.get(key).is_some() {
            string(body, key)?;
        }
    }
    for key in ["enabled", "shown", "approved"] {
        optional(body, key, |value| {
            value.as_bool().map(|_| ()).ok_or("expected boolean".into())
        })?;
    }
    for key in ["title", "name"] {
        optional(body, key, |value| {
            if method.starts_with("network") {
                if value.is_null() {
                    Ok(())
                } else {
                    text(value, 200, true)
                }
            } else {
                text(value, 200, false)
            }
        })?;
    }
    for key in [
        "instruction",
        "instructions",
        "description",
        "input",
        "config",
    ] {
        optional(body, key, |value| {
            text(value, 32_000, key == "description" || key == "input")
        })?;
    }
    for key in ["network", "connector", "folder", "loginProfile"] {
        optional(body, key, |value| {
            if value.is_null() {
                Ok(())
            } else {
                text(value, 4096, true)
            }
        })?;
    }
    optional(body, "script", |value| {
        if value.is_null() {
            Ok(())
        } else {
            text(value, 32_000, true)
        }
    })?;
    optional(body, "source", |value| text(value, 512, false))?;
    optional(body, "invite", |value| text(value, 4096, false))?;
    optional(body, "ids", |value| strings(value, 100))?;
    optional(body, "baseRevision", |value| integer(value, 0, i64::MAX))?;
    optional(body, "timeoutSeconds", |value| integer(value, 1, 86_400))?;
    optional(body, "graph", |value| {
        if value.is_null() && method == "createWorkflow" {
            Ok(())
        } else {
            graph(value)
        }
    })?;
    optional(body, "triggers", |value| {
        if method == "saveRoutine" {
            triggers(value)
        } else if value.is_null() {
            Ok(())
        } else if value.is_array() {
            graph(&json!({"nodes":value,"edges":[]}))
        } else {
            graph(value)
        }
    })?;
    if method == "saveRoutine" && body["triggers"].as_array().is_none_or(Vec::is_empty) {
        return Err("routine needs a trigger".into());
    }
    Ok(())
}

pub(super) fn public_config(config: &Value) -> Value {
    let mut output = serde_json::Map::new();
    for key in BOT_FIELDS {
        if let Some(value) = config.get(*key) {
            if (*key == "harnessMemory" && value.is_null()) || config_field(key, value).is_ok() {
                output.insert((*key).into(), value.clone());
            }
        }
    }
    for key in [
        "harnessMemoryShared",
        "managedWorkspace",
        "archived",
        "deleted",
        "offline",
        "isGroup",
    ] {
        if let Some(value) = config
            .get(key)
            .filter(|value| value.is_boolean() || value.is_null())
        {
            output.insert(key.into(), value.clone());
        }
    }
    for key in ["memoryRev", "rev"] {
        if let Some(value) = config
            .get(key)
            .filter(|value| value.as_i64().is_some_and(|value| value >= 0))
        {
            output.insert(key.into(), value.clone());
        }
    }
    Value::Object(output)
}

fn pick(value: &Value, fields: &[&str]) -> Value {
    Value::Object(
        fields
            .iter()
            .filter_map(|key| value.get(*key).map(|value| ((*key).into(), value.clone())))
            .collect(),
    )
}

fn rows(value: &Value, fields: &[&str]) -> Result<Value, String> {
    let rows = value
        .as_array()
        .filter(|rows| rows.len() <= 1000)
        .ok_or("invalid or oversized public list")?;
    Ok(rows.iter().map(|row| pick(row, fields)).collect())
}

pub(super) fn read_value(method: &str, body: &Value, value: &Value) -> Result<Value, String> {
    if !value.is_object() {
        return Err("Host returned a non-object".into());
    }
    let list_fields: &[&str] = match method {
        "hello" => &["backends"],
        "connectors" | "skills" | "credentialLogins" | "marketConnectors" | "marketSkills" => &["items"],
        "usage" => &["providers", "services"],
        "networkView" => &["networks"],
        "routines" => &["routines", "runs", "followUps"],
        "routineSchedule" => &["triggers"],
        "workflows" => &["workflows"],
        "workflowVersions" => &["versions"],
        "workflowRuns" => &["runs"],
        "olderThreads" => &["threads"],
        _ => &[],
    };
    for field in list_fields {
        if value[field].as_array().is_none_or(|rows| rows.len() > 1000) {
            return Err("Host public list missing or exceeds budget".into());
        }
    }
    if method == "hello" { string(value, "version")?; }
    if method == "routineSchedule" && (!value["draft"].is_object() || !value["summary"].is_string()) {
        return Err("Host schedule preview missing".into());
    }
    if method == "workflowVersion" && !value["graph"].is_object() {
        return Err("Host workflow version graph missing".into());
    }
    if method == "agentModels" && !value["models"].is_array() {
        return Err("Host model catalog missing".into());
    }
    let result = match method {
        "hello" => {
            let mut output = pick(
                value,
                &[
                    "version",
                    "minApp",
                    "schema",
                    "name",
                    "os",
                    "workflows",
                    "startThread",
                    "renameThreads",
                    "routineFolder",
                    "projects",
                    "unlimitedThreads",
                    "threadModel",
                    "threadFiles",
                    "threadPlace",
                    "threadFolders",
                    "threadAgent",
                    "autoOrder",
                    "threadKeepDays",
                ],
            );
            output["backends"] = rows(
                &value["backends"],
                &[
                    "id",
                    "name",
                    "description",
                    "available",
                    "installed",
                    "signedIn",
                    "detail",
                    "loginProfiles",
                    "models",
                    "options",
                ],
            )?;
            output
        }
        "credentialLogins" => json!({"items":rows(&value["items"],&["id","site","username"])?}),
        "connectors" => {
            json!({"items":rows(&value["items"],&["id","name","description","registryName","kind","command","url","keys","auth","canSignIn"])?})
        }
        "skills" => json!({"items":rows(&value["items"],&["id","name","description","source"])?}),
        "skillDetails" => {
            text(&value["markdown"], 300 * 1024, true)?;
            pick(value, &["markdown"])
        }
        "agentModels" => pick(
            value,
            &[
                "models",
                "currentModelId",
                "options",
                "mode",
                "modes",
                "error",
            ],
        ),
        "usage" => pick(value, &["providers", "services"]),
        "networkView" => pick(
            value,
            &[
                "joined",
                "networks",
                "sessions",
                "assistants",
                "assistantsAvailable",
                "cloudAssistants",
                "accessRules",
            ],
        ),
        "marketConnectors" | "marketSkills" => pick(value, &["items", "nextCursor"]),
        "routines" => pick(value, &["routines", "runs", "followUps"]),
        "routineSchedule" => pick(
            value,
            &["draft", "triggers", "summary", "warning", "nextRunAt"],
        ),
        "workflows" => pick(value, &["workflows"]),
        "workflow" => {
            if value["workflow"]["id"] != body["id"] {
                return Err("workflow owner mismatch".into());
            }
            pick(value, &["workflow"])
        }
        "workflowVersions" => pick(value, &["versions"]),
        "workflowVersion" => pick(value, &["graph", "script"]),
        "workflowRuns" => pick(value, &["runs", "hasMore"]),
        "workflowRun" => {
            if value["run"]["id"] != body["runId"] {
                return Err("run identity mismatch".into());
            }
            pick(value, &["run"])
        }
        "olderThreads" => pick(value, &["threads", "more"]),
        _ => return Err("unsupported public result".into()),
    };
    if serde_json::to_vec(&result)
        .map_err(|_| "invalid public JSON")?
        .len()
        > 4 * 1024 * 1024
    {
        return Err("public result budget exceeded".into());
    }
    Ok(result)
}

pub(super) fn action_value(
    method: &str,
    body: &Value,
    value: &Value,
) -> Result<(Value, &'static str), String> {
    let answer = match method {
        "createBot" | "updateBot" => {
            let bot = &value["bot"];
            string(bot, "id")?;
            if method == "updateBot" && bot["id"] != body["id"] {
                return Err("Bot receipt owner mismatch".into());
            }
            let mut public = public_config(bot);
            public["id"] = bot["id"].clone();
            json!({"bot":public})
        }
        "saveRoutine" | "setRoutineEnabled" => {
            if value["routine"]["botId"] != body["botId"]
                || body.get("id").is_some() && value["routine"]["id"] != body["id"]
            {
                return Err("Routine receipt owner mismatch".into());
            }
            string(&value["routine"], "id")?;
            pick(value, &["routine"])
        }
        "createWorkflow"
        | "renameWorkflow"
        | "setWorkflowEnabled"
        | "saveWorkflowGraph"
        | "saveWorkflowScript"
        | "restoreWorkflowVersion" => {
            string(&value["workflow"], "id")?;
            if method != "createWorkflow" && value["workflow"]["id"] != body["id"] {
                return Err("Workflow receipt owner mismatch".into());
            }
            pick(value, &["workflow", "ok", "revision", "conflict"])
        }
        "startWorkflowRun" => {
            if value["run"]["workflowId"] != body["id"] {
                return Err("Run receipt owner mismatch".into());
            }
            string(&value["run"], "id")?;
            return Ok((pick(value, &["run"]), "accepted"));
        }
        "runRoutine" => {
            if value["run"]["botId"] != body["botId"] || value["run"]["routineId"] != body["id"] {
                return Err("Routine run receipt identity mismatch".into());
            }
            string(&value["run"], "id")?;
            return Ok((pick(value, &["run"]), "accepted"));
        }
        "runWorkflowStep" => {
            if value["step"]["nodeId"] != body["nodeId"]
                || value["step"]["requestId"] != body["requestId"]
            {
                return Err("Workflow step receipt identity mismatch".into());
            }
            string(&value["step"], "id")?;
            return Ok((pick(value, &["step"]), "accepted"));
        }
        "retryWorkflowStep" | "decideWorkflowStep" => {
            return Ok((pick(value, &["step", "ok"]), "accepted"));
        }
        "agentAuth" => {
            value["signedIn"]
                .as_bool()
                .ok_or("missing authentication status")?;
            pick(value, &["signedIn", "detail", "loginProfile"])
        }
        "setUsageShown" | "setUsageOrder" => pick(value, &["providers", "services"]),
        "networkCreate" => {
            string(value, "network")?;
            pick(value, &["network", "name", "computer", "recoveryCode"])
        }
        "networkJoin" => read_value("networkView", body, value)?,
        "networkInvite" => {
            text(&value["invite"], 4096, false)?;
            integer(&value["expiresAt"], 0, i64::MAX)?;
            pick(value, &["invite", "expiresAt"])
        }
        "installConnector" => {
            string(&value["connector"], "id")?;
            json!({"connector":pick(&value["connector"],&["id","name","description","kind","auth"])})
        }
        "installSkill" => {
            string(&value["skill"], "id")?;
            json!({"skill":pick(&value["skill"],&["id","name","description","source"])})
        }
        "importConnectors" => pick(value, &["added", "count", "items"]),
        _ => return Ok((pick(value, &["ok"]), "accepted")),
    };
    Ok((answer, "canonical"))
}
