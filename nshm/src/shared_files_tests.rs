use super::*;

fn file_entry(text: &str) -> Value {
    json!({"id":"entry-shared","botId":"owner","kind":"agent","seq":7,
        "data":{"author":"owner","final":true,"text":text,"files":[{
            "id":"f80551bc-7e73-4fae-99ac-09e51b775843","name":"result.txt","size":3,
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}})
}

#[test]
fn shared_files_projection_preserves_file_only_and_text_with_files() {
    for body in ["", "Agent result"] {
        let entry = file_entry(body);
        let message = message_from_entry(&entry).expect("published files must remain visible");
        assert_eq!(message.text, body);
        assert_eq!(message.data["files"], entry["data"]["files"]);
        assert_eq!(trace_message_from_entry(&entry), Some(message));
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        online: true,
        selected_bot: Some("owner".into()),
        history_request_generation: 4,
        bots: vec![
            bot_from_value(&json!({"id":"owner","name":"Fixture","backend":"fixture"})).unwrap(),
        ],
        messages: vec![message_from_entry(&file_entry("body")).unwrap()],
        ..Snapshot::default()
    }
}

fn target(snapshot: &Snapshot) -> shared_files::Target {
    shared_files::Target::resolve(
        snapshot,
        "entry-shared",
        "f80551bc-7e73-4fae-99ac-09e51b775843",
    )
    .unwrap()
}

fn thread_snapshot() -> Snapshot {
    let mut current = snapshot();
    current.selected_thread = Some(ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    let mut thread_entry = file_entry("thread body");
    thread_entry["botId"] = json!("thread");
    thread_entry["data"]["author"] = json!("thread");
    current.thread_messages = vec![message_from_entry(&thread_entry).unwrap()];
    current
}

#[test]
fn shared_files_projection_keeps_uploads_and_rejects_nonfinal_or_removed() {
    let upload = json!({"id":"upload-entry","botId":"owner","kind":"user",
        "data":{"attachments":[{"id":"upload-only","name":"upload.txt","size":3}]}});
    let message = message_from_entry(&upload).unwrap();
    assert_eq!(message.data["attachments"][0]["id"], "upload-only");
    assert!(shared_files::files(&message).is_empty());
    for patch in [json!({"final":false}), json!({"removed":true})] {
        let mut entry = file_entry("");
        entry["data"]
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert!(message_from_entry(&entry).is_none());
    }
    let mut invalid = file_entry("");
    invalid["data"]["files"][0]["name"] = json!("../../secret");
    let message = message_from_entry(&invalid).unwrap();
    assert!(shared_files::files(&message).is_empty());
}

#[test]
fn shared_files_metadata_and_scope_reject_paths_oversize_and_duplicate_ids() {
    let original = file_entry("")["data"]["files"][0].clone();
    for (key, value) in [
        ("id", json!("../../file")),
        ("name", json!("../file")),
        ("name", json!(".")),
        ("name", json!("x\u{0000}y")),
        ("name", json!("a".repeat(201))),
        ("size", json!(-1)),
        ("size", json!(shared_files::MAX_FILE + 1)),
        ("sha256", json!("invalid")),
    ] {
        let mut metadata = original.clone();
        metadata[key] = value;
        assert!(
            shared_files::SharedFile::parse(&metadata).is_none(),
            "{key}"
        );
    }
    let mut current = snapshot();
    let initial = target(&current);
    assert!(initial.current(&current));
    for change in 0..8 {
        let mut changed = current.clone();
        match change {
            0 => changed.selected_bot = Some("other".into()),
            1 => changed.history_request_generation += 1,
            2 => changed.online = false,
            3 => changed.messages[0].data["author"] = json!("other"),
            4 => changed.messages[0].data["files"][0]["sha256"] = json!("0".repeat(64)),
            5 => changed.bots.clear(),
            6 => changed.messages[0].data["removed"] = json!(true),
            _ => {
                changed.selected_thread = Some(ThreadSelection {
                    bot_id: "owner".into(),
                    task_id: "task".into(),
                    thread_id: "thread".into(),
                })
            }
        }
        assert!(!initial.current(&changed), "scope change {change}");
    }
    current.messages[0].data["files"] = json!([original.clone(), original]);
    assert!(shared_files::files(&current.messages[0]).is_empty());
}

#[test]
fn shared_files_thread_targets_keep_parent_and_thread_scope_separate() {
    let mut parent = snapshot();
    parent.history_request_generation = 0;
    let parent_target = target(&parent);
    let current = thread_snapshot();
    let thread_target = shared_files::Target::resolve_thread(
        &current,
        "entry-shared",
        "f80551bc-7e73-4fae-99ac-09e51b775843",
    )
    .unwrap();

    assert!(thread_target.current(&current));
    assert!(!parent_target.current(&current));
    assert!(
        !shared_files::Target::resolve(&current, "entry-shared", &thread_target.file().id)
            .is_some()
    );
    assert_ne!(parent_target, thread_target);

    for change in 0..6 {
        let mut changed = current.clone();
        match change {
            0 => changed.selected_thread.as_mut().unwrap().task_id = "other-task".into(),
            1 => changed.selected_thread.as_mut().unwrap().thread_id = "other-thread".into(),
            2 => changed.selected_thread.as_mut().unwrap().bot_id = "other-bot".into(),
            3 => changed.thread_messages.clear(),
            4 => changed.thread_messages[0].bot_id = "other-bot".into(),
            _ => changed.online = false,
        }
        assert!(!thread_target.current(&changed), "thread change {change}");
    }

    let mut main_only = current;
    main_only.selected_thread = None;
    assert!(!thread_target.current(&main_only));
}

#[test]
fn library_only_targets_are_bound_to_main_bot_generation_and_online_state() {
    let current = snapshot();
    let file = shared_files::SharedFile::parse(&file_entry("")["data"]["files"][0]).unwrap();
    let target = shared_files::Target::resolve_library(&current, "older-entry", file).unwrap();
    assert!(target.current(&current));

    let mut changed = current.clone();
    changed.selected_bot = Some("other".into());
    assert!(!target.current(&changed));

    let mut changed = current.clone();
    changed.history_request_generation += 1;
    assert!(!target.current(&changed));

    let mut changed = current.clone();
    changed.selected_thread = Some(ThreadSelection {
        bot_id: "owner".into(),
        task_id: "task".into(),
        thread_id: "thread".into(),
    });
    assert!(!target.current(&changed));

    let mut changed = current.clone();
    changed.online = false;
    assert!(!target.current(&changed));

    let mut changed = current.clone();
    changed.bots.clear();
    assert!(!target.current(&changed));

    let mut changed = current.clone();
    changed.library_updates["through"] = 1.into();
    assert!(!target.current(&changed));

    let mut changed = current;
    changed.library_updates["session"] = "new-session".into();
    assert!(!target.current(&changed));
}

struct Observed {
    path: String,
    body: Value,
    authenticated: bool,
    respond: mpsc::SyncSender<(u16, String)>,
}

fn loopback() -> (String, mpsc::Receiver<Observed>, thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sent, received) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "no controlled readFile request"
                    );
                    thread::park_timeout(Duration::from_millis(2));
                }
                Err(error) => panic!("{error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let path = line.split_whitespace().nth(1).unwrap().to_owned();
        let mut length = 0;
        let mut authenticated = false;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse::<usize>().unwrap();
            }
            authenticated |=
                line.eq_ignore_ascii_case("authorization: Bearer shared-file-fixture-token\r\n");
        }
        assert!(length < 2048);
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let (respond, response) = mpsc::sync_channel(1);
        sent.send(Observed {
            path,
            body: serde_json::from_slice(&body).unwrap(),
            authenticated,
            respond,
        })
        .unwrap();
        let (status, body) = response.recv_timeout(Duration::from_secs(5)).unwrap();
        if let Err(error) = write!(
            stream,
            "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ) {
            assert!(matches!(
                error.kind(),
                std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
            ));
        }
    });
    (address, received, worker)
}

fn public_runtime(
    state: Arc<Mutex<Snapshot>>,
    shared_file_worker: shared_files::Worker,
) -> (Runtime, mpsc::Receiver<Command>) {
    let (commands, receiver) = mpsc::channel();
    let runtime = Runtime(Arc::new(RuntimeCore {
        shared_file_worker,
        state,
        commands,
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
        shutdown: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        send_receipt_store: test_send_receipt_store(),
        memory_read_permits: Arc::new(AtomicUsize::new(0)),
        routine_webhook_permits: Arc::new(AtomicUsize::new(0)),
    }));
    (runtime, receiver)
}

fn public_read(
    status: u16,
    body: String,
    mutate: impl FnOnce(&mut Snapshot),
) -> Result<shared_files::Chunk, String> {
    let current = snapshot();
    let selected = target(&current);
    public_read_target(status, body, current, selected, mutate)
}

fn public_thread_read(
    status: u16,
    body: String,
    mutate: impl FnOnce(&mut Snapshot),
) -> Result<shared_files::Chunk, String> {
    let current = thread_snapshot();
    let selected = shared_files::Target::resolve_thread(
        &current,
        "entry-shared",
        "f80551bc-7e73-4fae-99ac-09e51b775843",
    )
    .unwrap();
    public_read_target(status, body, current, selected, mutate)
}

fn public_read_target(
    status: u16,
    body: String,
    current: Snapshot,
    selected: shared_files::Target,
    mutate: impl FnOnce(&mut Snapshot),
) -> Result<shared_files::Chunk, String> {
    let (address, seen, server) = loopback();
    let state = Arc::new(Mutex::new(current));
    assert!(env::var_os("CODYNC_TOKEN").is_none());
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("token");
    std::fs::write(&token_path, "shared-file-fixture-token").unwrap();
    let config = Config {
        base_url: address,
        port: 0,
        host_bin: "unused-fixture".into(),
        token_path,
    };
    let (runtime, _commands) = public_runtime(
        state.clone(),
        shared_files::Worker::new(config, state.clone()),
    );
    let pending = runtime.read_shared_file(selected, 0).unwrap();
    let request = seen.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(request.path, "/api/readFile");
    assert!(request.authenticated);
    assert_eq!(
        request.body,
        json!({"entryId":"entry-shared","fileId":"f80551bc-7e73-4fae-99ac-09e51b775843","offset":0})
    );
    assert!(request.body.get("uploadId").is_none());
    mutate(&mut state.lock().unwrap());
    request.respond.send((status, body)).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let result = loop {
        if let Some(result) = pending.poll() {
            break result;
        }
        assert!(std::time::Instant::now() < deadline);
        thread::park_timeout(Duration::from_millis(1));
    };
    runtime.0.shared_file_worker.close();
    server.join().unwrap();
    result
}

#[test]
fn shared_files_public_read_uses_entry_and_file_id_not_upload_id() {
    let chunk = public_read(200, json!({"size":3,"data":"YWJj"}).to_string(), |_| {}).unwrap();
    assert_eq!(chunk.offset, 0);
    assert_eq!(chunk.target.owner_bot(), "owner");
    assert_eq!(chunk.value["data"], "YWJj");
}

#[test]
fn shared_files_public_read_discards_late_bot_version_and_generation_results() {
    for change in 0..3 {
        let result = public_read(
            200,
            json!({"size":3,"data":"YWJj"}).to_string(),
            |current| match change {
                0 => current.selected_bot = Some("other".into()),
                1 => current.messages[0].data["files"][0]["name"] = json!("changed.txt"),
                _ => current.history_request_generation += 1,
            },
        );
        assert!(result.is_err());
    }
}

#[test]
fn shared_files_public_thread_read_uses_and_revalidates_thread_scope() {
    let chunk =
        public_thread_read(200, json!({"size":3,"data":"YWJj"}).to_string(), |_| {}).unwrap();
    assert_eq!(chunk.target.entry_id(), "entry-shared");
    assert_eq!(chunk.target.owner_bot(), "thread");
    assert_eq!(chunk.value["data"], "YWJj");

    for change in 0..3 {
        let result = public_thread_read(
            200,
            json!({"size":3,"data":"YWJj"}).to_string(),
            |current| match change {
                0 => current.selected_thread.as_mut().unwrap().task_id = "other-task".into(),
                1 => current.selected_thread.as_mut().unwrap().thread_id = "other-thread".into(),
                _ => current.thread_messages[0].data["files"][0]["sha256"] = json!("0".repeat(64)),
            },
        );
        assert!(result.is_err(), "thread change {change}");
    }
}

#[test]
fn shared_files_public_read_rejects_bad_responses_and_budgets() {
    for (status, body) in [
        (403, "{}".into()),
        (200, "not-json".into()),
        (200, json!({"size":4,"data":"YWJj"}).to_string()),
        (
            200,
            json!({"size":3,"data":"a".repeat(4 * shared_files::CHUNK / 3 + 1)}).to_string(),
        ),
        (200, "a".repeat(4 * shared_files::CHUNK / 3 + 4097)),
    ] {
        assert!(public_read(status, body, |_| {}).is_err());
    }
}

#[test]
fn shared_files_public_read_rejects_offline_wrong_scope_and_offsets_before_enqueue() {
    let state = Arc::new(Mutex::new(snapshot()));
    let selected = target(&state.lock().unwrap());
    let (runtime, commands) = public_runtime(state.clone(), shared_files::Worker::disabled());
    assert!(runtime.read_shared_file(selected.clone(), 1).is_err());
    assert!(runtime.read_shared_file(selected.clone(), 4).is_err());
    state.lock().unwrap().online = false;
    assert!(runtime.read_shared_file(selected, 0).is_err());
    assert!(commands.try_recv().is_err());
}
