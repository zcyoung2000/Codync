use anyhow::{Context, Result, ensure};
use codync_nshm::{ApiActionOutcome, Message, Runtime, ThreadSelection};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

fn emit(value: Value) -> Result<()> {
    println!("{value}");
    std::io::stdout().flush()?;
    Ok(())
}

fn wait<T>(stage: &str, mut read: impl FnMut() -> Option<T>) -> Result<T> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(value) = read() {
            return Ok(value);
        }
        ensure!(Instant::now() < deadline, "{stage}: deadline; no retry");
        thread::sleep(Duration::from_millis(20));
    }
}

fn action(runtime: &Runtime, stage: &str, method: &str, body: Value) -> Result<String> {
    let request_id = runtime
        .try_tracked_api_action(method, body, stage)
        .map_err(|error| anyhow::anyhow!("admission: {error:?}"))?;
    emit(json!({"event":"submitted","stage":stage,"requestId":request_id,"method":method}))?;
    let receipt = wait(stage, || {
        runtime
            .snapshot()
            .api_action_receipts
            .get(&request_id)
            .cloned()
    })?;
    emit(
        json!({"event":"receipt","stage":stage,"requestId":request_id,
        "outcome":format!("{:?}", receipt.outcome),"targetBotId":receipt.target_bot_id}),
    )?;
    ensure!(
        receipt.id == request_id
            && receipt.label == stage
            && receipt.outcome == ApiActionOutcome::Succeeded,
        "{stage}: non-success; do not retry"
    );
    runtime.acknowledge_api_action(request_id);
    receipt.target_bot_id.context("missing target Bot ID")
}

fn selection(value: &Value) -> Result<ThreadSelection> {
    Ok(ThreadSelection {
        bot_id: value["botId"].as_str().context("botId")?.to_owned(),
        task_id: value["taskId"].as_str().context("taskId")?.to_owned(),
        thread_id: value["threadId"].as_str().context("threadId")?.to_owned(),
    })
}

fn identity(selected: &ThreadSelection) -> Value {
    json!({"botId":selected.bot_id,"taskId":selected.task_id,"threadId":selected.thread_id})
}

fn transcript(messages: &[Message]) -> Value {
    json!(
        messages
            .iter()
            .filter(|message| matches!(message.kind.as_str(), "user" | "agent"))
            .map(
                |message| json!({"id":message.id,"botId":message.bot_id,"seq":message.seq,
            "kind":message.kind,"text":message.text,"final":message.data.get("final")})
            )
            .collect::<Vec<_>>()
    )
}

fn validate(runtime: &Runtime, selected: &ThreadSelection, markers: &[String]) -> Result<Value> {
    let snapshot = runtime.snapshot();
    ensure!(
        snapshot.selected_bot.as_deref() == Some(selected.bot_id.as_str())
            && snapshot.selected_thread.as_ref() == Some(selected),
        "wrong selected Bot/thread"
    );
    ensure!(
        snapshot
            .thread_messages
            .iter()
            .all(|entry| entry.bot_id == selected.thread_id),
        "cross-thread entry in selected transcript"
    );
    let rows = transcript(&snapshot.thread_messages);
    let entries = rows.as_array().context("transcript")?;
    ensure!(
        entries.len() == markers.len() * 2,
        "unexpected transcript: {rows}"
    );
    let ids: BTreeSet<_> = entries.iter().map(|entry| entry["id"].as_str()).collect();
    ensure!(ids.len() == entries.len(), "duplicate entry ID");
    ensure!(
        entries
            .windows(2)
            .all(|pair| pair[0]["seq"].as_i64() < pair[1]["seq"].as_i64()),
        "entries out of sequence"
    );
    for (index, marker) in markers.iter().enumerate() {
        let user = &entries[index * 2];
        let agent = &entries[index * 2 + 1];
        ensure!(
            user["kind"] == "user" && user["text"] == *marker,
            "wrong user entry"
        );
        ensure!(
            agent["kind"] == "agent"
                && agent["final"] == true
                && agent["text"] == format!("{marker}_CHUNK1 {marker}_CHUNK2 "),
            "wrong final entry"
        );
    }
    Ok(rows)
}

fn reply(runtime: &Runtime, selected: &ThreadSelection, marker: &str) -> Result<()> {
    wait("real thread ACP final", || {
        let snapshot = runtime.snapshot();
        (snapshot.selected_thread.as_ref() == Some(selected)
            && snapshot.thread_messages.iter().any(|entry| {
                entry.bot_id == selected.thread_id
                    && entry.kind == "agent"
                    && entry.data["final"] == true
                    && entry.text == format!("{marker}_CHUNK1 {marker}_CHUNK2 ")
            }))
        .then_some(())
    })?;
    emit(json!({"event":"thread_reply","selection":identity(selected),"marker":marker}))
}

fn load(runtime: &Runtime, selected: &ThreadSelection) -> Result<()> {
    runtime.load_thread(
        selected.bot_id.clone(),
        selected.task_id.clone(),
        selected.thread_id.clone(),
    );
    wait("explicit thread load", || {
        let snapshot = runtime.snapshot();
        (snapshot.selected_thread.as_ref() == Some(selected) && snapshot.notice == "线程对话已加载")
            .then_some(())
    })
}

fn run() -> Result<()> {
    let phase = std::env::args().nth(1).context("phase")?;
    let home = PathBuf::from(std::env::var("HOME")?);
    let state_path = PathBuf::from(std::env::var("CODYNC_QA_STATE")?);
    let run_id = std::env::var("CODYNC_QA_RUN_ID")?;
    uuid::Uuid::parse_str(&run_id)?;
    ensure!(
        home.starts_with(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../.nsh/validation-native")
                .canonicalize()?
        ) && state_path.starts_with(&home)
            && std::env::var("CODYNC_HOME")? == home.join(".codync").to_string_lossy()
            && !std::env::var("CODYNC_TOKEN")?.is_empty(),
        "not explicitly isolated"
    );
    let runtime = Runtime::start();
    runtime.refresh();
    wait("authenticated connection", || {
        let snapshot = runtime.snapshot();
        (snapshot.online && snapshot.host_version == "2.57.2" && snapshot.catch_up_remaining == 0)
            .then_some(())
    })?;
    ensure!(!runtime.snapshot().host_owned, "must not own fixture Host");
    emit(
        json!({"event":"connected","phase":phase,"runtimePid":std::process::id(),"hostVersion":runtime.snapshot().host_version}),
    )?;
    if phase == "write" {
        ensure!(!state_path.exists(), "create already attempted");
        std::fs::write(&state_path, serde_json::to_vec(&json!({"runId":run_id}))?)?;
        let command = std::env::var("CODYNC_QA_AGENT_COMMAND")?;
        let bot_id = action(
            &runtime,
            "create",
            "createBot",
            json!({
                "name":format!("NSH Threads {run_id}"),"backend":"custom","command":command,
                "cwd":home,"mode":"auto","skills":[],"connectors":[]
            }),
        )?;
        let mut saved = json!({"runId":run_id,"botId":bot_id,"command":command,"threads":[]});
        std::fs::write(&state_path, serde_json::to_vec_pretty(&saved)?)?;
        wait("created Bot identity", || {
            runtime.snapshot().bots.into_iter().find(|bot| {
                bot.id == bot_id && bot.config["command"] == command && bot.backend == "custom"
            })
        })?;
        runtime.select(bot_id.clone());
        wait("owner main chat", || {
            let snapshot = runtime.snapshot();
            (snapshot.selected_bot.as_deref() == Some(&bot_id)
                && snapshot.notice.contains("已加载最近聊天记录"))
            .then_some(())
        })?;
        let main_before = transcript(&runtime.snapshot().messages);
        for label in ["T1", "T2"] {
            let markers: Vec<_> = (0..2)
                .map(|_| format!("NSH_RUNTIME_REPLY_{}", uuid::Uuid::new_v4()))
                .collect();
            let previous = runtime.snapshot().selected_thread;
            emit(
                json!({"event":"start_thread_submitted","label":label,"marker":markers[0],"botId":bot_id}),
            )?;
            runtime.start_thread(markers[0].clone(), Some(bot_id.clone()));
            let selected = wait("created thread selection", || {
                let snapshot = runtime.snapshot();
                snapshot.selected_thread.filter(|selected| {
                    Some(selected) != previous.as_ref()
                        && selected.bot_id == bot_id
                        && snapshot.notice == "线程对话已加载"
                })
            })?;
            ensure!(
                selected.task_id != selected.thread_id && selected.bot_id != selected.thread_id,
                "task/thread identities conflated"
            );
            reply(&runtime, &selected, &markers[0])?;
            validate(&runtime, &selected, &markers[..1])?;
            let request_id =
                runtime.send_to_thread(markers[1].clone(), Vec::new(), selected.clone());
            let succeeded = wait("thread send result", || {
                runtime.snapshot().send_results.get(&request_id).copied()
            })?;
            emit(
                json!({"event":"thread_send_result","selection":identity(&selected),"requestId":request_id,"marker":markers[1],"succeeded":succeeded}),
            )?;
            ensure!(
                succeeded,
                "thread send failed: {}",
                runtime.snapshot().notice
            );
            runtime.acknowledge_send(request_id);
            reply(&runtime, &selected, &markers[1])?;
            let rows = validate(&runtime, &selected, &markers)?;
            ensure!(
                transcript(&runtime.snapshot().messages) == main_before,
                "thread entries leaked into owner main chat"
            );
            saved["threads"].as_array_mut().context("threads")?.push(json!({
                "label":label,"selection":identity(&selected),"markers":markers,"transcript":rows
            }));
            std::fs::write(&state_path, serde_json::to_vec_pretty(&saved)?)?;
            emit(
                json!({"event":"thread_created_complete","thread":saved["threads"].as_array().context("threads")?.last()}),
            )?;
        }
        let bot = runtime
            .snapshot()
            .bots
            .into_iter()
            .find(|bot| bot.id == bot_id)
            .context("owner Bot")?;
        let tasks = bot.config["work"]
            .as_array()
            .context("roster work thread list")?;
        let threads = saved["threads"].as_array().context("threads")?;
        ensure!(
            threads[0]["selection"]["threadId"] != threads[1]["selection"]["threadId"],
            "threads not independent"
        );
        for entry in threads {
            ensure!(
                tasks
                    .iter()
                    .any(|task| task["id"] == entry["selection"]["taskId"]
                        && task["thread"] == entry["selection"]["threadId"]),
                "thread missing from roster list"
            );
        }
        emit(json!({"event":"thread_list","botId":bot_id,"work":tasks}))?;
        runtime.load_page("threads", json!({"botId":bot_id,"before":null}));
        let older = wait("supported older thread page", || {
            runtime.snapshot().page_data.get("threads").cloned()
        })?;
        emit(json!({"event":"older_thread_page","body":serde_json::from_str::<Value>(&older)?}))?;
        for index in [0, 1, 0] {
            let entry = &threads[index];
            let selected = selection(&entry["selection"])?;
            let markers: Vec<String> = serde_json::from_value(entry["markers"].clone())?;
            load(&runtime, &selected)?;
            ensure!(
                validate(&runtime, &selected, &markers)? == entry["transcript"],
                "switched transcript changed"
            );
            ensure!(
                transcript(&runtime.snapshot().messages) == main_before,
                "main transcript changed"
            );
            emit(
                json!({"event":"thread_switched","label":entry["label"],"selection":identity(&selected),"transcriptExact":true,"mainUnchanged":true}),
            )?;
        }
        saved["mainTranscript"] = main_before;
        std::fs::write(state_path, serde_json::to_vec_pretty(&saved)?)?;
        emit(json!({"event":"write_complete","threads":saved["threads"]}))?;
    } else {
        let mut saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
        ensure!(saved["runId"] == run_id, "wrong fixture state");
        let bot_id = saved["botId"].as_str().context("confirmed Bot")?.to_owned();
        if phase == "restore-delete" {
            runtime.select(bot_id.clone());
            wait("explicit existing owner selection", || {
                let snapshot = runtime.snapshot();
                (snapshot.selected_bot.as_deref() == Some(&bot_id)
                    && snapshot.notice.contains("已加载最近聊天记录"))
                .then_some(())
            })?;
            for index in [1, 0] {
                let entry = &saved["threads"][index];
                let selected = selection(&entry["selection"])?;
                let markers: Vec<String> = serde_json::from_value(entry["markers"].clone())?;
                load(&runtime, &selected)?;
                ensure!(
                    validate(&runtime, &selected, &markers)? == entry["transcript"],
                    "new Runtime history differs"
                );
                ensure!(
                    transcript(&runtime.snapshot().messages) == saved["mainTranscript"],
                    "owner transcript differs"
                );
                emit(
                    json!({"event":"new_runtime_thread_restored","label":entry["label"],"selection":identity(&selected),"transcriptExact":true}),
                )?;
            }
            saved["restored"] = json!(true);
        } else {
            ensure!(phase == "cleanup", "unknown phase");
        }
        action(&runtime, "delete", "deleteBot", json!({"botId":bot_id}))?;
        wait("fixture Bot absent", || {
            (!runtime.snapshot().bots.iter().any(|bot| bot.id == bot_id)).then_some(())
        })?;
        saved["deleted"] = json!(true);
        std::fs::write(state_path, serde_json::to_vec_pretty(&saved)?)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    run()
}
