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
    emit(json!({"event":"submitted","stage":stage,"method":method,"requestId":id,"body":body}))?;
    let receipt = wait(stage, || {
        runtime.snapshot().api_action_receipts.get(&id).cloned()
    })?;
    ensure!(receipt.id == id && receipt.label == stage, "wrong receipt");
    emit(
        json!({"event":"receipt","stage":stage,"requestId":id,"targetBotId":receipt.target_bot_id,
        "outcome":format!("{:?}",receipt.outcome),"message":receipt.message,"notice":runtime.snapshot().notice}),
    )?;
    runtime.acknowledge_api_action(id);
    wait("ACK", || {
        (!runtime.snapshot().api_action_receipts.contains_key(&id)).then_some(())
    })?;
    Ok(receipt)
}

fn card(runtime: &Runtime, bot: &str, tool: &str) -> Result<Message> {
    wait("pending permission", || {
        runtime.snapshot().messages.into_iter().find(|message| {
            message.bot_id == bot
                && message.kind == "permission"
                && message.data["status"] == "pending"
                && message.data["toolCallId"] == tool
        })
    })
}

fn answered(runtime: &Runtime, entry: &str, option: &str) -> Result<()> {
    let message = wait("answered permission", || {
        runtime.snapshot().messages.into_iter().find(|message| {
            message.id == entry
                && message.kind == "permission"
                && message.data["status"] == "answered"
                && message.data["selected"] == option
        })
    })?;
    emit(
        json!({"event":"answered_card","entryId":message.id,"botId":message.bot_id,"data":message.data}),
    )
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
    ensure!(
        !runtime.snapshot().host_owned,
        "Host must be independently managed"
    );
    emit(json!({"event":"connected","version":runtime.snapshot().host_version,"phase":phase}))?;
    let mut negatives_rejected = true;
    if phase == "write" {
        ensure!(!state_path.exists(), "create already attempted; no retry");
        std::fs::write(&state_path, serde_json::to_vec(&json!({"runId":run_id}))?)?;
        let command = std::env::var("CODYNC_QA_AGENT_COMMAND")?;
        let name = format!("NSH Runtime Permissions {run_id}");
        let created = action(
            &runtime,
            "create",
            "createBot",
            json!({"name":name,"backend":"custom","command":command,
            "cwd":home,"mode":"auto","skills":[],"connectors":[]}),
        )?;
        ensure!(
            created.outcome == ApiActionOutcome::Succeeded,
            "create not confirmed; no retry"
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
        std::fs::write(
            &state_path,
            serde_json::to_vec(&json!({"runId":run_id,"botId":bot,"command":command}))?,
        )?;
        wait("created Bot selected", || {
            (runtime.snapshot().selected_bot.as_deref() == Some(&bot)
                && runtime.snapshot().notice.contains("已加载最近聊天记录"))
            .then_some(())
        })?;
        let marker = format!("NSH_PERMISSION_CASE_{run_id}");
        let send_id = runtime.send(marker.clone());
        let accepted = wait("send result", || {
            runtime.snapshot().send_results.get(&send_id).copied()
        })?;
        ensure!(accepted, "send failed");
        runtime.acknowledge_send(send_id);
        let first = card(&runtime, &bot, &format!("{marker}-tool-0"))?;
        emit(json!({"event":"pending_card","entryId":first.id,"botId":bot,"data":first.data}))?;
        let allow = action(
            &runtime,
            "allow_once",
            "respondPermission",
            json!({"entryId":first.id,"optionId":"allow-once"}),
        )?;
        ensure!(allow.outcome == ApiActionOutcome::Succeeded, "allow failed");
        answered(&runtime, &first.id, "allow-once")?;
        let second = card(&runtime, &bot, &format!("{marker}-tool-1"))?;
        ensure!(second.id != first.id, "same permission identity");
        emit(json!({"event":"pending_card","entryId":second.id,"botId":bot,"data":second.data}))?;
        for (stage, body) in [
            ("stale", json!({"entryId":first.id,"optionId":"allow-once"})),
            (
                "unknown",
                json!({"entryId":uuid::Uuid::new_v4().to_string(),"optionId":"allow-once"}),
            ),
            (
                "invalid_option",
                json!({"entryId":second.id,"optionId":"not-an-option"}),
            ),
        ] {
            let result = action(&runtime, stage, "respondPermission", body)?;
            let state = runtime.snapshot();
            let isolated = state
                .messages
                .iter()
                .any(|message| message.id == second.id && message.data == second.data);
            let rejected = result.outcome == ApiActionOutcome::Rejected
                && !state.notice.contains(&format!("{stage}成功"));
            negatives_rejected &= rejected && isolated;
            emit(
                json!({"event":"negative_verdict","stage":stage,"rejected":rejected,"otherPendingUnchanged":isolated}),
            )?;
            ensure!(isolated, "negative request consumed another permission");
        }
        let reject = action(
            &runtime,
            "reject_once",
            "respondPermission",
            json!({"entryId":second.id,"optionId":"reject-once"}),
        )?;
        ensure!(
            reject.outcome == ApiActionOutcome::Succeeded,
            "reject failed"
        );
        answered(&runtime, &second.id, "reject-once")?;
        wait("independent ACP final", || {
            let state = runtime.snapshot();
            (state.response_state == "replied"
                && state.messages.iter().any(|message| {
                    message.kind == "agent"
                        && message.data["final"] == true
                        && message.text == format!("{marker}_DONE")
                }))
            .then_some(())
        })?;
        ensure!(
            !runtime
                .snapshot()
                .messages
                .iter()
                .any(|message| message.kind == "permission" && message.data["status"] == "pending"),
            "pending remains"
        );
        emit(
            json!({"event":"turn_complete","botId":bot,"marker":marker,"pendingCount":0,"responseState":runtime.snapshot().response_state}),
        )?;
    } else {
        ensure!(phase == "cleanup", "unsupported phase");
    }
    let saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
    ensure!(saved["runId"] == run_id, "wrong run");
    let bot = saved["botId"].as_str().context("no confirmed Bot")?;
    let identity = wait("cleanup identity", || {
        runtime
            .snapshot()
            .bots
            .into_iter()
            .find(|item| item.id == bot)
    })?;
    ensure!(
        identity.name == format!("NSH Runtime Permissions {run_id}")
            && identity.config["command"] == saved["command"],
        "wrong cleanup Bot"
    );
    let deleted = action(&runtime, "delete", "deleteBot", json!({"botId":bot}))?;
    ensure!(
        deleted.outcome == ApiActionOutcome::Succeeded
            && deleted.target_bot_id.as_deref() == Some(bot),
        "delete not confirmed"
    );
    wait("Bot absence", || {
        (!runtime.snapshot().bots.iter().any(|item| item.id == bot)).then_some(())
    })?;
    std::fs::write(
        &state_path,
        serde_json::to_vec(&json!({"runId":run_id,"deleted":true,"deletedBotId":bot}))?,
    )?;
    emit(json!({"event":"fixture_deleted","botId":bot}))?;
    runtime.remote().close_and_join();
    drop(runtime);
    ensure!(
        negatives_rejected,
        "negative permission request reported success/unknown; see negative_verdict"
    );
    emit(json!({"event":"complete","phase":phase}))
}

fn main() {
    if let Err(error) = run() {
        let _ = emit(json!({"event":"failed","error":format!("{error:#}")}));
        std::process::exit(1);
    }
}
