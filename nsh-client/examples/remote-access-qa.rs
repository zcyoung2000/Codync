//! Bounded real-Host/crypto/mirror proof. Generated peer != physical phone.
//! Build first, then execute this binary through tools/isolated-nsh.py.
use codync_nshm::remote::{
    channel::{Channel, PinnedComputer},
    cloud::DeviceIdentity,
    host::{LocalHost, PairingDecision},
    runtime::{RemoteAction, RemoteReply},
    secrets::Secret,
};
use nsh_app_codync_nsh::remote_chat::{Call, RemoteChat};
use serde_json::json;
use std::{
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct OwnedHost(Child);
impl Drop for OwnedHost {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn wait(mut condition: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(25);
    while !condition() {
        assert!(Instant::now() < end, "isolated protocol deadline");
        std::thread::sleep(Duration::from_millis(50));
    }
}
fn pump(
    channel: &mut Channel,
    state: &mut RemoteChat,
    id: &str,
    mut done: impl FnMut(&RemoteChat) -> bool,
) {
    let end = Instant::now() + Duration::from_secs(25);
    while !done(state) {
        assert!(Instant::now() < end, "encrypted event deadline");
        if let Some(event) = channel
            .poll(Duration::from_millis(100))
            .expect("encrypted poll")
        {
            state.apply(id, &event);
        }
    }
}
fn call(channel: &mut Channel, state: &mut RemoteChat, id: u64, command: Call) {
    let (method, body) = command.rpc().expect("RPC");
    state.track(id, command);
    let value = channel
        .call(method, body, Duration::from_secs(10))
        .expect("encrypted RPC");
    state.complete(&RemoteReply {
        id,
        action: RemoteAction::ChannelCall,
        succeeded: true,
        error: None,
        value: Some(value),
    });
}
fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let out = root.join(".nsh/validation-remote-chat");
    std::fs::create_dir_all(&out).unwrap();
    let home = tempfile::Builder::new()
        .prefix("r-")
        .tempdir_in(root.join(".nsh/validation-native"))
        .unwrap();
    let data = home.path().join(".codync");
    std::fs::create_dir(&data).unwrap();
    let status=Command::new("python3").args(["-c","import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('CREATE TABLE kv(k TEXT PRIMARY KEY,v TEXT NOT NULL)'); c.execute(\"INSERT INTO kv VALUES('analytics_enabled','false')\"); c.commit()"]).arg(data.join("codync.db")).status().unwrap();
    assert!(status.success());
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let base = format!("http://127.0.0.1:{port}");
    let mut host = OwnedHost(
        Command::new("/opt/homebrew/bin/codync-host")
            .args(["serve", "--bind", "127.0.0.1", "--port", &port.to_string()])
            .env_clear()
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
            .env("HOME", home.path())
            .env("CODYNC_HOME", &data)
            .env("CODYNC_CLOUD", "off")
            .env("CODYNC_CLOUD_URL", "http://127.0.0.1:1")
            .env("NSH_QA_CONTROLLED", "1")
            .env("NSH_QA_WIRE", out.join("acp-wire.jsonl"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    println!("stage: isolated Host starting");
    wait(|| {
        assert!(
            host.0.try_wait().unwrap().is_none(),
            "isolated Host exited before readiness"
        );
        data.join("token").exists()
    });
    let token = std::fs::read_to_string(data.join("token")).unwrap();
    let api = LocalHost::new(&base, Secret::new(token.trim())).unwrap();
    wait(|| api.call("hello", json!({})).is_ok());
    let hello = api.call("hello", json!({})).unwrap();
    let computer = PinnedComputer::new(
        hello["computerId"].as_str().unwrap(),
        hello["signKey"].as_str().unwrap(),
    )
    .unwrap();
    println!("stage: isolated Host ready");
    let identity = DeviceIdentity::generate();
    assert!(Channel::direct(&base, &computer, &identity, false).is_err());
    let offer = api.pairing(false).unwrap();
    let url = reqwest::Url::parse(&offer.pairing_url).unwrap();
    let code = url
        .query_pairs()
        .find(|(key, _)| key == "code")
        .unwrap()
        .1
        .into_owned();
    let mut pairing = Channel::direct(&base, &computer, &identity, true).unwrap();
    let pair_body = json!({"code":code,"name":"NSH protocol peer","platform":"macos"});
    assert!(api.devices().unwrap().is_empty());
    let native = std::env::args().any(|a| a == "--native");
    if native {
        let nsh = PathBuf::from(std::env::var("NSH_REAL_HOME").unwrap()).join(".local/bin/nsh");
        let log = std::fs::File::create(out.join("pairing-native.log")).unwrap();
        let mut app = Command::new(nsh)
            .args([
                "test",
                "nsh-client/RemotePairing.test.tsx",
                "--target",
                "macos",
            ])
            .current_dir(&root)
            .env("HOME", home.path())
            .env("CODYNC_HOME", &data)
            .env("CODYNC_URL", &base)
            .env("CODYNC_PORT", port.to_string())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let end = Instant::now() + Duration::from_secs(90);
        let mut requested = false;
        let status = loop {
            if !requested
                && std::fs::read_to_string(out.join("pairing-native.log"))
                    .unwrap_or_default()
                    .contains("PAIRING_PAGE_READY")
            {
                pairing.request("pair", pair_body.clone()).unwrap();
                wait(|| !api.pairing_requests().unwrap().is_empty());
                assert!(api.devices().unwrap().is_empty());
                requested = true;
                println!(
                    "stage: request created after native page initial refresh; waiting for automatic discovery"
                );
            }
            if let Some(status) = app.try_wait().unwrap() {
                break status;
            }
            if Instant::now() > end {
                let _ = app.kill();
                let _ = app.wait();
                panic!("native pairing deadline");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        assert!(
            status.success(),
            "native pairing UI failed; inspect safe log"
        );
    } else {
        pairing.request("pair", pair_body).unwrap();
        wait(|| !api.pairing_requests().unwrap().is_empty());
        assert!(api.devices().unwrap().is_empty());
        let pending = api.pairing_requests().unwrap().remove(0);
        api.decide_pairing(&pending.request_id, PairingDecision::PhoneOnly)
            .unwrap();
    }
    let pair_result = pairing.receive(Duration::from_secs(5)).unwrap();
    assert!(pair_result.get("ok").is_some());
    assert_eq!(api.devices().unwrap().len(), 1);
    drop(pairing);
    let mut channel = Channel::direct(&base, &computer, &identity, false).unwrap();
    let mut state = RemoteChat::default();
    state.begin(&computer.id, &hello);
    let sub = channel.subscribe_events(0).unwrap();
    state.track(1, Call::Subscribe);
    state.complete(&RemoteReply {
        id: 1,
        action: RemoteAction::SubscribeEvents,
        succeeded: true,
        error: None,
        value: Some(json!({"subscriptionId":sub})),
    });
    pump(&mut channel, &mut state, &computer.id, |s| s.ready);
    let command = format!(
        "/usr/bin/python3 '{}' --agent",
        root.join("tools/controlled-chat-qa.py").display()
    );
    let bot=api.call("createBot",json!({"name":"Encrypted message QA","backend":"custom","command":command,"cwd":home.path()})).unwrap()["bot"].clone();
    let id = bot["id"].as_str().unwrap().to_owned();
    pump(&mut channel, &mut state, &computer.id, |s| {
        s.bots.contains_key(&id)
    });
    let history = state.select(&id).unwrap();
    call(&mut channel, &mut state, 2, history);
    let marker = "NSH_REMOTE_ENCRYPTED";
    state.drafts.insert(id.clone(), marker.into());
    call(
        &mut channel,
        &mut state,
        3,
        Call::Send {
            bot: id.clone(),
            text: marker.into(),
        },
    );
    pump(&mut channel, &mut state, &computer.id, |s| {
        s.visible_entries()
            .iter()
            .any(|e| e["kind"] == "agent" && e["data"]["text"] == format!("{marker}_DONE"))
    });
    assert!(
        api.call("history", json!({"botId":id})).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "user" && e["data"]["text"] == marker)
    );
    api.call("send", json!({"botId":id,"text":"NSH_REMOTE_FROM_LOCAL"}))
        .unwrap();
    pump(&mut channel, &mut state, &computer.id, |s| {
        s.visible_entries()
            .iter()
            .any(|e| e["kind"] == "agent" && e["data"]["text"] == "NSH_REMOTE_FROM_LOCAL_DONE")
    });
    let entries = state.visible_entries().len();
    channel.close();
    drop(channel);
    api.call(
        "send",
        json!({"botId":id,"text":"NSH_REMOTE_DISCONNECTED_HISTORY"}),
    )
    .unwrap();
    wait(|| {
        api.call("history", json!({"botId":id})).unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| {
                e["kind"] == "agent" && e["data"]["text"] == "NSH_REMOTE_DISCONNECTED_HISTORY_DONE"
            })
    });
    let mut channel = Channel::direct(&base, &computer, &identity, false).unwrap();
    state.begin(&computer.id, &hello);
    let sub = channel.subscribe_events(0).unwrap();
    state.track(10, Call::Subscribe);
    state.complete(&RemoteReply {
        id: 10,
        action: RemoteAction::SubscribeEvents,
        succeeded: true,
        error: None,
        value: Some(json!({"subscriptionId":sub})),
    });
    pump(&mut channel, &mut state, &computer.id, |s| {
        s.ready && s.bots.contains_key(&id)
    });
    let history = state.select(&id).unwrap();
    call(&mut channel, &mut state, 11, history);
    assert!(state.visible_entries().len() > entries);
    assert!(
        state
            .visible_entries()
            .iter()
            .any(|e| e["data"]["text"] == "NSH_REMOTE_DISCONNECTED_HISTORY_DONE")
    );
    api.revoke_device(&identity.public_key_b64()).unwrap();
    assert!(api.devices().unwrap().is_empty());
    assert!(
        channel
            .call("hello", json!({}), Duration::from_secs(3))
            .is_err()
    );
    assert!(Channel::direct(&base, &computer, &identity, false).is_err());
    api.call("stop", json!({"botId":id})).unwrap();
    api.call("deleteBot", json!({"botId":id})).unwrap();
    host.0.kill().unwrap();
    host.0.wait().unwrap();
    let report = json!({"kind":"actual-isolated-host-encrypted-protocol-and-client-mirror","hostVersion":hello["version"],"nativePairingApproval":native,"nativeAutomaticPairingDiscovery":native,"peer":"generated in-memory test-protocol identity, NOT a real phone","realClerk":false,"realKeychain":false,"realModel":false,"agent":"deterministic ACP","unauthorizedRejected":true,"pendingDoesNotAuthorize":true,"pairingApproved":true,"encryptedSendAndReply":true,"localToEncryptedEvents":true,"reconnectHistory":true,"revocationClosesSession":true,"newSessionAfterRevokeRejected":true,"ownHostStopped":true,"ownBotDeleted":true,"success":true});
    std::fs::write(
        out.join("protocol-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("{}", report);
}
