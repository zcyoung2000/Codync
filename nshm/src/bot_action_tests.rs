use super::*;

struct Request {
    path: String,
    body: Value,
    reply: mpsc::Sender<Value>,
}

fn fixture(
    count: usize,
) -> (
    tempfile::TempDir,
    Config,
    mpsc::Receiver<Request>,
    thread::JoinHandle<()>,
) {
    let directory = tempfile::tempdir().unwrap();
    let token_path = directory.path().join("token");
    std::fs::write(&token_path, "isolated-row-fixture").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || {
        for _request in 0..count {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut stream = loop {
                if let Ok((stream, _)) = listener.accept() {
                    break stream;
                }
                assert!(std::time::Instant::now() < deadline, "API request missing");
                thread::sleep(Duration::from_millis(2));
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
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            let (reply, response) = mpsc::channel();
            sender
                .send(Request {
                    path,
                    body: serde_json::from_slice(&bytes).unwrap(),
                    reply,
                })
                .unwrap();
            let answer = response
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
        }
    });
    (
        directory,
        Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "unused-fixture-host".into(),
            token_path,
        },
        receiver,
        worker,
    )
}

fn updated_bot() -> Value {
    json!({"id":"row","name":"Row","pinned":true,"future":{"option":42}})
}

fn update_projection(selected: Option<&str>, remove_while_waiting: bool) -> Snapshot {
    let (_directory, config, requests, server) = fixture(1);
    let state = Arc::new(Mutex::new(Snapshot {
        online: true,
        selected_bot: selected.map(str::to_owned),
        bots: [
            json!({"id":"selected","name":"Selected"}),
            json!({"id":"row","name":"Row","pinned":false}),
        ]
        .iter()
        .filter_map(bot_from_value)
        .collect(),
        ..Snapshot::default()
    }));
    let pending = state.clone();
    let worker = thread::spawn(move || {
        api_action(
            &config,
            &pending,
            "updateBot".into(),
            json!({"id":"row","pinned":true}),
            "固定 Bot".into(),
            Some(71),
        )
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(request.path, "/api/updateBot");
    assert_eq!(request.body, json!({"id":"row","pinned":true}));
    if remove_while_waiting {
        apply_event(&state, &json!({"type":"botDeleted","id":"selected"}));
    }
    request.reply.send(json!({"bot":updated_bot()})).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap().clone();
    assert_eq!(
        current.api_action_receipts[&71].outcome,
        ApiActionOutcome::Succeeded
    );
    assert_eq!(
        current.api_action_receipts[&71].target_bot_id.as_deref(),
        Some("row")
    );
    assert_eq!(
        current
            .bots
            .iter()
            .find(|bot| bot.id == "row")
            .unwrap()
            .config,
        updated_bot()
    );
    current
}

#[test]
fn update_bot_success_with_no_selection_does_not_choose_any_chat() {
    assert!(update_projection(None, false).selected_bot.is_none());
}

#[test]
fn update_bot_success_after_selected_bot_removed_keeps_selection_empty() {
    assert!(
        update_projection(Some("selected"), true)
            .selected_bot
            .is_none()
    );
}

#[test]
fn update_bot_success_keeps_an_existing_different_chat() {
    assert_eq!(
        update_projection(Some("selected"), false)
            .selected_bot
            .as_deref(),
        Some("selected")
    );
}

#[test]
fn create_bot_success_still_selects_created_bot_and_reads_its_history() {
    let (_directory, config, requests, server) = fixture(2);
    let state = Arc::new(Mutex::new(Snapshot {
        online: true,
        selected_bot: Some("selected".into()),
        ..Snapshot::default()
    }));
    let pending = state.clone();
    let worker = thread::spawn(move || {
        api_action(
            &config,
            &pending,
            "createBot".into(),
            json!({"name":"Row"}),
            "创建 Bot".into(),
            Some(72),
        )
    });
    let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(request.path, "/api/createBot");
    assert_eq!(request.body, json!({"name":"Row"}));
    request.reply.send(json!({"bot":updated_bot()})).unwrap();
    let history = requests.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(history.path, "/api/history");
    assert_eq!(
        history.body,
        json!({"botId":"row","beforeSeq":i64::MAX,"limit":200})
    );
    history.reply.send(json!({"entries":[]})).unwrap();
    worker.join().unwrap();
    server.join().unwrap();
    let current = state.lock().unwrap();
    assert_eq!(current.selected_bot.as_deref(), Some("row"));
    assert_eq!(
        current.api_action_receipts[&72].outcome,
        ApiActionOutcome::Succeeded
    );
    assert_eq!(
        current.api_action_receipts[&72].target_bot_id.as_deref(),
        Some("row")
    );
    assert!(current.main_history.exhausted);
}
