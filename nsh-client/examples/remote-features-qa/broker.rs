//! A bounded 0600 Unix test bridge forwards native UI requests to a real encrypted Channel.
//! No fake login, fake Host response, capability URL or private key crosses the bridge.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
pub(super) fn prepare_files(home: &Path) {
    let image=Command::new("python3").args(["-c","import struct,zlib,sys; w,h=320,180; raw=b''.join(b'\\0'+bytes(sum(([x%256,y%256,150,255] for x in range(w)),[])) for y in range(h)); chunk=lambda k,d:struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d)); open(sys.argv[1],'wb').write(b'\\x89PNG\\r\\n\\x1a\\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b''))"]).arg(home.join("qa-image.png")).status().unwrap();
    assert!(image.success());
    std::fs::write(
        home.join("qa-payload.bin"),
        (0..900_000).map(|i| (i % 251) as u8).collect::<Vec<_>>(),
    )
    .unwrap();
}
pub(super) fn run(
    host: &Host,
    channel: Channel,
    identity: DeviceIdentity,
    bot_id: &str,
    out: &Path,
    conversation: bool,
) -> bool {
    let socket = host._home.path().join("f.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let home = host._home.path().to_owned();
    prepare_files(&home);
    let api = host.api.clone();
    let base = host.base.clone();
    let computer = host.computer.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let end = stop.clone();
    let evidence = Arc::new(Mutex::new(
        json!({"kind":"actual-isolated-host-encrypted-native-ui","agent":"deterministic ACP","peer":"generated protocol peer; not iPhone","realClerk":false,"realKeychain":false,"realModel":false,"calls":{},"uploads":0,"reads":0,"clientDownloadBytesMatch":false,"revocationClosedChannel":false,"reconnectAfterRevokeRejected":false}),
    ));
    let stats = evidence.clone();
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(210);
        let mut channel = Some(channel);
        let mut generation = 0;
        let mut revoked = false;
        let mut lose_upload_ack = false;
        let mut lose_reaction_ack = false;
        let mut unknown_upload = String::new();
        while !end.load(Ordering::Acquire) && Instant::now() < deadline {
            let (mut stream, _) = match listener.accept() {
                Ok(s) => s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                Err(_) => break,
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            while !end.load(Ordering::Acquire) && Instant::now() < deadline {
                let mut line = String::new();
                match reader.by_ref().take(2 * 1024 * 1024).read_line(&mut line) {
                    Ok(0) => {
                        stats.lock().unwrap()["bridgeEof"] = json!(true);
                        break;
                    }
                    Ok(_) => (),
                    Err(e)
                        if matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                    {
                        continue;
                    }
                    Err(e) => {
                        stats.lock().unwrap()["bridgeReadFailure"] =
                            json!(format!("{:?}", e.kind()));
                        break;
                    }
                }
                let request: Value = match serde_json::from_str(&line) {
                    Ok(r) => r,
                    Err(_) => {
                        stats.lock().unwrap()["bridgeMalformedJson"] = json!(line.len());
                        break;
                    }
                };
                if let Some(op) = request["op"].as_str() {
                    let mut s = stats.lock().unwrap();
                    let n = s["ops"][op].as_u64().unwrap_or(0);
                    s["ops"][op] = json!(n + 1);
                }
                let mut response = json!({"ok":true});
                match request["op"].as_str().unwrap_or_default() {
                    "connect" => {
                        drop(channel.take());
                        match Channel::direct(&base, &computer, &identity, false) {
                            Ok(mut c) => {
                                let hello = rpc(&mut c, "hello", json!({}));
                                stats.lock().unwrap()["connectHelloReturned"] = json!(true);
                                response["hello"] = hello;
                                channel = Some(c);
                                generation += 1;
                                response["notice"] = json!("隔离加密通道已连接；正在完整同步。");
                            }
                            Err(_) => {
                                channel = None;
                                response["ok"] = json!(false);
                                response["notice"] = json!("隔离 peer 重新连接被拒绝。");
                                if revoked {
                                    stats.lock().unwrap()["reconnectAfterRevokeRejected"] =
                                        json!(true);
                                }
                            }
                        }
                    }
                    "disconnect" => {
                        channel = None;
                        response["notice"] = json!("隔离加密通道已中断；不会重放操作。");
                    }
                    "revoke" => {
                        api.revoke_device(&identity.public_key_b64()).unwrap();
                        revoked = true;
                        let closed = channel.as_mut().is_some_and(|c| {
                            c.call("hello", json!({}), Duration::from_secs(3)).is_err()
                        });
                        stats.lock().unwrap()["revocationClosedChannel"] = json!(closed);
                        channel = None;
                        response["notice"] = json!("隔离 peer 已由真实 Host 撤销。");
                    }
                    "armReactionAckLoss" => {
                        lose_reaction_ack = true;
                        response["notice"] =
                            json!("隔离故障注入已准备：下一反应在 Host 写入后丢弃回执。");
                    }
                    "armUploadAckLoss" => {
                        lose_upload_ack = true;
                        response["notice"] =
                            json!("隔离故障注入已准备：下一上传在真实 Host 写入后丢弃回执。");
                    }
                    "subscribe" => match channel.as_mut().map(|c| c.subscribe_events(0)) {
                        Some(Ok(id)) => response["value"] = json!({"subscriptionId":id}),
                        _ => {
                            response["ok"] = json!(false);
                            channel = None;
                        }
                    },
                    "rpc" => {
                        let method = request["method"].as_str().unwrap_or_default();
                        if !matches!(
                            method,
                            "hello"
                                | "history"
                                | "send"
                                | "stop"
                                | "upload"
                                | "readUpload"
                                | "agentModels"
                                | "updateBot"
                                | "respondPermission"
                                | "react"
                                | "steer"
                                | "unqueue"
                                | "readFile"
                        ) {
                            response["ok"] = json!(false);
                        } else {
                            let result = channel.as_mut().map(|c| {
                                c.call(method, request["body"].clone(), Duration::from_secs(15))
                            });
                            match result {
                                Some(Ok(value)) => {
                                    let mut s = stats.lock().unwrap();
                                    let n = s["calls"][method].as_u64().unwrap_or(0);
                                    s["calls"][method] = json!(n + 1);
                                    if method == "send"
                                        && request["body"]["text"] == "NSH_REMOTE_REPLY_QUOTED"
                                    {
                                        s["canonicalReply"] = json!(
                                            value["entry"]["data"]["replyTo"]["id"]
                                                == request["body"]["replyTo"]
                                                && value["entry"]["data"]["replyTo"]["part"]
                                                    == true
                                                && value["entry"]["data"]["replyTo"]["text"]
                                                    == "feature snippet"
                                        );
                                    }
                                    if method == "react" {
                                        let on = value["entry"]["data"]["reactions"]
                                            .as_array()
                                            .is_some_and(|r| r.iter().any(|v| v == "👍"));
                                        if on {
                                            s["reactionToggleOn"] = json!(true);
                                        } else {
                                            s["reactionToggleOff"] = json!(true);
                                        }
                                    }
                                    if method == "readFile" {
                                        s["sharedReads"] =
                                            json!(s["sharedReads"].as_u64().unwrap_or(0) + 1);
                                    }
                                    if method == "upload" {
                                        s["uploads"] = json!(s["uploads"].as_u64().unwrap() + 1);
                                    }
                                    if method == "readUpload" {
                                        assert!(
                                            STANDARD
                                                .decode(value["data"].as_str().unwrap())
                                                .is_ok()
                                        );
                                        s["reads"] = json!(s["reads"].as_u64().unwrap() + 1);
                                    }
                                    if method == "upload"
                                        && request["body"]["uploadId"] == unknown_upload
                                    {
                                        let n = s["unknownUploadSuccessfulWrites"]
                                            .as_u64()
                                            .unwrap_or(0);
                                        s["unknownUploadSuccessfulWrites"] = json!(n + 1);
                                    }
                                    if method == "upload" && lose_upload_ack {
                                        lose_upload_ack = false;
                                        unknown_upload =
                                            request["body"]["uploadId"].as_str().unwrap().into();
                                        s["unknownUploadSuccessfulWrites"] = json!(1);
                                        s["lostUploadAckAfterHostWrite"] = json!(true);
                                        response["ok"] = json!(false);
                                        response["notice"] = json!(
                                            "隔离故障：Host 已写入，但上传回执丢失；未自动重放。"
                                        );
                                        channel = None;
                                    } else if method == "react" && lose_reaction_ack {
                                        lose_reaction_ack = false;
                                        s["reactionAckLostAfterWrite"] = json!(true);
                                        response["ok"] = json!(false);
                                        response["notice"] = json!(
                                            "隔离故障：Host 已写入反应，但回执丢失；禁止自动重试。"
                                        );
                                        channel = None;
                                    } else {
                                        response["value"] = value;
                                    }
                                }
                                _ => {
                                    response["ok"] = json!(false);
                                    channel = None;
                                }
                            }
                        }
                    }
                    "clientEvidence" => {
                        if let Some(v) = request.get("downloadBytesMatch") {
                            stats.lock().unwrap()["clientDownloadBytesMatch"] = v.clone();
                        }
                        if let Some(v) = request.get("sharedDownloadBytesMatch") {
                            stats.lock().unwrap()["clientSharedBytesMatch"] = v.clone();
                        }
                    }
                    "poll" => (),
                    _ => {
                        response["ok"] = json!(false);
                    }
                }
                let mut events = Vec::new();
                if let Some(c) = channel.as_mut() {
                    for _ in 0..12 {
                        match c.poll(Duration::from_millis(20)) {
                            Ok(Some(e)) => {
                                let row = &e["ev"]["entry"];
                                if row["data"]["text"] == "NSH_QUEUED_REMOTE_REMOVE"
                                    && row["data"]["removed"] == true
                                {
                                    let mut evidence = stats.lock().unwrap();
                                    evidence["queueRemovedByHostSse"] = json!(true);
                                    evidence["queueRemovedStatus"] = row["data"]["status"].clone();
                                }
                                events.push(e);
                            }
                            Ok(None) => break,
                            Err(_) => {
                                channel = None;
                                break;
                            }
                        }
                    }
                }
                response["events"] = json!(events);
                response["connected"] = json!(channel.is_some());
                response["generation"] = json!(generation);
                let mut data = serde_json::to_vec(&response).unwrap();
                data.push(b'\n');
                if let Err(e) = stream.write_all(&data) {
                    stats.lock().unwrap()["bridgeWriteFailure"] = json!(format!("{:?}", e.kind()));
                    break;
                }
                stats.lock().unwrap()["bridgeResponseSent"] = json!(true);
            }
        }
    });
    let log = std::fs::File::create(out.join("native.log")).unwrap();
    let mut native = Command::new("nsh")
        .args([
            "test",
            if conversation {
                "nsh-client/RemoteConversation.test.tsx"
            } else {
                "nsh-client/RemoteFeatures.test.tsx"
            },
            "--target",
            "macos",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR").to_owned() + "/..")
        .env("HOME", host._home.path())
        .env("CODYNC_HOME", host._home.path().join(".codync"))
        .env("NSH_QA_REMOTE_SOCKET", &socket)
        .env("NSH_QA_CONTROLLED", "1")
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .process_group(0)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(230);
    let status = loop {
        if let Some(s) = native.try_wait().unwrap() {
            break s;
        }
        if Instant::now() > deadline {
            let _ = Command::new("/usr/bin/pkill")
                .args(["-TERM", "-g", &native.id().to_string()])
                .status();
            let _ = native.kill();
            break native.wait().unwrap();
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    stop.store(true, Ordering::Release);
    server.join().unwrap();
    let mut report = evidence.lock().unwrap().clone();
    report["nativeTestExit"] = json!(status.code());
    let history = host.api.call("history", json!({"botId":bot_id})).unwrap();
    let entries = history["entries"].as_array().unwrap();
    report["unsentDraftNotReplayed"] = json!(
        !entries
            .iter()
            .any(|e| e["data"]["text"] == "MUST_NOT_REPLAY_AFTER_DISCONNECT")
    );
    report["allowResolved"] = json!(
        entries
            .iter()
            .any(|e| e["kind"] == "permission" && e["data"]["selected"] == "yes")
    );
    report["denyResolved"] = json!(
        entries
            .iter()
            .any(|e| e["kind"] == "permission" && e["data"]["selected"] == "no")
    );
    report["effectiveModelAndThinking"] = json!(
        entries
            .iter()
            .any(|e| e["data"]["text"] == "NSH_MODEL_OK model=qa-large thinking=high")
    );
    let legacy_success = status.success()
        && report["clientDownloadBytesMatch"] == true
        && report["revocationClosedChannel"] == true
        && report["reconnectAfterRevokeRejected"] == true
        && report["unsentDraftNotReplayed"] == true
        && report["effectiveModelAndThinking"] == true
        && report["allowResolved"] == true
        && report["denyResolved"] == true
        && report["lostUploadAckAfterHostWrite"] == true
        && report["unknownUploadSuccessfulWrites"] == 1;
    let wire = std::fs::read_to_string(out.join("acp-wire.jsonl")).unwrap_or_default();
    let records = wire
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect::<Vec<_>>();
    report["withdrawnQueueNeverPrompted"] = json!(
        !records
            .iter()
            .any(|r| r["event"] == "prompt" && r["marker"] == "NSH_QUEUED_REMOTE_REMOVE")
    );
    // history omits removed rows; use the canonical encrypted SSE tombstone.
    report["queueRemovedByHost"] = json!(
        (report["queueRemovedByHostSse"] == true && report["queueRemovedStatus"] == "cancelled")
            || entries
                .iter()
                .any(|e| e["data"]["text"] == "NSH_QUEUED_REMOTE_REMOVE"
                    && e["data"]["removed"] == true
                    && e["data"]["status"] == "cancelled")
    );
    report["queueNowAnswered"] = json!(
        entries
            .iter()
            .any(|e| e["kind"] == "agent" && e["data"]["text"] == "NSH_QUEUED_REMOTE_NOW_DONE")
    );
    report["agentReceivedQuoteNote"] = json!(
        records
            .iter()
            .any(|r| r["event"] == "reply-note" && r["verified"] == true)
    );
    report["success"] = json!(if conversation {
        status.success()
            && report["canonicalReply"] == true
            && report["agentReceivedQuoteNote"] == true
            && report["clientSharedBytesMatch"] == true
            && report["reactionToggleOn"] == true
            && report["reactionToggleOff"] == true
            && report["reactionAckLostAfterWrite"] == true
            && report["calls"]["react"] == 3
            && report["calls"]["steer"] == 1
            && report["calls"]["unqueue"] == 1
            && report["queueRemovedByHost"] == true
            && report["queueNowAnswered"] == true
            && report["withdrawnQueueNeverPrompted"] == true
            && report["unsentDraftNotReplayed"] == true
            && report["revocationClosedChannel"] == true
            && report["reconnectAfterRevokeRejected"] == true
    } else {
        legacy_success
    });
    host.api.call("deleteBot", json!({"botId":bot_id})).unwrap();
    report["ownBotDeleted"] = json!(true);
    std::fs::write(
        out.join("native-protocol-report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!("{report}");
    report["success"] == true
}
