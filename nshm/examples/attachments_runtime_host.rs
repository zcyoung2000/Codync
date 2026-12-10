use anyhow::{Context, Result, ensure};
use codync_nshm::{ApiActionOutcome, Runtime, UploadFile};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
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

fn action(runtime: &Runtime, stage: &str, method: &str, body: Value) -> Result<String> {
    let id = runtime
        .try_tracked_api_action(method, body, stage)
        .map_err(|error| anyhow::anyhow!("admission: {error:?}"))?;
    emit(json!({"event":"submitted","stage":stage,"method":method,"requestId":id}))?;
    let receipt = wait(stage, || {
        runtime.snapshot().api_action_receipts.get(&id).cloned()
    })?;
    emit(
        json!({"event":"receipt","stage":stage,"requestId":id,"targetBotId":receipt.target_bot_id,
        "outcome":format!("{:?}",receipt.outcome),"message":receipt.message}),
    )?;
    ensure!(receipt.id == id && receipt.label == stage, "wrong receipt");
    runtime.acknowledge_api_action(id);
    wait("receipt ACK", || {
        (!runtime.snapshot().api_action_receipts.contains_key(&id)).then_some(())
    })?;
    ensure!(
        receipt.outcome == ApiActionOutcome::Succeeded,
        "{stage}: not successful; no retry"
    );
    receipt.target_bot_id.context("missing confirmed Bot ID")
}

fn select(runtime: &Runtime, bot: &str) -> Result<()> {
    let generation = runtime.snapshot().history_request_generation;
    runtime.select(bot.to_owned());
    wait("history", || {
        let state = runtime.snapshot();
        (state.selected_bot.as_deref() == Some(bot)
            && state.history_request_generation > generation
            && state.notice.contains("已加载最近聊天记录"))
        .then_some(())
    })
}

fn transcript(runtime: &Runtime) -> Value {
    json!(runtime.snapshot().messages.iter().filter(|message| matches!(message.kind.as_str(), "user" | "agent"))
        .map(|message|json!({"id":message.id,"botId":message.bot_id,"seq":message.seq,"kind":message.kind,
            "text":message.text,"attachments":message.data.get("attachments"),"final":message.data.get("final")}))
        .collect::<Vec<_>>())
}

fn upload(path: &Path) -> UploadFile {
    UploadFile {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        path: path.into(),
        size: std::fs::metadata(path).map_or(0, |value| value.len()),
    }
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
        "fixture Host must be independently managed"
    );
    emit(json!({"event":"connected","phase":phase,"version":runtime.snapshot().host_version}))?;
    if phase == "write" {
        ensure!(
            !state_path.exists(),
            "create already attempted; do not retry"
        );
        std::fs::write(&state_path, serde_json::to_vec(&json!({"runId":run_id}))?)?;
        let command = std::env::var("CODYNC_QA_AGENT_COMMAND")?;
        let name = format!("NSH Runtime Attachments {run_id}");
        let bot = action(
            &runtime,
            "create",
            "createBot",
            json!({"name":name,"backend":"custom","command":command,
            "cwd":home,"mode":"auto","skills":[],"connectors":[]}),
        )?;
        let identity = wait("Bot identity", || {
            runtime
                .snapshot()
                .bots
                .into_iter()
                .find(|item| item.id == bot)
        })?;
        ensure!(
            identity.name == name
                && identity.config["command"] == command
                && identity.backend == "custom",
            "wrong fixture Bot"
        );
        let mut saved = json!({"runId":run_id,"botId":bot,"command":command});
        std::fs::write(&state_path, serde_json::to_vec(&saved)?)?;
        select(&runtime, &bot)?;
        let before = transcript(&runtime);
        for (file, reason) in [
            ("missing.txt", "读取附件信息失败"),
            ("unreadable.txt", "打开附件失败"),
        ] {
            let path = home.join("attachment-inputs").join(file);
            ensure!(
                std::fs::read(&path).is_err(),
                "negative fixture unexpectedly readable"
            );
            let id = runtime.send_with_files(
                format!("NSH_ATTACHMENT_REJECTED_{file}_{run_id}"),
                vec![upload(&path)],
            );
            let accepted = wait("negative send result", || {
                runtime.snapshot().send_results.get(&id).copied()
            })?;
            ensure!(
                !accepted
                    && runtime.snapshot().response_state == "failed"
                    && runtime.snapshot().notice.contains(reason),
                "local error did not fail correctly: {}",
                runtime.snapshot().notice
            );
            ensure!(
                transcript(&runtime) == before,
                "failed attachment inserted a user entry"
            );
            emit(
                json!({"event":"local_read_rejected","requestId":id,"fixture":file,"notice":runtime.snapshot().notice}),
            )?;
            runtime.acknowledge_send(id);
        }
        let marker = format!("NSH_ATTACHMENT_CASE_{run_id}");
        let files: Vec<_> = ["qa-note.txt", "qa-pixel.png"]
            .iter()
            .map(|name| upload(&home.join("attachment-inputs").join(name)))
            .collect();
        let id = runtime.send_with_files(marker.clone(), files);
        emit(json!({"event":"attachment_send_submitted","requestId":id,"marker":marker}))?;
        let accepted = wait("attachment send result", || {
            runtime.snapshot().send_results.get(&id).copied()
        })?;
        ensure!(accepted, "send failed: {}", runtime.snapshot().notice);
        runtime.acknowledge_send(id);
        let user = wait("attachment user entry", || {
            runtime.snapshot().messages.into_iter().find(|message| {
                message.bot_id == bot && message.kind == "user" && message.text == marker
            })
        })?;
        let attachments = user.data["attachments"]
            .as_array()
            .context("missing structured attachments")?;
        ensure!(attachments.len() == 2, "wrong attachment count");
        for name in ["qa-note.txt", "qa-pixel.png"] {
            let meta = attachments
                .iter()
                .find(|meta| meta["name"] == name)
                .context("attachment name missing")?;
            uuid::Uuid::parse_str(meta["id"].as_str().context("upload id missing")?)?;
            ensure!(
                meta["size"].as_u64()
                    == Some(std::fs::metadata(home.join("attachment-inputs").join(name))?.len()),
                "attachment size mismatch"
            );
        }
        emit(
            json!({"event":"attachment_user_readback","requestId":id,"userId":user.id,"seq":user.seq,"attachments":attachments}),
        )?;
        wait("independent ACP final", || {
            let snapshot = runtime.snapshot();
            (snapshot.response_state == "replied"
                && snapshot.messages.iter().any(|message| {
                    message.kind == "agent"
                        && message.seq > user.seq
                        && message.data["final"] == true
                        && message.text == format!("{marker}_RECEIVED")
                }))
            .then_some(())
        })?;
        let expected = transcript(&runtime);
        select(&runtime, &bot)?;
        ensure!(
            transcript(&runtime) == expected,
            "reselect lost attachment metadata"
        );
        saved["transcript"] = expected;
        saved["attachments"] = json!(attachments);
        saved["userId"] = json!(user.id);
        std::fs::write(&state_path, serde_json::to_vec(&saved)?)?;
        emit(json!({"event":"reselect_history_exact","transcript":saved["transcript"]}))?;
    } else {
        let saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
        ensure!(saved["runId"] == run_id, "wrong run");
        let bot = saved["botId"].as_str().context("no confirmed Bot")?;
        let identity = wait("Bot identity", || {
            runtime
                .snapshot()
                .bots
                .into_iter()
                .find(|item| item.id == bot)
        })?;
        ensure!(
            identity.name == format!("NSH Runtime Attachments {run_id}")
                && identity.config["command"] == saved["command"],
            "wrong Bot"
        );
        if phase == "read-delete" {
            select(&runtime, bot)?;
            ensure!(
                transcript(&runtime) == saved["transcript"],
                "restart lost exact attachment history: {}",
                transcript(&runtime)
            );
            emit(json!({"event":"restart_history_exact","transcript":transcript(&runtime)}))?;
            let downloads = home.join("attachment-downloads");
            std::fs::create_dir(&downloads)?;
            for meta in saved["attachments"]
                .as_array()
                .context("saved attachments missing")?
            {
                let name = meta["name"].as_str().context("missing name")?;
                let path = downloads.join(name);
                let expected = std::fs::read(home.join("attachment-inputs").join(name))?;
                runtime.save_upload(
                    bot.to_owned(),
                    meta["id"].as_str().context("missing upload id")?.to_owned(),
                    name.to_owned(),
                    path.clone(),
                );
                wait("Runtime download", || {
                    std::fs::read(&path)
                        .ok()
                        .filter(|bytes| *bytes == expected)
                        .map(|_| ())
                })?;
                emit(
                    json!({"event":"restart_download_exact","id":meta["id"],"name":name,"size":expected.len(),"sha256":Sha256::digest(&expected).iter().map(|byte|format!("{byte:02x}")).collect::<String>()}),
                )?;
            }
        } else {
            ensure!(phase == "cleanup", "unsupported phase");
        }
        ensure!(
            action(&runtime, "delete", "deleteBot", json!({"botId":bot}))? == bot,
            "wrong delete target"
        );
        wait("Bot absence", || {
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
        let _ = emit(json!({"event":"failed","error":format!("{error:#}")}));
        std::process::exit(1);
    }
}
