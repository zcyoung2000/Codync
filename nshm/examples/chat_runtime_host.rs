use anyhow::{Context, Result, ensure};
use codync_nshm::{ApiActionOutcome, Message, Runtime};
use serde_json::{Value, json};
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
    emit(json!({"event":"submitted", "stage":stage, "method":method, "requestId":request_id}))?;
    let receipt = wait(stage, || {
        runtime
            .snapshot()
            .api_action_receipts
            .get(&request_id)
            .cloned()
    })?;
    emit(
        json!({"event":"receipt", "stage":stage, "requestId":request_id, "outcome":format!("{:?}", receipt.outcome),
        "targetBotId":receipt.target_bot_id, "message":receipt.message}),
    )?;
    ensure!(
        receipt.id == request_id && receipt.label == stage,
        "wrong receipt"
    );
    runtime.acknowledge_api_action(request_id);
    wait("API ACK", || {
        (!runtime
            .snapshot()
            .api_action_receipts
            .contains_key(&request_id))
        .then_some(())
    })?;
    ensure!(
        receipt.outcome == ApiActionOutcome::Succeeded,
        "{stage}: non-success; do not retry"
    );
    receipt.target_bot_id.context("missing receipt Bot ID")
}

fn select(runtime: &Runtime, bot_id: &str) -> Result<()> {
    let generation = runtime.snapshot().history_request_generation;
    runtime.select(bot_id.to_owned());
    wait("history selection", || {
        let snapshot = runtime.snapshot();
        (snapshot.selected_bot.as_deref() == Some(bot_id)
            && snapshot.history_request_generation > generation
            && snapshot.notice.contains("已加载最近聊天记录")
            && !snapshot.notice.contains("失败"))
        .then_some(())
    })
}

fn send(runtime: &Runtime, bot_id: &str, text: &str) -> Result<Message> {
    let request_id = runtime.send(text.to_owned());
    emit(json!({"event":"send_submitted", "requestId":request_id, "text":text}))?;
    let succeeded = wait("send result", || {
        runtime.snapshot().send_results.get(&request_id).copied()
    })?;
    ensure!(succeeded, "send rejected: {}", runtime.snapshot().notice);
    runtime.acknowledge_send(request_id);
    let message = wait("user entry", || {
        runtime.snapshot().messages.into_iter().find(|message| {
            message.bot_id == bot_id && message.kind == "user" && message.text == text
        })
    })?;
    emit(
        json!({"event":"user_readback", "requestId":request_id, "id":message.id, "seq":message.seq}),
    )?;
    Ok(message)
}

fn transcript(runtime: &Runtime) -> Value {
    json!(runtime.snapshot().messages.iter().filter(|message| message.kind == "user" || message.kind == "agent")
        .map(|message| json!({"id":message.id,"botId":message.bot_id,"seq":message.seq,"kind":message.kind,
            "text":message.text,"final":message.data.get("final")})).collect::<Vec<_>>())
}

fn run() -> Result<()> {
    let phase = std::env::args().nth(1).context("phase required")?;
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
            && std::env::var("CODYNC_HOME")? == home.join(".codync").to_string_lossy(),
        "not isolated"
    );
    let runtime = Runtime::start();
    runtime.refresh();
    wait("connection", || {
        let snapshot = runtime.snapshot();
        (snapshot.online && !snapshot.host_version.is_empty() && snapshot.catch_up_remaining == 0)
            .then_some(())
    })?;
    ensure!(!runtime.snapshot().host_owned, "must not own fixture Host");
    emit(json!({"event":"connected","phase":phase,"hostVersion":runtime.snapshot().host_version}))?;
    if phase == "write" {
        ensure!(!state_path.exists(), "create already attempted");
        std::fs::write(&state_path, serde_json::to_vec(&json!({"runId":run_id}))?)?;
        let command = std::env::var("CODYNC_QA_AGENT_COMMAND")?;
        let name = format!("NSH Runtime Chat {run_id}");
        let bot_id = action(
            &runtime,
            "create",
            "createBot",
            json!({"name":name,"backend":"custom","command":command,
            "cwd":home,"mode":"auto","skills":[],"connectors":[]}),
        )?;
        let bot = wait("created Bot identity", || {
            runtime
                .snapshot()
                .bots
                .into_iter()
                .find(|bot| bot.id == bot_id)
        })?;
        ensure!(
            bot.name == name && bot.config["command"] == command && bot.backend == "custom",
            "wrong fixture Bot"
        );
        std::fs::write(
            &state_path,
            serde_json::to_vec(&json!({"runId":run_id,"botId":bot_id,"command":command}))?,
        )?;
        select(&runtime, &bot_id)?;
        let gate = PathBuf::from(std::env::var("NSH_QA_RUNTIME_GATE")?);
        for kind in ["REPLY", "STOP"] {
            let marker = format!("NSH_RUNTIME_{kind}_{run_id}");
            let user = send(&runtime, &bot_id, &marker)?;
            let mut partial_id = String::new();
            for index in [1, 2] {
                let partial = wait("stream chunk", || {
                    runtime
                        .snapshot()
                        .trace_messages
                        .into_iter()
                        .find(|message| {
                            message.kind == "agent"
                                && message.seq > user.seq
                                && message.data["final"] == false
                                && message.text.contains(&format!("{marker}_CHUNK{index}"))
                        })
                })?;
                if index == 1 {
                    partial_id = partial.id.clone();
                }
                ensure!(partial.id == partial_id, "stream did not update same entry");
                emit(
                    json!({"event":"stream_observed","marker":marker,"index":index,"id":partial.id,"seq":partial.seq,"text":partial.text,
                    "responseState":runtime.snapshot().response_state}),
                )?;
                if kind == "REPLY" || index == 1 {
                    std::fs::write(gate.join(format!("{marker}-{index}")), b"observed")?;
                }
            }
            if kind == "REPLY" {
                let final_message = wait("new final", || {
                    let snapshot = runtime.snapshot();
                    (snapshot.response_state == "replied")
                        .then(|| {
                            snapshot.messages.into_iter().find(|message| {
                                message.id == partial_id
                                    && message.seq > user.seq
                                    && message.data["final"] == true
                            })
                        })
                        .flatten()
                })?;
                ensure!(
                    final_message.text == format!("{marker}_CHUNK1 {marker}_CHUNK2 "),
                    "wrong final text"
                );
                emit(
                    json!({"event":"final_observed","id":final_message.id,"seq":final_message.seq,"text":final_message.text,"responseState":"replied"}),
                )?;
                let before = transcript(&runtime);
                select(&runtime, &bot_id)?;
                ensure!(
                    transcript(&runtime) == before,
                    "reselect changed exact history"
                );
                emit(json!({"event":"reselect_history_exact","transcript":before}))?;
            } else {
                ensure!(
                    runtime.snapshot().response_state != "replied",
                    "old final completed stop request"
                );
                ensure!(
                    action(&runtime, "stop", "stop", json!({"botId":bot_id}))? == bot_id,
                    "stop target mismatch"
                );
                wait("stopped state", || {
                    (runtime.snapshot().response_state == "stopped").then_some(())
                })?;
                let notice = wait("Host stop terminal", || {
                    runtime
                        .snapshot()
                        .trace_messages
                        .into_iter()
                        .find(|message| {
                            message.seq > user.seq
                                && message.kind == "notice"
                                && message.data["stopReason"] == "cancelled"
                        })
                })?;
                ensure!(
                    !runtime
                        .snapshot()
                        .messages
                        .iter()
                        .any(|message| message.kind == "agent" && message.seq > user.seq),
                    "stopped turn produced final"
                );
                emit(
                    json!({"event":"stopped_terminal","noticeId":notice.id,"data":notice.data,"responseState":runtime.snapshot().response_state}),
                )?;
            }
        }
        let saved = json!({"runId":run_id,"botId":bot_id,"command":command,"transcript":transcript(&runtime)});
        std::fs::write(&state_path, serde_json::to_vec(&saved)?)?;
        emit(json!({"event":"saved_history","transcript":saved["transcript"]}))?;
    } else {
        let saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
        ensure!(saved["runId"] == run_id, "wrong run");
        let bot_id = saved["botId"].as_str().context("no confirmed Bot")?;
        let bot = wait("fixture identity", || {
            runtime
                .snapshot()
                .bots
                .into_iter()
                .find(|bot| bot.id == bot_id)
        })?;
        ensure!(
            bot.name == format!("NSH Runtime Chat {run_id}")
                && bot.config["command"] == saved["command"],
            "wrong Bot identity"
        );
        if phase == "read-delete" {
            select(&runtime, bot_id)?;
            ensure!(
                transcript(&runtime) == saved["transcript"],
                "fresh Runtime history differs: {}",
                transcript(&runtime)
            );
            emit(json!({"event":"restart_history_exact","transcript":transcript(&runtime)}))?;
        } else {
            ensure!(phase == "cleanup", "unsupported phase");
        }
        ensure!(
            action(&runtime, "delete", "deleteBot", json!({"botId":bot_id}))? == bot_id,
            "delete wrong target"
        );
        wait("Bot absence", || {
            (!runtime.snapshot().bots.iter().any(|bot| bot.id == bot_id)).then_some(())
        })?;
        std::fs::write(
            &state_path,
            serde_json::to_vec(&json!({"runId":run_id,"deleted":true,"deletedBotId":bot_id}))?,
        )?;
        emit(json!({"event":"fixture_deleted","botId":bot_id}))?;
    }
    runtime.remote().close_and_join();
    drop(runtime);
    emit(json!({"event":"complete","phase":phase}))
}

fn main() {
    if let Err(error) = run() {
        let _ = emit(json!({"event":"failed","error":format!("{error:#}")}));
        std::process::exit(1);
    }
}
