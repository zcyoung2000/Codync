use anyhow::{Context, Result, ensure};
use codync_nshm::{ApiActionOutcome, ApiActionReceipt, Message, Runtime};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

fn emit(value: Value) -> Result<()> {
    println!("{value}");
    std::io::stdout().flush()?;
    Ok(())
}

fn wait<T>(stage: &str, mut read: impl FnMut() -> Option<T>) -> Result<T> {
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        if let Some(value) = read() {
            return Ok(value);
        }
        ensure!(Instant::now() < deadline, "{stage}: deadline; no retry");
        thread::sleep(Duration::from_millis(20));
    }
}

fn action(runtime: &Runtime, stage: &str, method: &str, body: Value) -> Result<ApiActionReceipt> {
    let id = runtime
        .try_tracked_api_action(method, body.clone(), stage)
        .map_err(|error| anyhow::anyhow!("admission: {error:?}"))?;
    emit(json!({"event":"submitted","stage":stage,"method":method,"body":body,"requestId":id}))?;
    let receipt = wait(stage, || {
        runtime.snapshot().api_action_receipts.get(&id).cloned()
    })?;
    ensure!(receipt.id == id && receipt.label == stage, "wrong receipt");
    emit(json!({"event":"receipt","stage":stage,"requestId":id,
        "targetBotId":receipt.target_bot_id,"outcome":format!("{:?}",receipt.outcome),"message":receipt.message}))?;
    runtime.acknowledge_api_action(id);
    wait("ACK", || {
        (!runtime.snapshot().api_action_receipts.contains_key(&id)).then_some(())
    })?;
    Ok(receipt)
}

fn select(runtime: &Runtime, bot: &str) -> Result<()> {
    let generation = runtime.snapshot().history_request_generation;
    runtime.select(bot.to_owned());
    wait("history loaded", || {
        let state = runtime.snapshot();
        (state.selected_bot.as_deref() == Some(bot)
            && state.history_request_generation > generation
            && state.notice.contains("已加载最近聊天记录"))
        .then_some(())
    })
}

fn send(runtime: &Runtime, bot: &str, marker: &str) -> Result<Message> {
    let id = runtime.send(marker.to_owned());
    emit(json!({"event":"send_submitted","requestId":id,"marker":marker}))?;
    let accepted = wait("send result", || {
        runtime.snapshot().send_results.get(&id).copied()
    })?;
    ensure!(
        accepted,
        "send failed; no retry: {}",
        runtime.snapshot().notice
    );
    runtime.acknowledge_send(id);
    let entry = wait("user entry", || {
        runtime.snapshot().messages.into_iter().find(|message| {
            message.bot_id == bot && message.kind == "user" && message.text == marker
        })
    })?;
    ensure!(
        !entry.data["clientNonce"]
            .as_str()
            .unwrap_or_default()
            .is_empty(),
        "missing client nonce"
    );
    emit(
        json!({"event":"user_entry","requestId":id,"marker":marker,"entryId":entry.id,
        "botId":bot,"status":entry.status,"nonce":entry.data["clientNonce"],"seq":entry.seq}),
    )?;
    Ok(entry)
}

fn transcript(runtime: &Runtime) -> Value {
    json!(runtime.snapshot().messages.into_iter().filter(|message| matches!(message.kind.as_str(), "user" | "agent"))
        .map(|message| json!({"id":message.id,"botId":message.bot_id,"seq":message.seq,
            "kind":message.kind,"text":message.text,"status":message.status,"final":message.data["final"]})).collect::<Vec<_>>())
}

fn run() -> Result<()> {
    let phase = std::env::args().nth(1).context("phase required")?;
    let home = PathBuf::from(std::env::var("HOME")?);
    let state_path = PathBuf::from(std::env::var("CODYNC_QA_STATE")?);
    let run_id = std::env::var("CODYNC_QA_RUN_ID")?;
    uuid::Uuid::parse_str(&run_id)?;
    ensure!(
        home.parent()
            == Some(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .unwrap()
                    .join(".nsh/validation-native")
                    .as_path()
            )
            && state_path.starts_with(&home)
            && std::env::var("CODYNC_HOME")? == home.join(".codync").to_string_lossy(),
        "not isolated"
    );
    let runtime = Runtime::start();
    runtime.refresh();
    wait("connected", || {
        let state = runtime.snapshot();
        (state.online && !state.host_version.is_empty() && state.catch_up_remaining == 0)
            .then_some(())
    })?;
    ensure!(!runtime.snapshot().host_owned, "must not own fixture Host");
    emit(json!({"event":"connected","phase":phase,"hostVersion":runtime.snapshot().host_version}))?;
    if phase == "write" {
        ensure!(!state_path.exists(), "create already attempted");
        std::fs::write(&state_path, serde_json::to_vec(&json!({"runId":run_id}))?)?;
        let command = std::env::var("CODYNC_QA_AGENT_COMMAND")?;
        let name = format!("NSH Runtime Queue {run_id}");
        let created = action(
            &runtime,
            "create",
            "createBot",
            json!({"name":name,"backend":"custom",
            "command":command,"cwd":home,"mode":"auto","skills":[],"connectors":[]}),
        )?;
        ensure!(
            created.outcome == ApiActionOutcome::Succeeded,
            "create unconfirmed; no retry"
        );
        let bot = created.target_bot_id.context("no confirmed Bot")?;
        let identity = wait("Bot identity", || {
            runtime
                .snapshot()
                .bots
                .into_iter()
                .find(|item| item.id == bot)
        })?;
        ensure!(
            identity.name == name
                && identity.backend == "custom"
                && identity.config["command"] == command,
            "wrong Bot"
        );
        let mut saved = json!({"runId":run_id,"botId":bot,"command":command});
        std::fs::write(&state_path, serde_json::to_vec(&saved)?)?;
        select(&runtime, &bot)?;
        let first_marker = format!("NSH_QUEUE_FIRST_{run_id}");
        let withdrawn_marker = format!("NSH_QUEUE_WITHDRAW_{run_id}");
        let keep_marker = format!("NSH_QUEUE_KEEP_{run_id}");
        let first = send(&runtime, &bot, &first_marker)?;
        let gates = home.join("queue-gates");
        wait("independent ACP held", || {
            (gates.join("first-started").is_file()
                && runtime.snapshot().trace_messages.iter().any(|message| {
                    message.kind == "agent"
                        && message.text.contains(&format!("{first_marker}_PARTIAL"))
                        && message.data["final"] == false
                }))
            .then_some(())
        })?;
        let withdrawn = send(&runtime, &bot, &withdrawn_marker)?;
        let keep = send(&runtime, &bot, &keep_marker)?;
        ensure!(
            first.id != withdrawn.id
                && withdrawn.id != keep.id
                && first.seq < withdrawn.seq
                && withdrawn.seq < keep.seq,
            "queue identity/order mismatch"
        );
        wait("two queued entries", || {
            let state = runtime.snapshot();
            [withdrawn.id.as_str(), keep.id.as_str()]
                .iter()
                .all(|entry| {
                    state
                        .messages
                        .iter()
                        .any(|message| message.id == *entry && message.status == "queued")
                })
                .then_some(())
        })?;
        emit(
            json!({"event":"two_queued","botId":bot,"withdrawnEntryId":withdrawn.id,"keepEntryId":keep.id}),
        )?;
        let removed = action(
            &runtime,
            "withdraw",
            "unqueue",
            json!({"botId":bot,"entryId":withdrawn.id}),
        )?;
        ensure!(
            removed.outcome == ApiActionOutcome::Succeeded
                && removed.target_bot_id.as_deref() == Some(&bot),
            "withdraw submission failed"
        );
        wait("withdraw applied, other still queued", || {
            let state = runtime.snapshot();
            (!state
                .messages
                .iter()
                .any(|message| message.id == withdrawn.id)
                && state
                    .messages
                    .iter()
                    .any(|message| message.id == keep.id && message.status == "queued"))
            .then_some(())
        })?;
        emit(
            json!({"event":"withdraw_applied","removedEntryId":withdrawn.id,"otherQueuedEntryId":keep.id}),
        )?;
        for (stage, entry) in [
            ("stale_withdraw", withdrawn.id.clone()),
            ("unknown_withdraw", uuid::Uuid::new_v4().to_string()),
        ] {
            let result = action(
                &runtime,
                stage,
                "unqueue",
                json!({"botId":bot,"entryId":entry}),
            )?;
            let state = runtime.snapshot();
            let untouched = !state
                .messages
                .iter()
                .any(|message| message.id == withdrawn.id)
                && state
                    .messages
                    .iter()
                    .any(|message| message.id == keep.id && message.status == "queued");
            emit(
                json!({"event":"negative_verdict","stage":stage,"entryId":entry,
                "outcome":format!("{:?}",result.outcome),"otherQueuedUnchanged":untouched}),
            )?;
            ensure!(
                result.outcome == ApiActionOutcome::Rejected && untouched,
                "negative cancellation not rejected or changed another entry"
            );
        }
        std::fs::write(
            gates.join("release-first"),
            b"release exactly this fixture turn",
        )?;
        emit(json!({"event":"gate_released","firstEntryId":first.id}))?;
        wait("only kept queued message completes", || {
            let state = runtime.snapshot();
            ([&first_marker, &keep_marker].iter().all(|marker| {
                state.messages.iter().any(|message| {
                    message.kind == "agent"
                        && message.data["final"] == true
                        && message.text == format!("{marker}_PARTIAL {marker}_DONE")
                })
            }) && state
                .messages
                .iter()
                .any(|message| message.id == keep.id && message.status == "sent")
                && state.response_state == "replied")
                .then_some(())
        })?;
        let entries = transcript(&runtime);
        ensure!(
            entries.as_array().unwrap().len() == 4
                && !entries.to_string().contains(&withdrawn_marker),
            "withdrawn resurrected or unexpected transcript"
        );
        saved["transcript"] = entries.clone();
        saved["firstEntryId"] = json!(first.id);
        saved["withdrawnEntryId"] = json!(withdrawn.id);
        saved["keepEntryId"] = json!(keep.id);
        std::fs::write(&state_path, serde_json::to_vec(&saved)?)?;
        emit(
            json!({"event":"completed_queue","botId":bot,"transcript":entries,"responseState":runtime.snapshot().response_state}),
        )?;
    } else {
        ensure!(
            phase == "read-delete" || phase == "cleanup",
            "unsupported phase"
        );
        let saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
        ensure!(saved["runId"] == run_id, "wrong saved run");
        let bot = saved["botId"].as_str().context("no confirmed Bot")?;
        let identity = wait("cleanup identity", || {
            runtime
                .snapshot()
                .bots
                .into_iter()
                .find(|item| item.id == bot)
        })?;
        ensure!(
            identity.name == format!("NSH Runtime Queue {run_id}")
                && identity.config["command"] == saved["command"],
            "wrong cleanup Bot"
        );
        if phase == "read-delete" {
            select(&runtime, bot)?;
            emit(
                json!({"event":"history_comparison","botId":bot,"expected":saved["transcript"],"actual":transcript(&runtime)}),
            )?;
            ensure!(
                transcript(&runtime) == saved["transcript"],
                "fresh Runtime history mismatch or withdrawn resurrected"
            );
            ensure!(
                !runtime
                    .snapshot()
                    .messages
                    .iter()
                    .any(|message| message.status == "queued"),
                "queue not terminal"
            );
            emit(
                json!({"event":"fresh_history","botId":bot,"transcript":transcript(&runtime),"queueCount":0}),
            )?;
        }
        let deleted = action(&runtime, "delete", "deleteBot", json!({"botId":bot}))?;
        ensure!(
            deleted.outcome == ApiActionOutcome::Succeeded
                && deleted.target_bot_id.as_deref() == Some(bot),
            "delete not confirmed"
        );
        wait("Bot absent", || {
            (!runtime.snapshot().bots.iter().any(|item| item.id == bot)).then_some(())
        })?;
        std::fs::write(
            &state_path,
            serde_json::to_vec(&json!({"runId":run_id,"deleted":true,"deletedBotId":bot}))?,
        )?;
        emit(json!({"event":"fixture_deleted","botId":bot}))?;
    }
    runtime.remote().close_and_join();
    drop(runtime);
    emit(json!({"event":"complete","phase":phase}))
}

fn main() {
    if let Err(error) = run() {
        let _ = emit(json!({"event":"failure","error":format!("{error:#}")}));
        std::process::exit(1);
    }
}
