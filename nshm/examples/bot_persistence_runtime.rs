use anyhow::{Context, Result, bail, ensure};
use codync_nshm::{ApiActionOutcome, ApiActionReceipt, Runtime};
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

fn wait_for<T>(stage: &str, mut read: impl FnMut() -> Option<T>) -> Result<T> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = read() {
            return Ok(value);
        }
        ensure!(
            Instant::now() < deadline,
            "{stage}: deadline exceeded; no mutation retried"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

fn action(runtime: &Runtime, stage: &str, method: &str, body: Value) -> Result<ApiActionReceipt> {
    let id = runtime
        .try_tracked_api_action(method, body, stage)
        .map_err(|error| anyhow::anyhow!("{stage}: admission rejected: {error:?}"))?;
    emit(json!({"stage": stage, "event": "submitted", "method": method, "requestId": id}))?;
    let receipt = wait_for(stage, || {
        runtime.snapshot().api_action_receipts.get(&id).cloned()
    })?;
    ensure!(
        receipt.id == id && receipt.label == stage,
        "{stage}: mismatched receipt"
    );
    emit(json!({"stage": stage, "event": "receipt", "requestId": id,
        "outcome": format!("{:?}", receipt.outcome), "targetBotId": receipt.target_bot_id,
        "message": receipt.message}))?;
    runtime.acknowledge_api_action(id);
    wait_for("receipt ACK", || {
        (!runtime.snapshot().api_action_receipts.contains_key(&id)).then_some(())
    })?;
    emit(json!({"stage": stage, "event": "acknowledged", "requestId": id}))?;
    ensure!(
        receipt.outcome == ApiActionOutcome::Succeeded,
        "{stage}: request {id} ended {:?}; no retry; inspect HTTP trace",
        receipt.outcome
    );
    Ok(receipt)
}

fn config(runtime: &Runtime, bot_id: &str) -> Result<Value> {
    wait_for("Runtime Bot readback", || {
        runtime
            .snapshot()
            .bots
            .iter()
            .find(|bot| bot.id == bot_id)
            .map(|bot| bot.config.clone())
    })
}

fn exact_fields(config: &Value) -> Result<Value> {
    let mut fields = serde_json::Map::new();
    for field in [
        "id",
        "name",
        "description",
        "backend",
        "command",
        "mode",
        "cwd",
        "projects",
        "pinned",
    ] {
        let value = config
            .get(field)
            .with_context(|| format!("required field missing: {field}"))?;
        ensure!(!value.is_null(), "required field null: {field}");
        fields.insert(field.to_owned(), value.clone());
    }
    Ok(Value::Object(fields))
}

fn assert_identity(config: &Value, run_id: &str, bot_id: &str) -> Result<()> {
    ensure!(
        config["id"] == bot_id && uuid::Uuid::parse_str(bot_id).is_ok(),
        "Bot ID mismatch"
    );
    ensure!(config["backend"] == "custom", "fixture backend mismatch");
    ensure!(
        config["command"] == "/usr/bin/false",
        "fixture command mismatch"
    );
    ensure!(
        config["name"]
            .as_str()
            .is_some_and(|name| name.ends_with(run_id)),
        "fixture run identity mismatch"
    );
    Ok(())
}

fn run() -> Result<()> {
    let phase = std::env::args()
        .nth(1)
        .context("expected write, read-delete or cleanup phase")?;
    let run_id = std::env::var("CODYNC_QA_RUN_ID")?;
    uuid::Uuid::parse_str(&run_id)?;
    let home = PathBuf::from(std::env::var("HOME")?);
    let store = PathBuf::from(std::env::var("CODYNC_HOME")?);
    let state_path = PathBuf::from(std::env::var("CODYNC_QA_STATE")?);
    ensure!(
        home.starts_with(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../.nsh/validation-native")
                .canonicalize()?
        ) && store == home.join(".codync")
            && state_path.starts_with(&home),
        "fixture paths not isolated"
    );
    ensure!(
        std::env::var("CODYNC_DISABLE_ACCOUNT_BOOTSTRAP")? == "1",
        "account bootstrap must be disabled"
    );
    let fixture: Value = serde_json::from_str(include_str!(
        "../../nsh-client/fixtures/bot-persistence.json"
    ))?;
    let runtime = Runtime::start();
    runtime.refresh();
    let version = wait_for("Runtime connection", || {
        let snapshot = runtime.snapshot();
        (snapshot.online && !snapshot.host_version.is_empty() && snapshot.catch_up_remaining == 0)
            .then_some(snapshot.host_version)
    })?;
    ensure!(
        !runtime.snapshot().host_owned,
        "Runtime must not own/stop the external fixture Host"
    );
    emit(json!({"phase": phase, "event": "runtime_connected", "hostVersion": version}))?;
    if phase == "write" {
        ensure!(
            !state_path.exists(),
            "state file already exists; refusing another create"
        );
        let workspace = home.join("bot-persistence-workspace");
        let project = home.join("bot-persistence-project");
        std::fs::create_dir_all(&workspace)?;
        std::fs::create_dir_all(&project)?;
        let name = format!(
            "{} {run_id}",
            fixture["initialName"].as_str().context("fixture name")?
        );
        std::fs::write(
            &state_path,
            serde_json::to_vec(&json!({"runId": run_id, "creation": "not_yet_observed"}))?,
        )?;
        let receipt = action(
            &runtime,
            "create",
            "createBot",
            json!({
                "name": name, "description": fixture["initialInstructions"], "backend": "custom",
                "command": fixture["command"], "mode": fixture["mode"], "cwd": workspace,
                "projects": [project], "pinned": true, "notify": false, "skills": [], "connectors": []
            }),
        )?;
        let bot_id = receipt
            .target_bot_id
            .context("create receipt missing Bot ID; do not retry or guess cleanup")?;
        let created = config(&runtime, &bot_id)?;
        assert_identity(&created, &run_id, &bot_id)?;
        std::fs::write(
            &state_path,
            serde_json::to_vec(
                &json!({"runId": run_id, "botId": bot_id, "createdIdentityVerified": true}),
            )?,
        )?;
        let original = exact_fields(&created)?;
        ensure!(
            original["name"] == name && original["description"] == fixture["initialInstructions"],
            "create name/instructions mismatch"
        );
        ensure!(
            original["mode"] == fixture["mode"] && original["pinned"] == true,
            "create mode/pinned mismatch"
        );
        ensure!(
            original["cwd"]
                == store
                    .join("bots")
                    .join(&bot_id)
                    .join("workspace")
                    .to_string_lossy()
                    .as_ref(),
            "unexpected Host-managed workspace"
        );
        ensure!(
            original["projects"] == json!([workspace, project]),
            "project paths did not round-trip exactly"
        );
        emit(
            json!({"stage": "create", "event": "config_readback", "fields": original,
            "permissionReadback": created.get("permission"), "permissionAcceptance": "not_claimed; not requested"}),
        )?;
        let saved_name = format!(
            "{} {run_id}",
            fixture["savedName"]
                .as_str()
                .context("saved fixture name")?
        );
        let receipt = action(
            &runtime,
            "update",
            "updateBot",
            json!({"id": bot_id,
            "name": saved_name, "description": fixture["savedInstructions"]}),
        )?;
        ensure!(
            receipt.target_bot_id.as_deref() == Some(&bot_id),
            "update receipt target mismatch"
        );
        let updated = exact_fields(&config(&runtime, &bot_id)?)?;
        let mut expected = original.clone();
        expected["name"] = json!(saved_name);
        expected["description"] = fixture["savedInstructions"].clone();
        ensure!(
            updated == expected,
            "update exact field comparison failed: {updated}"
        );
        std::fs::write(
            &state_path,
            serde_json::to_vec(&json!({"runId": run_id, "botId": bot_id, "expected": expected}))?,
        )?;
        emit(json!({"stage": "update", "event": "config_readback", "fields": updated}))?;
    } else if phase == "read-delete" || phase == "cleanup" {
        let saved: Value = serde_json::from_slice(&std::fs::read(&state_path)?)?;
        ensure!(
            saved["runId"] == run_id,
            "state belongs to another fixture run"
        );
        let bot_id = saved["botId"]
            .as_str()
            .context("no confirmed Bot identity; preserve isolated data, do not guess/delete")?;
        let current = config(&runtime, bot_id)?;
        assert_identity(&current, &run_id, bot_id)?;
        if phase == "read-delete" {
            let expected = saved.get("expected").context("no saved expected fields")?;
            let restored = exact_fields(&current)?;
            ensure!(
                &restored == expected,
                "post-restart fields differ: {restored}"
            );
            emit(json!({"stage": "restart", "event": "exact_readback", "fields": restored}))?;
        }
        let receipt = action(&runtime, "delete", "deleteBot", json!({"botId": bot_id}))?;
        ensure!(
            receipt.target_bot_id.as_deref() == Some(bot_id),
            "delete receipt target mismatch"
        );
        wait_for("SSE deletion readback", || {
            (!runtime.snapshot().bots.iter().any(|bot| bot.id == bot_id)).then_some(())
        })?;
        emit(json!({"stage": "delete", "event": "absent_from_runtime_roster", "botId": bot_id}))?;
        std::fs::write(
            &state_path,
            serde_json::to_vec(&json!({"runId": run_id, "deletedBotId": bot_id, "deleted": true}))?,
        )?;
    } else {
        bail!("unsupported phase; no mutation performed");
    }
    runtime.remote().close_and_join();
    drop(runtime);
    emit(json!({"phase": phase, "event": "complete"}))
}

fn main() {
    if let Err(error) = run() {
        let _ = emit(json!({"event": "failed", "error": format!("{error:#}")}));
        std::process::exit(1);
    }
}
