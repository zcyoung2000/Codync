use anyhow::{Context, Result, ensure};
use codync_nshm::{ApiActionOutcome, Runtime, Snapshot};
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

fn gate(root: &std::path::Path, name: &str) -> Result<()> {
    wait(name, || root.join(name).is_file().then_some(()))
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
        "outcome":format!("{:?}", receipt.outcome),"targetBotId":receipt.target_bot_id,"message":receipt.message}),
    )?;
    ensure!(
        receipt.id == request_id && receipt.label == stage,
        "wrong receipt"
    );
    runtime.acknowledge_api_action(request_id);
    ensure!(
        receipt.outcome == ApiActionOutcome::Succeeded,
        "{stage}: non-success; do not retry"
    );
    receipt.target_bot_id.context("missing target Bot ID")
}

fn transcript(snapshot: &Snapshot) -> Value {
    json!(
        snapshot
            .messages
            .iter()
            .filter(|message| matches!(message.kind.as_str(), "user" | "agent"))
            .map(
                |message| json!({"id":message.id,"botId":message.bot_id,"seq":message.seq,
            "kind":message.kind,"text":message.text,"final":message.data.get("final")})
            )
            .collect::<Vec<_>>()
    )
}

fn consistent(snapshot: &Snapshot, bot_id: &str, expected: usize) -> Result<()> {
    ensure!(
        snapshot.selected_bot.as_deref() == Some(bot_id) && snapshot.selected_thread.is_none(),
        "current conversation changed"
    );
    ensure!(
        snapshot.messages.iter().all(|entry| entry.bot_id == bot_id),
        "cross-Bot history"
    );
    let rows = transcript(snapshot);
    let rows = rows.as_array().context("transcript array")?;
    ensure!(rows.len() == expected, "wrong transcript count: {rows:?}");
    let ids: BTreeSet<_> = rows.iter().map(|entry| entry["id"].as_str()).collect();
    ensure!(ids.len() == rows.len(), "duplicate entry IDs");
    ensure!(
        rows.windows(2)
            .all(|pair| pair[0]["seq"].as_i64() < pair[1]["seq"].as_i64()),
        "transcript out of order"
    );
    Ok(())
}

fn unchanged(runtime: &Runtime, bot_id: &str, before: &Value, generation: u64) -> Result<()> {
    let snapshot = runtime.snapshot();
    ensure!(
        snapshot.history_request_generation == generation,
        "reconnect unexpectedly selected history"
    );
    consistent(
        &snapshot,
        bot_id,
        before.as_array().context("baseline")?.len(),
    )?;
    ensure!(transcript(&snapshot) == *before, "existing history changed");
    Ok(())
}

fn exchange(runtime: &Runtime, bot_id: &str, marker: &str, gates: &std::path::Path) -> Result<()> {
    let request_id = runtime.send(marker.to_owned());
    let succeeded = wait("send result", || {
        runtime.snapshot().send_results.get(&request_id).copied()
    })?;
    emit(
        json!({"event":"send_result","requestId":request_id,"marker":marker,
        "succeeded":succeeded,"notice":runtime.snapshot().notice}),
    )?;
    ensure!(succeeded, "send failed");
    runtime.acknowledge_send(request_id);
    let mut partial_id = String::new();
    for index in [1, 2] {
        let partial = wait("live partial", || {
            runtime.snapshot().trace_messages.into_iter().find(|entry| {
                entry.bot_id == bot_id
                    && entry.kind == "agent"
                    && entry.data["final"] == false
                    && entry.text.contains(&format!("{marker}_CHUNK{index}"))
            })
        })?;
        if index == 1 {
            partial_id = partial.id.clone();
        }
        ensure!(partial.id == partial_id, "partial identity changed");
        emit(
            json!({"event":"partial","marker":marker,"index":index,"id":partial.id,"seq":partial.seq}),
        )?;
        std::fs::write(gates.join(format!("{marker}-{index}")), b"observed")?;
    }
    wait("actual final", || {
        let snapshot = runtime.snapshot();
        (snapshot.response_state == "replied"
            && snapshot.messages.iter().any(|entry| {
                entry.id == partial_id
                    && entry.data["final"] == true
                    && entry.text == format!("{marker}_CHUNK1 {marker}_CHUNK2 ")
            }))
        .then_some(())
    })?;
    emit(
        json!({"event":"exchange_complete","marker":marker,"responseState":runtime.snapshot().response_state}),
    )
}

fn run() -> Result<()> {
    let home = PathBuf::from(std::env::var("HOME")?);
    let evidence = PathBuf::from(std::env::var("CODYNC_QA_EVIDENCE")?);
    let state_path = PathBuf::from(std::env::var("CODYNC_QA_STATE")?);
    let token_path = PathBuf::from(std::env::var("CODYNC_TOKEN_FILE")?);
    ensure!(
        home.starts_with(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../.nsh/validation-native")
                .canonicalize()?
        ) && evidence.starts_with(&home)
            && state_path.starts_with(&home)
            && token_path.starts_with(&home)
            && std::env::var_os("CODYNC_TOKEN").is_none()
            && std::env::var("CODYNC_HOME")? == home.join(".codync").to_string_lossy(),
        "not explicitly isolated"
    );
    let runtime = Runtime::start();
    runtime.refresh();
    wait("initial authenticated connection", || {
        let snapshot = runtime.snapshot();
        (snapshot.online && snapshot.catch_up_remaining == 0 && snapshot.host_version == "2.57.2")
            .then_some(())
    })?;
    ensure!(!runtime.snapshot().host_owned, "must not own fixture Host");
    if std::env::args().nth(1).as_deref() == Some("cleanup") {
        let mut saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
        let bot_id = saved["botId"].as_str().context("confirmed Bot")?.to_owned();
        action(&runtime, "delete", "deleteBot", json!({"botId":bot_id}))?;
        saved["deleted"] = json!(true);
        std::fs::write(state_path, serde_json::to_vec_pretty(&saved)?)?;
        return Ok(());
    }
    let run_id = std::env::var("CODYNC_QA_RUN_ID")?;
    uuid::Uuid::parse_str(&run_id)?;
    ensure!(!state_path.exists(), "create already attempted");
    std::fs::write(&state_path, serde_json::to_vec(&json!({"runId":run_id}))?)?;
    let command = std::env::var("CODYNC_QA_AGENT_COMMAND")?;
    let bot_id = action(
        &runtime,
        "create",
        "createBot",
        json!({
            "name":format!("NSH Reconnect {run_id}"),"backend":"custom","command":command,
            "cwd":home,"mode":"auto","skills":[],"connectors":[]
        }),
    )?;
    std::fs::write(
        &state_path,
        serde_json::to_vec_pretty(&json!({"runId":run_id,"botId":bot_id,"command":command}))?,
    )?;
    wait("created Bot identity", || {
        runtime.snapshot().bots.into_iter().find(|bot| {
            bot.id == bot_id && bot.config["command"] == command && bot.backend == "custom"
        })
    })?;
    let prior_generation = runtime.snapshot().history_request_generation;
    runtime.select(bot_id.clone());
    wait("history selected", || {
        let snapshot = runtime.snapshot();
        (snapshot.selected_bot.as_deref() == Some(&bot_id)
            && snapshot.history_request_generation > prior_generation
            && snapshot.notice.contains("已加载最近聊天记录"))
        .then_some(())
    })?;
    let gates = PathBuf::from(std::env::var("NSH_QA_RUNTIME_GATE")?);
    let markers: Vec<_> = (0..3)
        .map(|_| format!("NSH_RUNTIME_REPLY_{}", uuid::Uuid::new_v4()))
        .collect();
    exchange(&runtime, &bot_id, &markers[0], &gates)?;
    consistent(&runtime.snapshot(), &bot_id, 2)?;
    let first = transcript(&runtime.snapshot());
    let generation = runtime.snapshot().history_request_generation;
    emit(
        json!({"event":"disconnect_ready","botId":bot_id,"revision":runtime.snapshot().revision,
        "generation":generation,"transcript":first}),
    )?;
    gate(&evidence, "sse-cut")?;
    wait("transport offline", || {
        (!runtime.snapshot().online).then_some(())
    })?;
    unchanged(&runtime, &bot_id, &first, generation)?;
    emit(
        json!({"event":"transport_offline","notice":runtime.snapshot().notice,"historyUnchanged":true}),
    )?;
    wait("real Host authentication rejection", || {
        let snapshot = runtime.snapshot();
        (!snapshot.online
            && snapshot.notice.contains("认证失败")
            && snapshot.notice.contains("401"))
        .then_some(())
    })?;
    unchanged(&runtime, &bot_id, &first, generation)?;
    emit(
        json!({"event":"authentication_failed","notice":runtime.snapshot().notice,"historyUnchanged":true}),
    )?;
    gate(&evidence, "authenticated-reconnected")?;
    wait("automatic authenticated reconnect", || {
        runtime.snapshot().online.then_some(())
    })?;
    unchanged(&runtime, &bot_id, &first, generation)?;
    emit(
        json!({"event":"automatic_reconnect","online":true,"refreshUsed":false,"selectUsed":false,
        "revision":runtime.snapshot().revision,"historyUnchanged":true}),
    )?;
    exchange(&runtime, &bot_id, &markers[1], &gates)?;
    consistent(&runtime.snapshot(), &bot_id, 4)?;
    let second = transcript(&runtime.snapshot());
    ensure!(
        second.as_array().context("second")?[..2] == first.as_array().context("first")?[..],
        "prior rows changed"
    );
    emit(json!({"event":"unavailable_ready","transcript":second}))?;
    gate(&evidence, "transport-blocked")?;
    wait("unavailable offline", || {
        (!runtime.snapshot().online).then_some(())
    })?;
    let failed_marker = format!("NSH_RECONNECT_UNAVAILABLE_{run_id}");
    let request_id = runtime.send(failed_marker.clone());
    let succeeded = wait("unavailable send result", || {
        runtime.snapshot().send_results.get(&request_id).copied()
    })?;
    let failed = runtime.snapshot();
    ensure!(
        !succeeded && failed.response_state == "failed" && failed.notice.contains("发送失败"),
        "send falsely succeeded"
    );
    unchanged(&runtime, &bot_id, &second, generation)?;
    runtime.acknowledge_send(request_id);
    emit(
        json!({"event":"unavailable_send_failed","marker":failed_marker,"requestId":request_id,
        "succeeded":succeeded,"responseState":failed.response_state,"notice":failed.notice,"historyUnchanged":true}),
    )?;
    gate(&evidence, "transport-reconnected")?;
    wait("automatic transport recovery", || {
        runtime.snapshot().online.then_some(())
    })?;
    unchanged(&runtime, &bot_id, &second, generation)?;
    exchange(&runtime, &bot_id, &markers[2], &gates)?;
    consistent(&runtime.snapshot(), &bot_id, 6)?;
    let final_transcript = transcript(&runtime.snapshot());
    ensure!(
        final_transcript.as_array().context("final")?[..4]
            == second.as_array().context("second")?[..],
        "recovery changed existing rows"
    );
    runtime.select(bot_id.clone());
    wait("explicit final history readback", || {
        let snapshot = runtime.snapshot();
        (snapshot.history_request_generation > generation
            && snapshot.notice.contains("已加载最近聊天记录"))
        .then_some(())
    })?;
    consistent(&runtime.snapshot(), &bot_id, 6)?;
    ensure!(
        transcript(&runtime.snapshot()) == final_transcript,
        "real Host history differs"
    );
    emit(
        json!({"event":"complete","botId":bot_id,"markers":markers,"failedMarker":failed_marker,
        "online":runtime.snapshot().online,"transcript":final_transcript,"manualFinalHistoryReadback":true}),
    )?;
    action(&runtime, "delete", "deleteBot", json!({"botId":bot_id}))?;
    wait("deleted Bot absent", || {
        (!runtime.snapshot().bots.iter().any(|bot| bot.id == bot_id)).then_some(())
    })?;
    let mut saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
    saved["deleted"] = json!(true);
    std::fs::write(state_path, serde_json::to_vec_pretty(&saved)?)?;
    Ok(())
}

fn main() -> Result<()> {
    run()
}
