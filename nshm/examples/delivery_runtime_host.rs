use anyhow::{Context, Result, ensure};
use codync_nshm::{ApiActionOutcome, Runtime, SendOutcome};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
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
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn gate(root: &Path, name: &str) -> Result<()> {
    wait(name, || root.join(name).is_file().then_some(()))
}

fn action(runtime: &Runtime, stage: &str, method: &str, body: Value) -> Result<String> {
    let id = runtime
        .try_tracked_api_action(method, body, stage)
        .map_err(|error| anyhow::anyhow!("admission: {error:?}"))?;
    emit(json!({"event":"submitted","stage":stage,"requestId":id,"method":method}))?;
    let receipt = wait(stage, || {
        runtime.snapshot().api_action_receipts.get(&id).cloned()
    })?;
    emit(
        json!({"event":"receipt","stage":stage,"requestId":id,"outcome":format!("{:?}",receipt.outcome),"targetBotId":receipt.target_bot_id}),
    )?;
    ensure!(
        receipt.id == id
            && receipt.label == stage
            && receipt.outcome == ApiActionOutcome::Succeeded,
        "non-success; no retry"
    );
    runtime.acknowledge_api_action(id);
    receipt
        .target_bot_id
        .context("missing confirmed Bot identity")
}

fn history(runtime: &Runtime, bot: &str) -> Result<Value> {
    let generation = runtime.snapshot().history_request_generation;
    runtime.select(bot.to_owned());
    wait("history command barrier", || {
        let snapshot = runtime.snapshot();
        (snapshot.history_request_generation > generation
            && snapshot.notice.contains("已加载最近聊天记录"))
        .then_some(())
    })?;
    let snapshot = runtime.snapshot();
    ensure!(
        snapshot.selected_bot.as_deref() == Some(bot),
        "wrong selected Bot"
    );
    Ok(json!(snapshot.messages.iter().map(|entry| json!({"id":entry.id,"seq":entry.seq,"kind":entry.kind,"text":entry.text,"nonce":entry.data["clientNonce"],"final":entry.data["final"]})).collect::<Vec<_>>()))
}

fn finish_turn(runtime: &Runtime, bot: &str, marker: &str, gates: &Path) -> Result<()> {
    let mut identity = String::new();
    for index in [1, 2] {
        let partial = wait("actual partial", || {
            runtime.snapshot().trace_messages.into_iter().find(|entry| {
                entry.bot_id == bot
                    && entry.kind == "agent"
                    && entry.data["final"] == false
                    && entry.text.contains(&format!("{marker}_CHUNK{index}"))
            })
        })?;
        if index == 1 {
            identity = partial.id.clone();
        }
        ensure!(identity == partial.id, "partial identity changed");
        emit(json!({"event":"partial","marker":marker,"index":index,"entryId":partial.id}))?;
        std::fs::write(gates.join(format!("{marker}-{index}")), b"observed")?;
    }
    wait("actual final", || {
        let snapshot = runtime.snapshot();
        (snapshot.response_state == "replied"
            && snapshot.messages.iter().any(|entry| {
                entry.id == identity
                    && entry.data["final"] == true
                    && entry.text == format!("{marker}_CHUNK1 {marker}_CHUNK2 ")
            }))
        .then_some(())
    })
}

fn run() -> Result<()> {
    let home = PathBuf::from(std::env::var("HOME")?);
    let evidence = PathBuf::from(std::env::var("CODYNC_QA_EVIDENCE")?);
    let state_path = PathBuf::from(std::env::var("CODYNC_QA_STATE")?);
    let expected = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".nsh/validation-native");
    ensure!(
        std::env::var("NSH_QA_CONTROLLED")? == "1"
            && home.parent() == Some(expected.as_path())
            && evidence.starts_with(&home)
            && state_path.starts_with(&home)
            && PathBuf::from(std::env::var("CODYNC_TOKEN_FILE")?).starts_with(&home)
            && std::env::var_os("CODYNC_TOKEN").is_none(),
        "not explicitly isolated"
    );
    let run_id = std::env::var("CODYNC_QA_RUN_ID")?;
    uuid::Uuid::parse_str(&run_id)?;
    let command = std::env::var("CODYNC_QA_AGENT_COMMAND")?;
    let runtime = Runtime::start();
    runtime.refresh();
    wait("authenticated Host", || {
        let snapshot = runtime.snapshot();
        (snapshot.online && snapshot.catch_up_remaining == 0 && snapshot.host_version == "2.57.2")
            .then_some(())
    })?;
    ensure!(
        !runtime.snapshot().host_owned,
        "fixture Host must be external"
    );
    if std::env::args().nth(1).as_deref() == Some("cleanup") {
        let mut saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
        let bot = saved["botId"]
            .as_str()
            .context("unconfirmed Bot; no guessed deletion")?
            .to_owned();
        ensure!(saved["runId"] == run_id, "wrong cleanup run");
        let identity = runtime
            .snapshot()
            .bots
            .into_iter()
            .find(|entry| entry.id == bot)
            .context("fixture Bot missing")?;
        ensure!(
            identity.name == format!("NSH Delivery {run_id}")
                && identity.backend == "custom"
                && identity.config["command"] == command,
            "cleanup identity mismatch"
        );
        ensure!(
            action(&runtime, "delete", "deleteBot", json!({"botId":bot}))? == bot,
            "wrong delete"
        );
        wait("deleted SSE", || {
            (!runtime.snapshot().bots.iter().any(|entry| entry.id == bot)).then_some(())
        })?;
        saved["deleted"] = json!(true);
        std::fs::write(state_path, serde_json::to_vec(&saved)?)?;
        runtime.remote().close_and_join();
        return Ok(());
    }
    ensure!(!state_path.exists(), "create already attempted; no retry");
    std::fs::write(&state_path, serde_json::to_vec(&json!({"runId":run_id}))?)?;
    let bot = action(
        &runtime,
        "create",
        "createBot",
        json!({"name":format!("NSH Delivery {run_id}"),"backend":"custom","command":command,"cwd":home,"mode":"auto","skills":[],"connectors":[]}),
    )?;
    uuid::Uuid::parse_str(&bot)?;
    std::fs::write(
        &state_path,
        serde_json::to_vec(&json!({"runId":run_id,"botId":bot}))?,
    )?;
    history(&runtime, &bot)?;
    let gates = evidence.join("gates");
    let mut identities = Vec::new();
    for case in ["visible", "held"] {
        emit(json!({"event":"case_ready","case":case}))?;
        gate(&evidence, &format!("ready-{case}"))?;
        let marker = format!("NSH_RUNTIME_REPLY_{}", uuid::Uuid::new_v4());
        let id = runtime.send(marker.clone());
        let initial = wait("nonce registration", || {
            runtime.snapshot().send_receipts.get(&id).cloned()
        })?;
        emit(
            json!({"event":"send_submitted","case":case,"requestId":id,"marker":marker,"nonce":initial.nonce,"botId":bot}),
        )?;
        if case == "held" {
            let unknown = wait("unknown outcome after accepted response cut", || {
                runtime
                    .snapshot()
                    .send_receipts
                    .get(&id)
                    .filter(|receipt| receipt.outcome == SendOutcome::Unknown)
                    .cloned()
            })?;
            let snapshot = runtime.snapshot();
            ensure!(
                !snapshot.send_results.contains_key(&id)
                    && snapshot.response_state == "unknown"
                    && unknown.entry_id.is_none(),
                "unknown misclassified as failure/success"
            );
            emit(
                json!({"event":"unknown_observed","case":case,"requestId":id,"nonce":unknown.nonce,"responseState":snapshot.response_state}),
            )?;
            gate(&evidence, "held-released")?;
        }
        let user = wait("nonce-matched real user entry", || {
            runtime.snapshot().messages.into_iter().find(|entry| {
                entry.kind == "user"
                    && entry.bot_id == bot
                    && entry.text == marker
                    && entry.data["clientNonce"] == initial.nonce
            })
        })?;
        finish_turn(&runtime, &bot, &marker, &gates)?;
        if case == "visible" {
            emit(json!({"event":"ready_drop","case":case,"requestId":id,"entryId":user.id}))?;
            gate(&evidence, "dropped-visible")?;
        }
        let transcript = history(&runtime, &bot)?;
        let receipt = runtime
            .snapshot()
            .send_receipts
            .get(&id)
            .cloned()
            .context("receipt lost")?;
        ensure!(
            receipt.outcome == SendOutcome::Sent
                && receipt.nonce == initial.nonce
                && receipt.entry_id.as_deref() == Some(user.id.as_str()),
            "delivery evidence mismatch"
        );
        ensure!(
            runtime.snapshot().send_results.get(&id) == Some(&true)
                && runtime.snapshot().response_state == "replied",
            "late HTTP failure overwrote confirmation/final"
        );
        let mapping = json!({"case":case,"requestId":id,"entryId":user.id,"nonce":receipt.nonce,"marker":marker,"outcome":"Sent","responseState":"replied","transcript":transcript});
        emit(json!({"event":"case_complete","result":mapping}))?;
        identities.push(mapping);
        runtime.acknowledge_send(id);
        wait("send acknowledgement", || {
            (!runtime.snapshot().send_receipts.contains_key(&id)).then_some(())
        })?;
    }
    let transcript = history(&runtime, &bot)?;
    ensure!(
        transcript.as_array().context("transcript")?.len() == 4,
        "duplicate/missing message"
    );
    emit(json!({"event":"complete","botId":bot,"identities":identities,"transcript":transcript}))?;
    runtime.remote().close_and_join();
    Ok(())
}

fn main() -> Result<()> {
    run()
}
