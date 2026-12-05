//! Isolated live encrypted feature QA. Generated peer/controlled ACP, never a real account or phone.
use codync_nshm::remote::{
    channel::{Channel, PinnedComputer},
    cloud::DeviceIdentity,
    host::{LocalHost, PairingDecision},
    secrets::Secret,
};
use serde_json::{Value, json};
use std::os::unix::process::CommandExt;
use std::{
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
#[path = "remote-features-qa/broker.rs"]
mod broker;
struct Host {
    child: Child,
    _home: tempfile::TempDir,
    api: LocalHost,
    computer: PinnedComputer,
    base: String,
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn until(mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(Instant::now() < end, "isolated QA deadline");
        std::thread::sleep(Duration::from_millis(30));
    }
}
impl Host {
    fn start(root: &Path, out: &Path) -> Self {
        let home = tempfile::Builder::new()
            .prefix("f-")
            .tempdir_in(root.join(".nsh/validation-native"))
            .unwrap();
        let data = home.path().join(".codync");
        std::fs::create_dir(&data).unwrap();
        let setup=Command::new("python3").args(["-c","import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('CREATE TABLE kv(k TEXT PRIMARY KEY,v TEXT NOT NULL)'); c.execute(\"INSERT INTO kv VALUES('analytics_enabled','0')\"); c.commit()"]).arg(data.join("codync.db")).status().unwrap();
        assert!(setup.success());
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let base = format!("http://127.0.0.1:{port}");
        let mut child = Command::new("/opt/homebrew/bin/codync-host")
            .args(["serve", "--bind", "127.0.0.1", "--port", &port.to_string()])
            .env_clear()
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
            .env("HOME", home.path())
            .env("CODYNC_HOME", &data)
            .env("CODYNC_CLOUD", "off")
            .env("CODYNC_CLOUD_URL", "http://127.0.0.1:1")
            .env("NSH_QA_CONTROLLED", "1")
            .env("NSH_QA_FEATURE_HOME", home.path())
            .env("NSH_QA_WIRE", out.join("acp-wire.jsonl"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        until(|| {
            assert!(child.try_wait().unwrap().is_none(), "own Host exited");
            data.join("token").exists()
        });
        let token = std::fs::read_to_string(data.join("token")).unwrap();
        let api = LocalHost::new(&base, Secret::new(token.trim())).unwrap();
        until(|| api.call("hello", json!({})).is_ok());
        let h = api.call("hello", json!({})).unwrap();
        let computer = PinnedComputer::new(
            h["computerId"].as_str().unwrap(),
            h["signKey"].as_str().unwrap(),
        )
        .unwrap();
        Self {
            child,
            _home: home,
            api,
            computer,
            base,
        }
    }
    fn pair(&self) -> (Channel, DeviceIdentity) {
        let identity = DeviceIdentity::generate();
        let offer = self.api.pairing(false).unwrap();
        let url = reqwest::Url::parse(&offer.pairing_url).unwrap();
        let code = url
            .query_pairs()
            .find(|(k, _)| k == "code")
            .unwrap()
            .1
            .into_owned();
        let mut pair = Channel::direct(&self.base, &self.computer, &identity, true).unwrap();
        pair.request(
            "pair",
            json!({"code":code,"name":"NSH feature protocol peer","platform":"macos"}),
        )
        .unwrap();
        until(|| !self.api.pairing_requests().unwrap().is_empty());
        let r = self.api.pairing_requests().unwrap().remove(0);
        self.api
            .decide_pairing(&r.request_id, PairingDecision::PhoneOnly)
            .unwrap();
        assert!(
            pair.receive(Duration::from_secs(4))
                .unwrap()
                .get("ok")
                .is_some()
        );
        drop(pair);
        (
            Channel::direct(&self.base, &self.computer, &identity, false).unwrap(),
            identity,
        )
    }
}
fn rpc(channel: &mut Channel, method: &str, body: Value) -> Value {
    channel
        .call(method, body, Duration::from_secs(15))
        .expect("isolated encrypted RPC")
}
fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let conversation = std::env::args().any(|a| a == "--conversation");
    let regression = std::env::args().any(|a| a == "--regression");
    let mut out = root.join(if conversation {
        ".nsh/validation-remote-conversation"
    } else {
        ".nsh/validation-remote-features"
    });
    if regression {
        out = out.join("regression");
    }
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("acp-wire.jsonl"), b"").unwrap();
    let mut host = Host::start(&root, &out);
    let (mut channel, _identity) = host.pair();
    let hello = rpc(&mut channel, "hello", json!({}));
    let mut evidence = json!({"hostVersion":hello["version"],"helloFlags":{},"helloKeys":hello.as_object().unwrap().keys().cloned().collect::<Vec<_>>(),"backends":hello["backends"].as_array().unwrap().iter().map(|b|json!({"id":b["id"],"name":b["name"],"installed":b["installed"],"signedIn":b["signedIn"]})).collect::<Vec<_>>()});
    for (k, v) in hello.as_object().unwrap() {
        if v.is_boolean() {
            evidence["helloFlags"][k] = v.clone();
        }
    }
    let command = format!(
        "/usr/bin/python3 '{}' --agent",
        root.join("tools/controlled-chat-qa.py").display()
    );
    let bot=rpc(&mut channel,"createBot",json!({"name":"Remote feature QA","backend":"custom","command":command,"cwd":host._home.path()}))["bot"].clone();
    let id = bot["id"].as_str().unwrap().to_owned();
    if std::env::args().any(|a| a == "--shared-probe") {
        broker::prepare_files(host._home.path());
        rpc(
            &mut channel,
            "send",
            json!({"botId":id,"text":"NSH_REMOTE_SHARED_FILES"}),
        );
        let mut entries = Vec::new();
        until(|| {
            entries = host.api.call("history", json!({"botId":id})).unwrap()["entries"]
                .as_array()
                .unwrap()
                .clone();
            entries
                .iter()
                .filter(|e| e["data"]["files"].as_array().is_some_and(|f| !f.is_empty()))
                .count()
                == 2
                || entries.iter().any(|e| {
                    e["kind"] == "notice"
                        && e["data"]["text"]
                            .as_str()
                            .is_some_and(|t| t.contains("failed"))
                })
        });
        let mut reads = 0;
        for e in &entries {
            for f in e["data"]["files"].as_array().into_iter().flatten() {
                let value = rpc(
                    &mut channel,
                    "readFile",
                    json!({"entryId":e["id"],"fileId":f["id"],"offset":0}),
                );
                assert!(value["size"].as_u64().is_some());
                reads += 1;
            }
        }
        let success = reads == 2;
        let mut report = json!({"realHost":true,"encrypted":true,"sharedEntries":reads,"success":success,"entryKinds":entries.iter().map(|e|e["kind"].clone()).collect::<Vec<_>>()});
        host.api.call("deleteBot", json!({"botId":id})).unwrap();
        let _ = host.child.kill();
        report["ownHostStopped"] = json!(host.child.wait().is_ok());
        std::fs::write(
            out.join("shared-probe.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        println!("{report}");
        assert!(
            success,
            "isolated shared probe, see redacted ACP diagnostic"
        );
        return;
    }
    if std::env::args().any(|a| a == "--native") {
        std::fs::write(
            out.join("host-capabilities.json"),
            serde_json::to_vec_pretty(&evidence).unwrap(),
        )
        .unwrap();
        let success = broker::run(
            &host,
            channel,
            _identity,
            &id,
            &out,
            conversation && !regression,
        );
        let _ = host.child.kill();
        let stopped = host.child.wait().is_ok();
        drop(host);
        let path = out.join("native-protocol-report.json");
        let mut report: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        report["ownHostStopped"] = json!(stopped);
        std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
        assert!(success, "native feature evidence (see native.log)");
        return;
    }
    let sub = channel.subscribe_events(0).unwrap();
    rpc(
        &mut channel,
        "send",
        json!({"botId":id,"text":"NSH_REMOTE_FEATURE_PROBE"}),
    );
    let mut models = Value::Null;
    let mut kinds = std::collections::BTreeSet::new();
    let end = Instant::now() + Duration::from_secs(15);
    while Instant::now() < end {
        if let Some(e) = channel.poll(Duration::from_millis(100)).unwrap()
            && e["id"] == sub
        {
            if let Some(k) = e["ev"]["type"].as_str() {
                kinds.insert(k.to_owned());
            }
            if e["ev"]["type"] == "models" {
                models = e["ev"].clone();
            }
            if e["ev"]["entry"]["data"]["text"] == "NSH_REMOTE_FEATURE_PROBE_DONE" {
                break;
            }
        }
    }
    evidence["agentModelsCustom"] = match channel.call(
        "agentModels",
        json!({"backend":"custom"}),
        Duration::from_secs(4),
    ) {
        Ok(v) => v,
        Err(_) => json!({"unsupported":true}),
    };
    channel = Channel::direct(&host.base, &host.computer, &_identity, false).unwrap();
    let changed = rpc(
        &mut channel,
        "updateBot",
        json!({"id":id,"model":"qa-large","modelOptions":{"thinking":"high"}}),
    );
    evidence["updatedConfig"] =
        json!({"model":changed["bot"]["model"],"modelOptions":changed["bot"]["modelOptions"]});
    rpc(
        &mut channel,
        "send",
        json!({"botId":id,"text":"NSH_MODEL_REMOTE_CONTROL"}),
    );
    until(|| {
        host.api.call("history", json!({"botId":id})).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| {
                e["data"]["text"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("NSH_MODEL_OK"))
            })
    });
    evidence["effectiveModelReplies"] = json!(
        host.api.call("history", json!({"botId":id})).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["data"]["text"]
                .as_str()
                .filter(|t| t.starts_with("NSH_MODEL_OK")))
            .collect::<Vec<_>>()
    );
    rpc(
        &mut channel,
        "send",
        json!({"botId":id,"text":"NSH_APPROVE_REMOTE_PROBE"}),
    );
    let mut permission = Value::Null;
    until(|| {
        for e in host.api.call("history", json!({"botId":id})).unwrap()["entries"]
            .as_array()
            .unwrap()
        {
            if e["kind"] == "permission" && e["data"]["status"] == "pending" {
                permission = e.clone();
                return true;
            }
        }
        false
    });
    evidence["permissionShape"] = json!({"kind":permission["kind"],"data":permission["data"]});
    rpc(
        &mut channel,
        "respondPermission",
        json!({"entryId":permission["id"],"optionId":permission["data"]["options"][0]["optionId"]}),
    );
    evidence["modelsEvent"] = models;
    evidence["eventKinds"] = json!(kinds);
    evidence["botControlFields"] = json!({"backend":bot["backend"],"model":bot["model"],"modelOptions":bot["modelOptions"],"work":bot["work"]});
    rpc(&mut channel, "stop", json!({"botId":id}));
    rpc(&mut channel, "deleteBot", json!({"botId":id}));
    std::fs::write(
        out.join("capability-probe.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    println!("{}", evidence);
}
