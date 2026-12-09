use super::*;
use crate::{Command, HostProcess, RemoteRuntime, RuntimeCore, remote};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

pub(super) fn wait_for(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "bridge condition did not complete"
        );
        thread::park_timeout(Duration::from_millis(2));
    }
}

pub(super) fn attach(
    session: &Session,
    address: String,
) -> (
    tempfile::TempDir,
    mpsc::Receiver<Command>,
    Arc<Mutex<Snapshot>>,
) {
    assert!(
        std::env::var_os("CODYNC_TOKEN").is_none(),
        "run fixture with env -u CODYNC_TOKEN"
    );
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("token");
    std::fs::write(&token_path, "native-bridge-fixture").unwrap();
    let config = Config {
        base_url: address,
        port: 0,
        host_bin: "unused-native-bridge".into(),
        token_path,
    };
    let state = Arc::new(Mutex::new(Snapshot {
        online: true,
        selected_bot: Some("owner".into()),
        history_request_generation: 7,
        bots: vec![
            crate::bot_from_value(&json!({"id":"owner","name":"Fixture","backend":"fixture"}))
                .unwrap(),
        ],
        ..Snapshot::default()
    }));
    let (commands, receiver) = mpsc::channel();
    let (store, _, _) = send_receipts::Store::open(directory.path().join("receipts.json"));
    let runtime = Runtime(Arc::new(RuntimeCore {
        state: state.clone(),
        commands,
        shared_file_worker: crate::shared_files::Worker::new(config.clone(), state.clone()),
        next_send_id: AtomicU64::new(1),
        next_api_action_id: AtomicU64::new(1),
        remote: RemoteRuntime::new(
            remote::host::LocalHost::new(
                "http://127.0.0.1:1",
                remote::secrets::Secret::new("fixture"),
            )
            .unwrap(),
            Arc::new(remote::secrets::MemorySecrets::default()),
        ),
        host_process: Arc::new(HostProcess(Mutex::new(None))),
        shutdown: Arc::new(AtomicBool::new(false)),
        send_receipt_store: Arc::new(Mutex::new(store)),
        memory_read_permits: Arc::new(AtomicUsize::new(0)),
        routine_webhook_permits: Arc::new(AtomicUsize::new(0)),
    }));
    *session.0.shared.runtime.lock().unwrap() = Some((runtime, config));
    wait_for(|| session.poll()["connected"] == true);
    (directory, receiver, state)
}

type HttpFixture = (
    String,
    mpsc::Receiver<(String, Value)>,
    mpsc::SyncSender<Value>,
    thread::JoinHandle<()>,
);

pub(super) fn fixture() -> HttpFixture {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sent, seen) = mpsc::sync_channel(1);
    let (reply, response) = mpsc::sync_channel::<Value>(1);
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline);
                    thread::park_timeout(Duration::from_millis(2));
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let path = line.split_whitespace().nth(1).unwrap().to_owned();
        let mut size = 0;
        let mut auth = false;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                size = value.trim().parse::<usize>().unwrap();
            }
            auth |= line.eq_ignore_ascii_case("authorization: Bearer native-bridge-fixture\r\n");
        }
        assert!(auth && size < 4096);
        let mut bytes = vec![0; size];
        reader.read_exact(&mut bytes).unwrap();
        sent.send((path, serde_json::from_slice(&bytes).unwrap()))
            .unwrap();
        let value = response
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .to_string();
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{value}",value.len()).unwrap();
    });
    (address, seen, reply, server)
}

#[test]
fn idle_session_is_bounded_and_close_refuses_io_without_host_access() {
    let session = Session::new().unwrap();
    assert_eq!(session.poll()["connected"], false);
    assert_eq!(session.poll()["contract"], 1);
    assert_eq!(
        session.command("api_action".into(), json!({"method":"send"}))["ok"],
        false
    );
    for _ in 0..COMMAND_CAPACITY {
        assert_eq!(session.command("refresh".into(), json!({}))["ok"], true);
    }
    assert_eq!(session.command("refresh".into(), json!({}))["ok"], false);
    wait_for(|| {
        session.poll()["commands"]["1"]["pending"] != true
            && !session.poll()["commands"]["1"].is_null()
    });
    assert_eq!(
        session.command("ackCommand".into(), json!({"id":"1"}))["ok"],
        true
    );
    assert_eq!(session.command("refresh".into(), json!({}))["ok"], true);
    session.close();
    session.close();
    assert_eq!(session.poll()["closed"], true);
    assert_eq!(session.command("connect".into(), json!({}))["ok"], false);
    assert!(
        session
            .read("memory".into(), json!({"botId":"owner","generation":"0"}))
            .is_err()
    );
}

#[test]
fn allowlists_reject_mutations_paths_unexpected_fields_and_upload_confusion() {
    for method in ["send", "renameArtifact", "deleteBot", "../memory"] {
        assert!(reads::validate(method, &json!({"botId":"owner","generation":"0"})).is_err());
    }
    for file in ["../token", "/tmp/key", "..", "a\\b", "a:b"] {
        assert!(
            reads::validate(
                "memoryFile",
                &json!({"botId":"owner","generation":"0","shared":true,"file":file})
            )
            .is_err()
        );
    }
    assert!(
        reads::validate(
            "memory",
            &json!({"botId":"owner","generation":"0","url":"http://example.org"})
        )
        .is_err()
    );
    assert!(reads::validate("readFile",&json!({"botId":"owner","generation":"0","entryId":"entry","uploadId":"file","offset":0})).is_err());
    assert!(
        validate_command(
            "send",
            &json!({"botId":"owner","generation":"0","text":"hello","path":"/tmp/file"})
        )
        .is_err()
    );
    assert!(
        validate_command(
            "send",
            &json!({"botId":"owner","generation":0,"text":"hello"})
        )
        .is_err()
    );
}

#[test]
fn real_bridge_read_uses_exact_wire_and_does_not_hold_command_worker() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, commands, _state) = attach(&session, address);
    let pending = session
        .read(
            "memoryFile".into(),
            json!({"botId":"owner","generation":"0","shared":true,"file":"notes.md"}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/memoryFile".into(),
            json!({"botId":"owner","shared":true,"file":"notes.md"})
        )
    );
    assert_eq!(session.command("refresh".into(), json!({}))["ok"], true);
    assert!(matches!(
        commands.recv_timeout(Duration::from_secs(3)).unwrap(),
        Command::Refresh
    ));
    reply
        .send(json!({"file":"notes.md","shared":true,"content":"abc","hash":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","versions":[]}))
        .unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["botId"], "owner");
    assert_eq!(result["generation"], "0");
    assert_eq!(result["value"]["content"], "abc");
    server.join().unwrap();
    wait_for(|| session.0.shared.read_count.load(Ordering::Acquire) == 0);
    session.close();
    wait_for(|| session.0.shared.runtime.lock().unwrap().is_none());
}

#[test]
fn late_read_is_rejected_after_selection_aba_without_cache_fallback() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let pending = session
        .read("memory".into(), json!({"botId":"owner","generation":"0"}))
        .unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    session.0.shared.generation.store(2, Ordering::Release);
    reply.send(json!({"memoryRev":7})).unwrap();
    assert!(pending.wait().is_err());
    server.join().unwrap();
    session.close();
}

#[test]
fn poll_projection_exposes_current_session_computer_metadata() {
    let session = Session::new().unwrap();
    let snapshot = Snapshot {
        computer_id: Some("computer-fixture".into()),
        computer_name: Some("Fixture computer".into()),
        ..Snapshot::default()
    };
    let projected = projection::project(&session.0.shared, Some(&snapshot));
    assert_eq!(
        projected["snapshot"]["computer"],
        json!({"id":"computer-fixture","name":"Fixture computer"})
    );
    assert_eq!(projected["sessionId"], session.0.shared.id);
    session.close();
}

#[test]
fn projection_bounds_presentation_and_retains_unknown_and_canonical_reaction() {
    let session = Session::new().unwrap();
    let mut snapshot = Snapshot::default();
    snapshot.send_receipts.insert(
        1,
        crate::SendReceipt {
            id: 1,
            bot_id: "owner".into(),
            nonce: "nonce".into(),
            entry_id: None,
            outcome: crate::SendOutcome::Unknown,
        },
    );
    let target = reaction_actions::Target {
        bot_id: "owner".into(),
        entry_id: "entry".into(),
        seq: 1,
    };
    snapshot.reaction_actions.observations.insert(
        target.clone(),
        reaction_actions::Observation {
            target,
            revision: 9,
            reactions: vec!["👍".into()],
            source: reaction_actions::Source::CanonicalResponse,
        },
    );
    snapshot.messages = (0..220)
        .map(|seq| crate::Message {
            id: format!("entry-{seq}"),
            bot_id: "owner".into(),
            seq,
            rev: None,
            kind: "agent".into(),
            text: "x".repeat(20000),
            status: String::new(),
            data: json!({"files":[]}),
        })
        .collect();
    let value = projection::project(&session.0.shared, Some(&snapshot));
    assert_eq!(value["snapshot"]["messages"].as_array().unwrap().len(), 200);
    assert_eq!(value["snapshot"]["messages"][0]["truncated"], true);
    assert_eq!(value["snapshot"]["sendReceipts"][0]["outcome"], "Unknown");
    assert_eq!(
        value["snapshot"]["reactionObservations"][0]["source"],
        "CanonicalResponse"
    );
    assert_eq!(value["snapshot"]["reactionObservations"][0]["revision"], 9);
    assert!(serde_json::to_vec(&value).unwrap().len() <= POLL_LIMIT);
    assert!(value["snapshot"].get("remote").is_none());
    session.close();
}

#[test]
fn scoped_send_rejects_stale_generation_and_ack_does_not_erase_unknown() {
    let session = Session::new().unwrap();
    let (_directory, commands, state) = attach(&session, "http://127.0.0.1:1".into());
    state.lock().unwrap().send_receipts.insert(
        5,
        crate::SendReceipt {
            id: 5,
            bot_id: "owner".into(),
            nonce: "nonce".into(),
            entry_id: None,
            outcome: crate::SendOutcome::Unknown,
        },
    );
    let ack = session.command("ackSend".into(), json!({"id":"5"}));
    let id = ack["requestId"].as_str().unwrap();
    wait_for(|| session.poll()["commands"][id]["ok"] == false);
    assert!(commands.try_recv().is_err());
    assert!(state.lock().unwrap().send_receipts.contains_key(&5));
    let send = session.command(
        "send".into(),
        json!({"botId":"owner","generation":"9","text":"must-not-send"}),
    );
    assert_eq!(send["ok"], false);
    assert!(commands.try_recv().is_err());
    session.close();
}

#[test]
fn read_capacity_and_abandoned_consumers_are_bounded_per_session() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let active = session
        .read("memory".into(), json!({"botId":"owner","generation":"0"}))
        .unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    let queued: Vec<_> = (1..READ_CAPACITY)
        .map(|_| {
            session
                .read("memory".into(), json!({"botId":"owner","generation":"0"}))
                .unwrap()
        })
        .collect();
    assert!(
        session
            .read("memory".into(), json!({"botId":"owner","generation":"0"}))
            .is_err()
    );
    let independent = Session::new().unwrap();
    assert_eq!(independent.0.shared.read_count.load(Ordering::Acquire), 0);
    drop(queued);
    drop(active);
    reply.send(json!({"memoryRev":7})).unwrap();
    server.join().unwrap();
    wait_for(|| session.0.shared.read_count.load(Ordering::Acquire) == 0);
    session.close();
    independent.close();
}

#[test]
fn runtime_history_change_invalidates_a_read_without_new_bridge_select() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    let pending = session
        .read("memory".into(), json!({"botId":"owner","generation":"0"}))
        .unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    state.lock().unwrap().history_request_generation += 1;
    reply.send(json!({"memoryRev":7})).unwrap();
    assert!(pending.wait().is_err());
    server.join().unwrap();
    session.close();
}

#[test]
fn close_discards_late_read_and_keeps_last_unknown_receipt_projection() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    state.lock().unwrap().send_receipts.insert(
        4,
        crate::SendReceipt {
            id: 4,
            bot_id: "owner".into(),
            nonce: "kept".into(),
            entry_id: None,
            outcome: crate::SendOutcome::Unknown,
        },
    );
    let pending = session
        .read("memory".into(), json!({"botId":"owner","generation":"0"}))
        .unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    session.close();
    reply.send(json!({"memoryRev":7})).unwrap();
    assert!(pending.wait().is_err());
    server.join().unwrap();
    wait_for(|| session.poll()["snapshot"]["sendReceipts"][0]["outcome"] == "Unknown");
    wait_for(|| session.0.shared.runtime.lock().unwrap().is_none());
}

#[test]
fn cached_command_identity_cannot_retarget_to_a_new_runtime_thread() {
    let session = Session::new().unwrap();
    let (_directory, commands, state) = attach(&session, "http://127.0.0.1:1".into());
    let snapshot = state.lock().unwrap().clone();
    let job = Job {
        id: 1,
        name: "send".into(),
        payload: json!({"botId":"owner","generation":"0","text":"old-main"}),
        generation: 0,
        context: Some(runtime_context(&snapshot)),
        deadline: Instant::now() + Duration::from_secs(20),
        one_shot_reply: None,
    };
    state.lock().unwrap().selected_thread = Some(crate::ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    assert!(execute(&session.0.shared, &job, &mut None).is_err());
    assert!(commands.try_recv().is_err());
    session.close();
}

#[test]
fn completed_read_is_rechecked_against_runtime_identity_when_consumed() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    let pending = session
        .read("memory".into(), json!({"botId":"owner","generation":"0"}))
        .unwrap();
    seen.recv_timeout(Duration::from_secs(3)).unwrap();
    reply.send(json!({"memoryRev":7})).unwrap();
    server.join().unwrap();
    wait_for(|| Arc::strong_count(&pending._permit) == 1);
    state.lock().unwrap().history_request_generation += 1;
    assert!(pending.wait().is_err());
    session.close();
}

#[test]
fn shared_file_uses_entry_file_wire_and_exposes_exact_chunk_identity() {
    let (address, seen, reply, server) = fixture();
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    let file_id = "7f47d767-cf15-4153-8a4e-18cd51de354c";
    state.lock().unwrap().messages.push(crate::Message { id:"entry".into(), bot_id:"owner".into(), seq:1, rev:None,
        kind:"agent".into(), text:String::new(), status:String::new(), data:json!({"author":"owner","final":true,
        "files":[{"id":file_id,"name":"notes.txt","size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}) });
    let pending = session
        .read(
            "readFile".into(),
            json!({"botId":"owner","generation":"0","entryId":"entry","fileId":file_id,"offset":0}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/readFile".into(),
            json!({"entryId":"entry","fileId":file_id,"offset":0})
        )
    );
    reply.send(json!({"data":"YWJj","size":3})).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["value"]["target"]["fileId"], file_id);
    assert_eq!(result["value"]["target"]["entryId"], "entry");
    assert_eq!(
        result["value"]["integrity"],
        "chunk-only-verify-whole-file-sha256"
    );
    server.join().unwrap();
    session.close();
}

#[test]
fn library_only_shared_file_uses_exact_catalog_row_and_existing_read_file_wire() {
    let (address, seen, reply, server) = fixture_sequence(2);
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let file_id = "7f47d767-cf15-4153-8a4e-18cd51de354c";
    let pending = session
        .read(
            "readFile".into(),
            json!({"botId":"owner","generation":"0","entryId":"older-entry","fileId":file_id,"offset":0}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/library".into(), json!({"botId":"owner"}))
    );
    reply
        .send(
            json!({"items":[{"kind":"file","at":1,"entryId":"older-entry","file":{
            "id":file_id,"name":"older.txt","size":3,
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}}]}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/readFile".into(),
            json!({"entryId":"older-entry","fileId":file_id,"offset":0})
        )
    );
    reply.send(json!({"data":"YWJj","size":3})).unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(
        result["value"]["target"],
        json!({
            "entryId":"older-entry","fileId":file_id,"name":"older.txt","size":3,
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","offset":0
        })
    );
    assert_eq!(
        result["value"]["integrity"],
        "chunk-only-verify-whole-file-sha256"
    );
    server.join().unwrap();
    session.close();
}

#[test]
fn library_only_shared_file_reuses_bounded_authorization_for_following_chunks() {
    use base64::Engine as _;

    let (address, seen, reply, server) = fixture_sequence(3);
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let file_id = "7f47d767-cf15-4153-8a4e-18cd51de354c";
    let size = crate::shared_files::CHUNK + 1;
    let digest = "0".repeat(64);
    let body = |offset| json!({"botId":"owner","generation":"0","entryId":"older-entry","fileId":file_id,"offset":offset});
    let first = session.read("readFile".into(), body(0)).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/library".into(), json!({"botId":"owner"}))
    );
    reply
        .send(
            json!({"items":[{"kind":"file","at":1,"entryId":"older-entry","file":{
            "id":file_id,"name":"older.bin","size":size,"sha256":digest}}]}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/readFile".into(),
            json!({"entryId":"older-entry","fileId":file_id,"offset":0})
        )
    );
    reply
        .send(json!({
            "data":base64::engine::general_purpose::STANDARD
                .encode(vec![0; crate::shared_files::CHUNK]),
            "size":size
        }))
        .unwrap();
    assert_eq!(first.wait().unwrap()["ok"], true);

    let second = session
        .read("readFile".into(), body(crate::shared_files::CHUNK as u64))
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (
            "/api/readFile".into(),
            json!({"entryId":"older-entry","fileId":file_id,"offset":crate::shared_files::CHUNK})
        )
    );
    reply.send(json!({"data":"AA==","size":size})).unwrap();
    assert_eq!(second.wait().unwrap()["ok"], true);
    server.join().unwrap();
    session.close();
}

#[test]
fn library_only_shared_file_rejects_non_file_rows_before_host_file_read() {
    let (address, seen, reply, server) = fixture_sequence(1);
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let file_id = "7f47d767-cf15-4153-8a4e-18cd51de354c";
    let pending = session
        .read(
            "readFile".into(),
            json!({"botId":"owner","generation":"0","entryId":"older-entry","fileId":file_id,"offset":0}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/library".into(), json!({"botId":"owner"}))
    );
    reply
        .send(
            json!({"items":[{"kind":"attachment","entryId":"older-entry","file":{
            "id":file_id,"name":"older.txt","size":3}}]}),
        )
        .unwrap();
    let result = pending.wait().unwrap();
    assert_eq!(result["ok"], false);
    assert_eq!(result["error"]["code"], "read");
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Library file target")
    );
    server.join().unwrap();
    session.close();
}

#[test]
fn library_only_shared_file_does_not_dispatch_after_selection_changes_during_catalog_read() {
    let (address, seen, reply, server) = fixture_sequence(1);
    let session = Session::new().unwrap();
    let (_directory, _commands, state) = attach(&session, address);
    let file_id = "7f47d767-cf15-4153-8a4e-18cd51de354c";
    let pending = session
        .read(
            "readFile".into(),
            json!({"botId":"owner","generation":"0","entryId":"older-entry","fileId":file_id,"offset":0}),
        )
        .unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/library".into(), json!({"botId":"owner"}))
    );
    state.lock().unwrap().history_request_generation += 1;
    reply
        .send(
            json!({"items":[{"kind":"file","at":1,"entryId":"older-entry","file":{
            "id":file_id,"name":"older.txt","size":3,
            "sha256":"ba7816bf8f01cfea414de5dae2223b00361a396177a9cb410ff61f20015ad"}}]}),
        )
        .unwrap();
    assert!(pending.wait().is_err());
    server.join().unwrap();
    session.close();
}

fn library_read_fixture(method: &str, body: Value, content: Value, final_catalog: Value) -> Value {
    let (address, seen, reply, first) = fixture_sequence(3);
    let session = Session::new().unwrap();
    let (_directory, _commands, _state) = attach(&session, address);
    let pending = session.read(method.into(), body.clone()).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/library".into(), json!({"botId":"owner"}))
    );
    let catalog = if method == "readArtifact" {
        json!({"items":[{"kind":"artifact","artifact":body["artifact"]}]})
    } else {
        json!({"items":[{"kind":"attachment","entryId":body["entryId"],"file":{"id":body["uploadId"],"name":body["name"],"size":body["size"]}}]})
    };
    reply.send(catalog.clone()).unwrap();
    let wire = if method == "readArtifact" {
        json!({"botId":"owner","artifactId":body["artifact"]["id"],"offset":0})
    } else {
        json!({"botId":"owner","uploadId":body["uploadId"],"offset":0})
    };
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        (format!("/api/{method}"), wire)
    );
    reply.send(content).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(3)).unwrap(),
        ("/api/library".into(), json!({"botId":"owner"}))
    );
    reply
        .send(if final_catalog.is_null() {
            catalog
        } else {
            final_catalog
        })
        .unwrap();
    let result = pending.wait().unwrap();
    first.join().unwrap();
    session.close();
    result
}

pub(super) fn fixture_sequence(count: usize) -> HttpFixture {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sent, seen) = mpsc::sync_channel(1);
    let (reply, response) = mpsc::sync_channel::<Value>(1);
    let server = thread::spawn(move || {
        for _ in 0..count {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline);
                        thread::park_timeout(Duration::from_millis(2));
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap().to_owned();
            let mut size = 0;
            let mut auth = false;
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    size = value.trim().parse::<usize>().unwrap();
                }
                auth |=
                    line.eq_ignore_ascii_case("authorization: Bearer native-bridge-fixture\r\n");
            }
            assert!(auth && size < 4096);
            let mut bytes = vec![0; size];
            reader.read_exact(&mut bytes).unwrap();
            sent.send((path, serde_json::from_slice(&bytes).unwrap()))
                .unwrap();
            let value = response
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .to_string();
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{value}",value.len()).unwrap();
        }
    });
    (address, seen, reply, server)
}

#[test]
fn artifact_read_uses_canonical_library_version_and_checks_whole_hash() {
    let artifact = json!({"id":"6c90b8b1-9587-4cc5-8a08-aad502e03568","botId":"owner","entryId":"entry","title":"Report","size":3,
        "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","createdAt":1,"updatedAt":2,"rev":3});
    let body = json!({"botId":"owner","generation":"0","artifact":artifact});
    let result = library_read_fixture(
        "readArtifact",
        body.clone(),
        json!({"data":"YWJj","size":3,"artifact":body["artifact"]}),
        Value::Null,
    );
    assert_eq!(result["ok"], true);
    assert_eq!(result["value"]["integrity"], "sha256");
    let bad = library_read_fixture(
        "readArtifact",
        body.clone(),
        json!({"data":"eHl6","size":3,"artifact":body["artifact"]}),
        Value::Null,
    );
    assert_eq!(bad["ok"], false);
    assert!(bad.get("value").is_none());
}

#[test]
fn upload_read_uses_upload_id_and_rejects_changed_catalog_without_hash_claim() {
    let body = json!({"botId":"owner","generation":"0","entryId":"entry","uploadId":"f80551bc-7e73-4fae-99ac-09e51b775843","name":"image.png","size":3});
    let result = library_read_fixture(
        "readUpload",
        body.clone(),
        json!({"data":"YWJj","size":3}),
        Value::Null,
    );
    assert_eq!(result["ok"], true);
    assert_eq!(
        result["value"]["integrity"],
        "size-and-chunks-no-server-hash"
    );
    let changed = library_read_fixture(
        "readUpload",
        body,
        json!({"data":"YWJj","size":3}),
        json!({"items":[]}),
    );
    assert_eq!(changed["ok"], false);
    assert!(changed.get("value").is_none());
}

#[test]
fn public_send_dispatch_pins_owner_and_does_not_report_host_success() {
    let session = Session::new().unwrap();
    let (_directory, commands, _state) = attach(&session, "http://127.0.0.1:1".into());
    let admitted = session.command(
        "send".into(),
        json!({"botId":"owner","generation":"0","text":"fixture-only"}),
    );
    let request = admitted["requestId"].as_str().unwrap();
    assert_eq!(admitted["ok"], true);
    match commands.recv_timeout(Duration::from_secs(3)).unwrap() {
        Command::SendPrepared {
            id,
            text,
            thread,
            options,
        } => {
            assert_eq!(id, 1);
            assert_eq!(text, "fixture-only");
            assert!(thread.is_none());
            assert_eq!(options["stagedUploads"], json!([]));
            assert_eq!(options["botId"], "owner");
        }
        _ => panic!("wrong Runtime command"),
    }
    wait_for(|| session.poll()["commands"][request]["runtimeId"] == "1");
    assert!(
        session.poll()["snapshot"]["sendReceipts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    session.close();
}

#[test]
fn unknown_api_and_reaction_results_cannot_be_acknowledged_away() {
    let session = Session::new().unwrap();
    let (_directory, commands, state) = attach(&session, "http://127.0.0.1:1".into());
    {
        let mut snapshot = state.lock().unwrap();
        snapshot.api_action_receipts.insert(
            7,
            crate::ApiActionReceipt {
                id: 7,
                label: "stop".into(),
                target_bot_id: Some("owner".into()),
                outcome: crate::ApiActionOutcome::Unknown,
                message: "unknown".into(),
            },
        );
        snapshot.reaction_actions.results.insert(
            8,
            reaction_actions::Slot {
                request: reaction_actions::Request {
                    id: 8,
                    generation: 0,
                    target: reaction_actions::Target {
                        bot_id: "owner".into(),
                        entry_id: "entry".into(),
                        seq: 1,
                    },
                    operation: reaction_actions::Operation::Toggle("👍".into()),
                },
                completion: Some(reaction_actions::Completion {
                    outcome: crate::ApiActionOutcome::Unknown,
                    observation: None,
                    detail: "unknown".into(),
                }),
            },
        );
    }
    for (name, id) in [("ackApi", "7"), ("ackReaction", "8")] {
        let admitted = session.command(name.into(), json!({"id":id}));
        let request = admitted["requestId"].as_str().unwrap();
        wait_for(|| session.poll()["commands"][request]["ok"] == false);
    }
    assert!(commands.try_recv().is_err());
    let snapshot = state.lock().unwrap();
    assert!(snapshot.api_action_receipts.contains_key(&7));
    assert!(snapshot.reaction_actions.results.contains_key(&8));
    drop(snapshot);
    session.close();
}

#[test]
fn dropping_last_session_releases_both_workers_without_host_access() {
    let session = Session::new().unwrap();
    let shared = Arc::downgrade(&session.0.shared);
    drop(session);
    wait_for(|| shared.upgrade().is_none());
}

#[test]
fn selection_admission_advances_epoch_and_blocks_scoped_work_until_observed_ready() {
    let session = Session::new().unwrap();
    let (_directory, commands, state) = attach(&session, "http://127.0.0.1:1".into());
    assert_eq!(
        session.command("select".into(), json!({"botId":"owner"}))["ok"],
        true
    );
    assert_eq!(session.poll()["generation"], "1");
    assert_eq!(session.poll()["selecting"], true);
    assert!(
        session
            .read("memory".into(), json!({"botId":"owner","generation":"1"}))
            .is_err()
    );
    assert_eq!(
        session.command(
            "startThread".into(),
            json!({"botId":"owner","generation":"1","text":"blocked"})
        )["ok"],
        false
    );
    assert!(
        matches!(commands.recv_timeout(Duration::from_secs(3)).unwrap(),Command::Select(bot) if bot=="owner")
    );
    {
        let mut snapshot = state.lock().unwrap();
        snapshot.history_request_generation += 1;
        snapshot.main_history.initial_loading = false;
    }
    wait_for(|| session.poll()["selecting"] == false);
    assert_eq!(
        session.command(
            "send".into(),
            json!({"botId":"owner","generation":"0","text":"stale"})
        )["ok"],
        false
    );
    assert!(commands.try_recv().is_err());
    session.close();
}

#[test]
fn request_budgets_and_expired_reads_fail_before_network_or_credential_access() {
    assert!(
        validate_command(
            "send",
            &json!({"botId":"owner","generation":"0","text":"x".repeat(INPUT_LIMIT+1)})
        )
        .is_err()
    );
    let mut upload = json!({"botId":"owner","generation":"0","entryId":"entry","uploadId":"f80551bc-7e73-4fae-99ac-09e51b775843","name":"file.txt","size":20*1024*1024});
    assert!(reads::validate("readUpload", &upload).is_ok());
    upload["size"] = (20 * 1024 * 1024 + 1).into();
    assert!(reads::validate("readUpload", &upload).is_err());
    let config = Config {
        base_url: "http://127.0.0.1:1".into(),
        port: 0,
        host_bin: "unused".into(),
        token_path: "/no-such-native-session-token".into(),
    };
    assert!(
        reads::bounded_call(
            &config,
            "memory",
            json!({"botId":"owner"}),
            Instant::now() - Duration::from_secs(1)
        )
        .unwrap_err()
        .contains("expired")
    );
}

#[test]
fn runtime_shutdown_skips_queued_mutations_records_not_sent_and_preserves_unknown() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let config = Config {
        base_url: format!("http://{}", listener.local_addr().unwrap()),
        port: 0,
        host_bin: "unused".into(),
        token_path: directory.path().join("token"),
    };
    std::fs::write(&config.token_path, "native-bridge-fixture").unwrap();
    let (store, _, _) = send_receipts::Store::open(directory.path().join("receipts.json"));
    let store = Arc::new(Mutex::new(store));
    let state = Arc::new(Mutex::new(Snapshot::default()));
    let reaction = reaction_actions::Request {
        id: 9,
        generation: 0,
        target: reaction_actions::Target {
            bot_id: "owner".into(),
            entry_id: "entry".into(),
            seq: 1,
        },
        operation: reaction_actions::Operation::Toggle("👍".into()),
    };
    {
        let mut snapshot = state.lock().unwrap();
        snapshot.send_receipts.insert(
            5,
            crate::SendReceipt {
                id: 5,
                bot_id: "owner".into(),
                nonce: "old-nonce".into(),
                entry_id: None,
                outcome: crate::SendOutcome::Unknown,
            },
        );
        snapshot.api_action_reservations.insert(8);
        snapshot.reaction_actions.results.insert(
            9,
            reaction_actions::Slot {
                request: reaction.clone(),
                completion: None,
            },
        );
    }
    let (commands, receiver) = mpsc::channel();
    commands
        .send(Command::Send {
            id: 7,
            text: "never-on-wire".into(),
            files: Vec::new(),
            options: json!({"botId":"owner"}),
        })
        .unwrap();
    commands
        .send(Command::TrackedApi {
            id: 8,
            method: "stop".into(),
            body: json!({"botId":"owner"}),
            label: "stop".into(),
        })
        .unwrap();
    commands.send(Command::Reaction(reaction)).unwrap();
    commands.send(Command::AcknowledgeSend(5)).unwrap();
    drop(commands);
    crate::command_loop_guarded(
        config,
        state.clone(),
        Arc::new(HostProcess(Mutex::new(None))),
        receiver,
        store.clone(),
        Some(Arc::new(AtomicBool::new(true))),
    );
    assert!(matches!(listener.accept(),Err(error) if error.kind()==std::io::ErrorKind::WouldBlock));
    let snapshot = state.lock().unwrap();
    assert_eq!(
        snapshot.send_receipts[&5].outcome,
        crate::SendOutcome::Unknown
    );
    assert_eq!(
        snapshot.send_receipts[&7].outcome,
        crate::SendOutcome::NotSent
    );
    assert_eq!(
        snapshot.api_action_receipts[&8].outcome,
        crate::ApiActionOutcome::NotSent
    );
    assert!(snapshot.api_action_reservations.is_empty());
    assert_eq!(
        snapshot.reaction_actions.results[&9]
            .completion
            .as_ref()
            .unwrap()
            .outcome,
        crate::ApiActionOutcome::NotSent
    );
    drop(snapshot);
    drop(store);
    let (_, persisted, error) = send_receipts::Store::open(directory.path().join("receipts.json"));
    assert!(error.is_none());
    assert_eq!(persisted[&5].outcome, crate::SendOutcome::Unknown);
    assert_eq!(persisted[&7].outcome, crate::SendOutcome::NotSent);
}
