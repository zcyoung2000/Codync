use anyhow::{Result, bail, ensure};
use codync_nshm::Runtime;
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn wait_for(stage: &str, mut predicate: impl FnMut() -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !predicate() {
        ensure!(Instant::now() < deadline, "{stage}: timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

fn main() -> Result<()> {
    let phase = std::env::args().nth(1).unwrap_or_default();
    let home = PathBuf::from(std::env::var("HOME")?);
    ensure!(
        home.starts_with(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../.nsh/validation-native")
                .canonicalize()?
        )
    );
    for key in [
        "CODYNC_HOME",
        "CODYNC_TOKEN",
        "CODYNC_TOKEN_FILE",
        "CODYNC_HOST_BIN",
    ] {
        ensure!(
            std::env::var_os(key).is_none(),
            "unexpected developer override: {key}"
        );
    }
    ensure!(std::env::var("PATH")? == "/usr/bin:/bin:/usr/sbin:/sbin");
    let runtime = Runtime::start();
    let result = (|| -> Result<()> {
        match phase.as_str() {
            "launch" => {
                runtime.start_host();
                wait_for("Host discovery/launch", || {
                    runtime.snapshot().host_owned
                        || runtime.snapshot().notice.contains("无法启动 Host")
                })?;
                let snapshot = runtime.snapshot();
                ensure!(
                    snapshot.host_owned,
                    "installed fixture outside PATH was not discovered: {}",
                    snapshot.notice
                );
                wait_for("fixture launch identity", || {
                    home.join("host-launched.json").exists()
                })?;
                runtime.refresh();
                wait_for("launched fixture connection", || {
                    runtime.snapshot().host_version == "desktop-startup-fixture"
                })?;
                ensure!(runtime.snapshot().online);
                runtime.stop_host();
                wait_for("owned Host stopped", || !runtime.snapshot().host_owned)?;
            }
            "read" => {
                runtime.refresh();
                wait_for("default token file connection", || {
                    runtime.snapshot().host_version == "desktop-startup-fixture"
                })?;
                ensure!(runtime.snapshot().online && !runtime.snapshot().host_owned);
            }
            "recover" => {
                runtime.refresh();
                wait_for("missing credential feedback", || {
                    runtime.snapshot().notice.contains("无法读取")
                })?;
                ensure!(!runtime.snapshot().online);
                println!(
                    "{}",
                    json!({"event":"missing-credential","notice":runtime.snapshot().notice})
                );
                std::fs::copy(home.join("recovery-token"), home.join(".codync/token"))?;
                runtime.refresh();
                wait_for("credential recovery without restart", || {
                    runtime.snapshot().host_version == "desktop-startup-fixture"
                })?;
                ensure!(runtime.snapshot().online);
            }
            "unauthorized" => {
                runtime.refresh();
                wait_for("authentication failure feedback", || {
                    runtime.snapshot().notice.contains("401")
                })?;
                ensure!(!runtime.snapshot().online);
            }
            "unavailable" => {
                runtime.refresh();
                wait_for("unavailable Host feedback", || {
                    let snapshot = runtime.snapshot();
                    (snapshot.notice.contains("Host 未运行")
                        || snapshot.notice.contains("Host 未连接"))
                        && snapshot.notice.contains("请先启动本机 Host")
                })?;
                ensure!(!runtime.snapshot().online && !runtime.snapshot().host_owned);
            }
            _ => bail!("unknown phase"),
        }
        println!(
            "{}",
            json!({"phase":phase,"passed":true,"online":runtime.snapshot().online,"hostOwned":runtime.snapshot().host_owned,"hostStatus":runtime.snapshot().host_status,"notice":runtime.snapshot().notice})
        );
        Ok(())
    })();
    if result.is_err() {
        eprintln!(
            "startup state: online={}, notice={}",
            runtime.snapshot().online,
            runtime.snapshot().notice
        );
    }
    runtime.remote().close_and_join();
    drop(runtime);
    result
}
