use super::*;
use base64::Engine as _;
use std::io::Read as _;

pub(super) struct Job {
    pub id: u64,
    pub method: String,
    pub body: Value,
    pub reply: mpsc::SyncSender<Value>,
    pub _permit: Arc<ReadPermit>,
    pub deadline: Instant,
    pub context: Value,
}

pub(super) fn validate(method: &str, body: &Value) -> Result<(), String> {
    let fields: &[&str] = match method {
        "memory" => &["botId", "generation", "minimumMemoryRev"],
        "library" => &["botId", "generation"],
        "memoryFile" => &[
            "botId",
            "generation",
            "shared",
            "file",
            "listedVersion",
            "listedHash",
        ],
        "readFile" => &["botId", "generation", "entryId", "fileId", "offset"],
        "readArtifact" => &["botId", "generation", "artifact"],
        "readUpload" => &["botId", "generation", "entryId", "uploadId", "name", "size"],
        _ => return super::features::validate_read(method, body),
    };
    exact(body, fields)?;
    string(body, "botId")?;
    numeric(body, "generation")?;
    if body.get("minimumMemoryRev").is_some() {
        numeric(body, "minimumMemoryRev")?;
    }
    match method {
        "memoryFile" => {
            let name = string(body, "file")?;
            if name.contains(['/', '\\', ':'])
                || matches!(name.as_str(), "." | "..")
                || name.len() > 200
            {
                return Err("Memory file must be a single relative filename".into());
            }
            body["shared"].as_bool().ok_or("shared must be a boolean")?;
            if body.get("listedVersion").is_some() || body.get("listedHash").is_some() {
                body["listedVersion"]
                    .as_i64()
                    .filter(|version| *version >= 0)
                    .ok_or("invalid listed Memory version")?;
                let hash = string(body, "listedHash")?;
                if hash.len() != 64
                    || !hash
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                {
                    return Err("invalid listed Memory hash".into());
                }
            }
        }
        "readFile" => {
            string(body, "entryId")?;
            uuid::Uuid::parse_str(&string(body, "fileId")?).map_err(|_| "invalid fileId")?;
            let offset = body["offset"]
                .as_u64()
                .ok_or("offset must be a nonnegative integer")?;
            if offset > crate::shared_files::MAX_FILE as u64
                || !offset.is_multiple_of(crate::shared_files::CHUNK as u64)
            {
                return Err("file offset outside chunk budget".into());
            }
        }
        "readArtifact" | "readUpload" => super::library::validate(method, body)?,
        _ => {}
    }
    Ok(())
}

pub(super) fn run(shared: Arc<Shared>, receiver: mpsc::Receiver<Job>) {
    loop {
        match receiver.recv_timeout(Duration::from_millis(25)) {
            Ok(job) => {
                let result = execute(&shared, &job);
                let mut value = match result {
                    Ok(value) => json!({"ok":true,"value":value}),
                    Err(message) => failure("read", &message),
                };
                value["requestId"] = job.id.to_string().into();
                value["method"] = job.method.clone().into();
                value["generation"] = job.body["generation"].clone();
                value["botId"] = job.body["botId"].clone();
                value["sessionId"] = shared.id.clone().into();
                value["context"] = job.context.clone();
                value["request"] = job.body.clone();
                value["scope"] = super::features::read_scope(&job.method, &job.body);
                let _ = job.reply.send(value);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if !shared.closed.load(Ordering::Acquire) => {}
            Err(_) => break,
        }
    }
}

fn checked_snapshot(shared: &Shared, job: &Job, runtime: &Runtime) -> Result<Snapshot, String> {
    if job._permit.cancelled.load(Ordering::Acquire) {
        return Err("read consumer cancelled".into());
    }
    if shared.closed.load(Ordering::Acquire) {
        return Err("Session closed; result discarded".into());
    }
    let scoped = super::features::bot_scoped(&job.method, &job.body);
    if scoped && shared.selecting.load(Ordering::Acquire)
        || shared.generation.load(Ordering::Acquire) != numeric(&job.body, "generation")?
    {
        return Err("selection changed; result discarded".into());
    }
    let snapshot = runtime.snapshot();
    if !scoped {
        if !snapshot.online {
            return Err("Host offline; no global read available".into());
        }
        return Ok(snapshot);
    }
    let thread = snapshot.selected_thread.as_ref().map(|thread|json!({"botId":thread.bot_id,"taskId":thread.task_id,"threadId":thread.thread_id})).unwrap_or(Value::Null);
    if numeric(&job.context, "historyGeneration")? != snapshot.history_request_generation
        || job.context["selectedThread"] != thread
        || job.context["selectedBot"]
            != snapshot
                .selected_bot
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Null)
    {
        return Err("captured Runtime selection changed; result discarded".into());
    }
    if !snapshot.online
        || snapshot.selected_bot.as_deref() != job.body["botId"].as_str()
        || !snapshot
            .bots
            .iter()
            .any(|bot| Some(bot.id.as_str()) == job.body["botId"].as_str())
    {
        return Err("offline, unknown owner or selected Bot changed".into());
    }
    Ok(snapshot)
}

fn execute(shared: &Shared, job: &Job) -> Result<Value, String> {
    if shared.closed.load(Ordering::Acquire) {
        return Err("Session closed".into());
    }
    let (runtime, config) = shared
        .runtime
        .lock()
        .expect("bridge runtime")
        .as_ref()
        .cloned()
        .ok_or("connect explicitly first")?;
    let before = checked_snapshot(shared, job, &runtime)?;
    let value = if job.method == "readFile" {
        let entry = string(&job.body, "entryId")?;
        let file = string(&job.body, "fileId")?;
        let target = if before.selected_thread.is_some() {
            crate::shared_files::Target::resolve_thread(&before, &entry, &file)
                .ok_or("file not present in the selected thread entry; no arbitrary file read")?
        } else {
            if let Some(target) = crate::shared_files::Target::resolve(&before, &entry, &file) {
                target
            } else if let Some(target) = runtime.cached_library_file_target(&before, &entry, &file)
            {
                target
            } else {
                if job.body["offset"].as_u64().expect("validated offset") != 0 {
                    return Err(
                        "Library file read must begin at offset 0; no active authorization".into(),
                    );
                }
                let catalog = bounded_call(
                    &config,
                    "library",
                    json!({"botId":job.body["botId"]}),
                    job.deadline,
                )?;
                let metadata = super::library::listed_shared_file(&catalog, &entry, &file)?;
                let current = checked_snapshot(shared, job, &runtime)?;
                let target =
                    crate::shared_files::Target::resolve_library(&current, &entry, metadata)
                        .ok_or("Library file target changed; no read performed")?;
                runtime.cache_library_file_target(target.clone())?;
                target
            }
        };
        let file = target.file();
        let identity = json!({"entryId":entry,"fileId":file.id,"name":file.name,"size":file.size,"sha256":file.sha256,"offset":job.body["offset"]});
        let pending = runtime.read_shared_file(
            target,
            job.body["offset"].as_u64().expect("validated offset") as usize,
        )?;
        loop {
            checked_snapshot(shared, job, &runtime)?;
            if let Some(result) = pending.poll() {
                let mut value = result?.value;
                value["target"] = identity;
                value["integrity"] = "chunk-only-verify-whole-file-sha256".into();
                break value;
            }
            if Instant::now() >= job.deadline {
                return Err("read deadline exceeded; no retry".into());
            }
            thread::park_timeout(Duration::from_millis(2));
        }
    } else if job.method == "threadHistory" {
        let target = crate::ThreadSelection {
            bot_id: string(&job.body, "botId")?,
            task_id: string(&job.body, "taskId")?,
            thread_id: string(&job.body, "threadId")?,
        };
        let cursor = &job.body["cursor"];
        if before.selected_thread.as_ref() != Some(&target)
            || crate::thread_actions::task(&before, &target).is_none()
            || numeric(cursor, "historyGeneration")? != before.history_request_generation
        {
            return Err("thread history target or cursor is stale; no page returned".into());
        }
        let before_seq = string(cursor, "beforeSeq")?
            .parse::<i64>()
            .map_err(|_| "invalid thread history cursor")?;
        let limit = job.body["limit"].as_u64().expect("validated limit");
        let answer = bounded_call(
            &config,
            "history",
            json!({"botId":target.thread_id,"beforeSeq":before_seq,"limit":limit}),
            job.deadline,
        )?;
        thread_history_page(
            &target,
            &cursor["historyGeneration"],
            before_seq,
            limit,
            &answer,
        )?
    } else if job.method == "mainHistory" {
        main_history_context(&before, &job.body)?;
        let bot_id = string(&job.body, "botId")?;
        let cursor = &job.body["cursor"];
        let before_seq = string(cursor, "beforeSeq")?
            .parse::<i64>()
            .map_err(|_| "invalid main history cursor")?;
        let limit = job.body["limit"].as_u64().expect("validated limit");
        let answer = bounded_call(
            &config,
            "history",
            json!({"botId":bot_id,"beforeSeq":before_seq,"limit":limit}),
            job.deadline,
        )?;
        let current = checked_snapshot(shared, job, &runtime)?;
        main_history_context(&current, &job.body)?;
        main_history_page(&current, &job.body, before_seq, limit, &answer)?
    } else if matches!(job.method.as_str(), "readArtifact" | "readUpload") {
        super::library::read(&config, &job.method, &job.body, job.deadline, || {
            let current = checked_snapshot(shared, job, &runtime)?;
            if before.selected_thread.is_some()
                || before.history_request_generation != current.history_request_generation
                || before.selected_thread != current.selected_thread
            {
                return Err("Library reads require an unchanged main-chat context".into());
            }
            Ok(())
        })?
    } else if matches!(job.method.as_str(), "memory" | "memoryFile" | "library") {
        let mut wire = json!({"botId":job.body["botId"]});
        if job.method == "memoryFile" {
            wire["file"] = job.body["file"].clone();
            wire["shared"] = job.body["shared"].clone();
        }
        let value = bounded_call(&config, &job.method, wire, job.deadline)?;
        if matches!(job.method.as_str(), "memory" | "memoryFile") {
            super::memory::verify(&job.method, &job.body, &value)?;
        }
        value
    } else {
        if super::features::workflow_method(&job.method)
            && bounded_call(&config, "hello", json!({}), job.deadline)?["workflows"] != true
        {
            return Err("Host workflow capability unavailable".into());
        }
        checked_snapshot(shared, job, &runtime)?;
        let mut wire = job.body.clone();
        wire.as_object_mut()
            .expect("validated object")
            .remove("generation");
        let value = bounded_call(&config, &job.method, wire.clone(), job.deadline)?;
        super::features::read_value(&job.method, &wire, &value)?
    };
    let after = checked_snapshot(shared, job, &runtime)?;
    if super::features::bot_scoped(&job.method, &job.body)
        && (before.history_request_generation != after.history_request_generation
            || before.selected_thread != after.selected_thread)
    {
        return Err("Runtime history or thread identity changed; result discarded".into());
    }
    if job.method == "threadHistory" {
        let target = crate::ThreadSelection {
            bot_id: string(&job.body, "botId")?,
            task_id: string(&job.body, "taskId")?,
            thread_id: string(&job.body, "threadId")?,
        };
        if crate::thread_actions::task(&after, &target).is_none() {
            return Err("thread history task association changed; page discarded".into());
        }
    }
    if job.method == "mainHistory" {
        main_history_context(&after, &job.body)?;
    }
    if job.method == "readFile" {
        let data = value["data"].as_str().ok_or("invalid file data")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "invalid file base64")?;
        let size = value["size"].as_u64().ok_or("missing file size")?;
        let offset = job.body["offset"].as_u64().expect("validated offset");
        if bytes.len() != (size.saturating_sub(offset) as usize).min(crate::shared_files::CHUNK)
            || offset > size
        {
            return Err("file chunk length mismatch".into());
        }
    }
    if job.method == "routines" {
        let _admission = shared.admission.lock().expect("bridge admission");
        let mut current = runtime.0.state.lock().expect("Codync NSH state lock");
        if shared.closed.load(Ordering::Acquire)
            || job._permit.cancelled.load(Ordering::Acquire)
            || shared.generation.load(Ordering::Acquire) != numeric(&job.body, "generation")?
            || !current.online
            || super::features::current_context(&current, true) != job.context
        {
            return Err("Routine read identity changed before eligibility was recorded".into());
        }
        current.page_data.insert(
            "routines".into(),
            serde_json::to_string(&value).map_err(|_| "invalid Routine projection")?,
        );
    }
    Ok(value)
}

fn main_history_context(snapshot: &Snapshot, body: &Value) -> Result<(), String> {
    if snapshot.selected_thread.is_some()
        || snapshot.main_history.initial_loading
        || snapshot.main_history.window_id.is_none()
        || !snapshot.main_history.belongs_to_main_chat(snapshot)
        || snapshot.selected_bot.as_deref() != body["botId"].as_str()
        || numeric(&body["cursor"], "historyGeneration")? != snapshot.history_request_generation
    {
        return Err("main history target or cursor is stale; no page returned".into());
    }
    Ok(())
}

fn main_history_page(
    snapshot: &Snapshot,
    body: &Value,
    before_seq: i64,
    limit: u64,
    answer: &Value,
) -> Result<Value, String> {
    let bot_id = string(body, "botId")?;
    let window_id = snapshot.main_history.window_id.ok_or("main history window is not loaded")?;
    let entries = answer["entries"]
        .as_array()
        .ok_or("Host main history response has no entries page")?;
    if entries.len() > limit as usize {
        return Err("Host main history exceeded the requested page limit".into());
    }
    let mut previous_seq = 0;
    let mut ids = std::collections::BTreeSet::new();
    for entry in entries {
        let seq = entry["seq"]
            .as_i64()
            .filter(|seq| *seq > previous_seq && *seq < before_seq)
            .ok_or("Host main history sequence is invalid or unordered")?;
        let id = entry["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("Host main history entry has no identity")?;
        if entry["botId"].as_str() != Some(bot_id.as_str()) || !ids.insert(id) {
            return Err("Host main history entry belongs to a different or duplicate identity".into());
        }
        previous_seq = seq;
    }
    let next_cursor = if entries.len() == limit as usize {
        let first = entries.first().ok_or("Host returned an empty full main-history page")?;
        Some(json!({
            "botId":bot_id,
            "historyGeneration":body["cursor"]["historyGeneration"],
            "beforeSeq":first["seq"].as_i64().expect("validated sequence").to_string()
        }))
    } else {
        None
    };
    let mut removed_ids = Vec::new();
    let messages: Vec<_> = entries.iter().filter_map(|entry| {
        let id = entry["id"].as_str().expect("validated entry identity");
        if entry["data"]["removed"] == true
            || snapshot.main_history.removed(id)
            || snapshot.trace_messages.iter().any(|row| row.id == id && row.data["removed"] == true)
        {
            removed_ids.push(id);
            None
        } else if let Some(live) = snapshot.messages.iter().find(|row| {
            row.id == id
                && row.bot_id == bot_id
                && row.seq == entry["seq"].as_i64().expect("validated sequence")
                && row.rev.zip(entry["rev"].as_i64()).is_none_or(|(live, page)| live >= page)
        }) {
            Some(live.clone())
        } else {
            crate::message_from_entry(entry)
        }
    }).collect();
    let result = json!({
        "target":{"botId":bot_id,"historyGeneration":body["cursor"]["historyGeneration"]},
        "windowId":window_id.to_string(),
        "entries":super::projection::messages(&messages),
        "removedIds":removed_ids,
        "nextCursor":next_cursor,
        "exhausted":entries.len() < limit as usize,
        "updatesThrough":snapshot.main_history_updates.through().to_string()
    });
    if serde_json::to_vec(&result)
        .map_err(|_| "invalid main history page JSON")?
        .len()
        > 4 * 1024 * 1024
    {
        return Err("main history page exceeds the public result budget".into());
    }
    Ok(result)
}

#[cfg(test)]
mod main_history_tests;

fn thread_history_page(
    target: &crate::ThreadSelection,
    history_generation: &Value,
    before_seq: i64,
    limit: u64,
    answer: &Value,
) -> Result<Value, String> {
    let entries = answer["entries"]
        .as_array()
        .ok_or("Host thread history response has no entries page")?;
    if entries.len() > limit as usize {
        return Err("Host thread history exceeded the requested page limit".into());
    }
    let mut previous_seq = 0;
    let mut ids = std::collections::BTreeSet::new();
    for entry in entries {
        let seq = entry["seq"]
            .as_i64()
            .filter(|seq| *seq > previous_seq && *seq < before_seq)
            .ok_or("Host thread history sequence is invalid or unordered")?;
        let id = entry["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("Host thread history entry has no identity")?;
        if entry["botId"].as_str() != Some(target.thread_id.as_str()) || !ids.insert(id) {
            return Err(
                "Host thread history entry belongs to a different or duplicate identity".into(),
            );
        }
        previous_seq = seq;
    }
    let next_cursor = if entries.len() == limit as usize {
        let first = entries.first().ok_or("Host returned an empty full thread page")?;
        Some(json!({
            "botId":target.bot_id,
            "taskId":target.task_id,
            "threadId":target.thread_id,
            "historyGeneration":history_generation,
            "beforeSeq":first["seq"].as_i64().expect("validated sequence").to_string()
        }))
    } else {
        None
    };
    let messages: Vec<_> = entries
        .iter()
        .filter_map(crate::message_from_entry)
        .collect();
    let result = json!({
        "target":{"botId":target.bot_id,"taskId":target.task_id,"threadId":target.thread_id},
        "entries":super::projection::messages(&messages),
        "nextCursor":next_cursor,
        "exhausted":entries.len() < limit as usize
    });
    if serde_json::to_vec(&result)
        .map_err(|_| "invalid thread history page JSON")?
        .len()
        > 4 * 1024 * 1024
    {
        return Err("thread history page exceeds the public result budget".into());
    }
    Ok(result)
}

#[cfg(test)]
mod thread_history_tests {
    use super::*;

    fn target() -> crate::ThreadSelection {
        crate::ThreadSelection {
            bot_id: "owner".into(),
            task_id: "task".into(),
            thread_id: "thread".into(),
        }
    }

    fn entry(id: &str, seq: i64, bot_id: &str) -> Value {
        json!({"id":id,"seq":seq,"botId":bot_id,"kind":"user","data":{"text":id}})
    }

    #[test]
    fn thread_history_page_returns_a_thread_bound_advancing_cursor() {
        let value = thread_history_page(
            &target(),
            &json!("7"),
            10,
            2,
            &json!({"entries":[entry("older-1",7,"thread"),entry("older-2",8,"thread")]}),
        )
        .unwrap();
        assert_eq!(value["target"]["botId"], "owner");
        assert_eq!(value["entries"].as_array().unwrap().len(), 2);
        assert_eq!(value["nextCursor"]["botId"], "owner");
        assert_eq!(value["nextCursor"]["threadId"], "thread");
        assert_eq!(value["nextCursor"]["historyGeneration"], "7");
        assert_eq!(value["nextCursor"]["beforeSeq"], "7");
        assert_eq!(value["exhausted"], false);
    }

    #[test]
    fn thread_history_page_rejects_foreign_unordered_and_over_budget_entries() {
        let target = target();
        assert!(thread_history_page(
            &target,
            &json!("7"),
            10,
            2,
            &json!({"entries":[entry("foreign",7,"other-thread")]}),
        )
        .is_err());
        assert!(thread_history_page(
            &target,
            &json!("7"),
            10,
            2,
            &json!({"entries":[entry("newer",8,"thread"),entry("older",7,"thread")]}),
        )
        .is_err());
        assert!(thread_history_page(
            &target,
            &json!("7"),
            10,
            1,
            &json!({"entries":[entry("one",7,"thread"),entry("two",8,"thread")]}),
        )
        .is_err());
    }
}

pub(super) fn bounded_call(
    config: &Config,
    method: &str,
    body: Value,
    deadline: Instant,
) -> Result<Value, String> {
    let endpoint =
        crate::remote::endpoint(&config.base_url).map_err(|_| "invalid local Host address")?;
    if !crate::remote::loopback(&endpoint) {
        return Err("local Host requires loopback".into());
    }
    let timeout = deadline
        .checked_duration_since(Instant::now())
        .filter(|time| !time.is_zero())
        .ok_or("read expired in queue; no retry")?;
    let token = crate::read_token(config).ok_or("local Host authentication unavailable")?;
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(3)))
        .build()
        .map_err(|_| "read client unavailable")?;
    let response = client
        .post(
            endpoint
                .join(&format!("api/{method}"))
                .map_err(|_| "invalid read endpoint")?,
        )
        .bearer_auth(token)
        .json(&body)
        .send()
        .map_err(|_| "Host read failed; no retry")?;
    let status = response.status();
    const MAX_RESPONSE: usize = 16 * 1024 * 1024;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE as u64)
    {
        return Err("read response exceeds 16 MiB budget".into());
    }
    let mut bytes = Vec::new();
    response
        .take(MAX_RESPONSE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Host read incomplete")?;
    if bytes.len() > MAX_RESPONSE {
        return Err("read response exceeds 16 MiB budget".into());
    }
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Host read returned invalid JSON")?;
    if !status.is_success() {
        let detail = value["error"]
            .as_str()
            .unwrap_or("Host read refused")
            .chars()
            .take(1024)
            .collect::<String>();
        return Err(format!(
            "Host read refused: HTTP {}: {detail}; no cached success",
            status.as_u16()
        ));
    }
    Ok(value)
}
