use crate::*;
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

struct Observed {
    path: String,
    body: Value,
    reply: mpsc::SyncSender<Value>,
}

struct Fixture {
    address: String,
    requests: Option<mpsc::Receiver<Observed>>,
    stop: Arc<AtomicBool>,
    server: Option<thread::JoinHandle<()>>,
}

impl Fixture {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let (observations, requests) = mpsc::channel();
        let server = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut handlers = Vec::new();
            while !stopping.load(Ordering::SeqCst) && Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        assert!(handlers.len() < 32, "fixture connection budget exceeded");
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        stream
                            .set_write_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        let observations = observations.clone();
                        handlers.push(thread::spawn(move || {
                            let mut reader = BufReader::new(stream.try_clone().unwrap());
                            let mut line = String::new();
                            reader.read_line(&mut line).unwrap();
                            let path = line.split_whitespace().nth(1).unwrap().to_owned();
                            let mut size = 0;
                            let mut authenticated = false;
                            loop {
                                line.clear();
                                reader.read_line(&mut line).unwrap();
                                if line == "\r\n" { break; }
                                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                                    size = value.trim().parse::<usize>().unwrap();
                                }
                                authenticated |= line.eq_ignore_ascii_case("authorization: Bearer worker-loopback-token\r\n");
                            }
                            assert!(authenticated && size < 4096);
                            let mut bytes = vec![0; size];
                            reader.read_exact(&mut bytes).unwrap();
                            let (reply, response) = mpsc::sync_channel(1);
                            if observations.send(Observed { path, body:serde_json::from_slice(&bytes).unwrap(), reply }).is_err() {
                                return;
                            }
                            let Ok(body) = response.recv_timeout(Duration::from_secs(5)) else { return; };
                            let body = body.to_string();
                            if let Err(error) = write!(stream,"HTTP/1.1 200 Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()) {
                                assert!(matches!(error.kind(), std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset));
                            }
                        }));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::park_timeout(Duration::from_millis(2))
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            for handler in handlers {
                handler.join().unwrap();
            }
        });
        Self {
            address,
            requests: Some(requests),
            stop,
            server: Some(server),
        }
    }

    fn next(&self, timeout: Duration) -> Result<Observed, mpsc::RecvTimeoutError> {
        self.requests.as_ref().unwrap().recv_timeout(timeout)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.requests.take();
        if let Some(server) = self.server.take() {
            server.join().unwrap();
        }
    }
}

struct Harness {
    runtime: Option<Runtime>,
    commands: Option<thread::JoinHandle<()>>,
    _directory: tempfile::TempDir,
}

impl Harness {
    fn new(address: &str) -> Self {
        Self::with_timeout(address, shared_files::REQUEST_TIMEOUT)
    }

    fn with_timeout(address: &str, timeout: Duration) -> Self {
        assert!(
            env::var_os("CODYNC_TOKEN").is_none(),
            "run this isolated fixture with env -u CODYNC_TOKEN"
        );
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "worker-loopback-token").unwrap();
        let config = Config {
            base_url: address.into(),
            port: 0,
            host_bin: "unused-isolated-worker-fixture".into(),
            token_path,
        };
        let entry = json!({"id":"shared-entry","botId":"worker-owner","seq":1,"kind":"agent","data":{
            "author":"worker-owner","final":true,"files":[{"id":"f80551bc-7e73-4fae-99ac-09e51b775843","name":"fixture.txt","size":3,
            "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]}});
        let state = Arc::new(Mutex::new(Snapshot {
            online: true,
            selected_bot: Some("worker-owner".into()),
            history_request_generation: 1,
            bots: vec![
                bot_from_value(&json!({"id":"worker-owner","name":"Fixture","backend":"fixture"}))
                    .unwrap(),
            ],
            messages: vec![message_from_entry(&entry).unwrap()],
            ..Snapshot::default()
        }));
        let (commands, receiver) = mpsc::channel();
        let host_process = Arc::new(HostProcess(Mutex::new(None)));
        let remote = RemoteRuntime::new(
            remote::host::LocalHost::new(
                "http://127.0.0.1:1",
                remote::secrets::Secret::new("fixture"),
            )
            .unwrap(),
            Arc::new(remote::secrets::MemorySecrets::default()),
        );
        let mut shared_file_worker = shared_files::Worker::new(config.clone(), state.clone());
        shared_file_worker.timeout = timeout;
        let runtime = Runtime(Arc::new(RuntimeCore {
            shared_file_worker,
            state: state.clone(),
            commands,
            next_send_id: AtomicU64::new(1),
            next_api_action_id: AtomicU64::new(1),
            remote,
            host_process: host_process.clone(),
            shutdown: Arc::new(AtomicBool::new(false)),
            send_receipt_store: test_send_receipt_store(),
            memory_read_permits: Arc::new(AtomicUsize::new(0)),
            routine_webhook_permits: Arc::new(AtomicUsize::new(0)),
        }));
        let commands = thread::spawn(move || {
            command_loop(
                config,
                state,
                host_process,
                receiver,
                test_send_receipt_store(),
            )
        });
        Self {
            runtime: Some(runtime),
            commands: Some(commands),
            _directory: directory,
        }
    }

    fn runtime(&self) -> &Runtime {
        self.runtime.as_ref().unwrap()
    }

    fn read(&self) -> shared_files::Pending {
        let target = shared_files::Target::resolve(
            &self.runtime().snapshot(),
            "shared-entry",
            "f80551bc-7e73-4fae-99ac-09e51b775843",
        )
        .unwrap();
        self.runtime().read_shared_file(target, 0).unwrap()
    }

    fn budget(&self) -> Arc<shared_files::Budget> {
        self.runtime().0.shared_file_worker.budget.clone()
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.runtime.take();
        if let Some(commands) = self.commands.take() {
            commands.join().unwrap();
        }
    }
}

fn result(pending: &shared_files::Pending) -> Result<shared_files::Chunk, String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(result) = pending.poll() {
            return result;
        }
        assert!(Instant::now() < deadline, "no terminal readFile result");
        thread::park_timeout(Duration::from_millis(1));
    }
}

fn release_read(request: Observed) {
    assert_eq!(request.path, "/api/readFile");
    assert_eq!(
        request.body,
        json!({"entryId":"shared-entry","fileId":"f80551bc-7e73-4fae-99ac-09e51b775843","offset":0})
    );
    request.reply.send(json!({"size":3,"data":"YWJj"})).unwrap();
}

#[test]
fn slow_shared_file_does_not_block_runtime_readonly_commands() {
    let fixture = Fixture::new();
    let harness = Harness::new(&fixture.address);
    let pending = harness.read();
    let mut slow = Some(fixture.next(Duration::from_secs(3)).unwrap());
    assert_eq!(slow.as_ref().unwrap().path, "/api/readFile");
    harness.runtime().load_page("hello", json!({}));
    let probe = fixture.next(Duration::from_secs(1));
    let reached_while_file_held = probe.is_ok();
    println!(
        "readFile held at HTTP response barrier; hello reached before release: {reached_while_file_held}"
    );
    let probe = match probe {
        Ok(probe) => probe,
        Err(_) => {
            release_read(slow.take().unwrap());
            fixture.next(Duration::from_secs(3)).unwrap()
        }
    };
    assert_eq!(probe.path, "/api/hello");
    assert_eq!(probe.body, json!({}));
    probe
        .reply
        .send(json!({"probe":"hello-completed"}))
        .unwrap();
    harness.runtime().load_page("usage", json!({}));
    let next = fixture.next(Duration::from_secs(3)).unwrap();
    assert_eq!(next.path, "/api/usage");
    let completed_before_file_release =
        slow.is_some() && harness.runtime().snapshot().page_data.contains_key("hello");
    println!("hello snapshot committed before readFile release: {completed_before_file_release}");
    next.reply.send(json!({"probe":"usage-completed"})).unwrap();
    if let Some(slow) = slow.take() {
        release_read(slow);
    }
    let chunk = result(&pending).unwrap();
    assert_eq!(chunk.value, json!({"size":3,"data":"YWJj"}));
    assert!(pending.poll().is_none());
    drop(harness);
    drop(fixture);
    assert!(
        reached_while_file_held && completed_before_file_release,
        "slow readFile blocked the real Runtime command loop"
    );
}

fn wait_outstanding(budget: &shared_files::Budget, expected: usize) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while budget.outstanding.load(Ordering::Acquire) != expected {
        assert!(
            Instant::now() < deadline,
            "shared file permits were not released"
        );
        thread::park_timeout(Duration::from_millis(1));
    }
}

fn admission(harness: &Harness) -> Result<shared_files::Pending, String> {
    let target = shared_files::Target::resolve(
        &harness.runtime().snapshot(),
        "shared-entry",
        "f80551bc-7e73-4fae-99ac-09e51b775843",
    )
    .unwrap();
    harness.runtime().read_shared_file(target, 0)
}

#[test]
fn shared_file_capacity_covers_active_queued_and_unconsumed_results() {
    let fixture = Fixture::new();
    let harness = Harness::new(&fixture.address);
    assert!(
        harness
            .runtime()
            .0
            .shared_file_worker
            .service
            .lock()
            .unwrap()
            .worker
            .is_none()
    );
    let pending: Vec<_> = (0..shared_files::MAX_REQUESTS)
        .map(|_| harness.read())
        .collect();
    let first = fixture.next(Duration::from_secs(3)).unwrap();
    let worker_id = harness
        .runtime()
        .0
        .shared_file_worker
        .service
        .lock()
        .unwrap()
        .worker
        .as_ref()
        .unwrap()
        .thread()
        .id();
    assert_eq!(
        harness.budget().outstanding.load(Ordering::Acquire),
        shared_files::MAX_REQUESTS
    );
    assert!(admission(&harness).err().unwrap().contains("容量已满"));
    assert!(
        matches!(
            fixture.next(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ),
        "only one readFile may execute at a time"
    );
    release_read(first);
    for _ in 1..shared_files::MAX_REQUESTS {
        release_read(fixture.next(Duration::from_secs(3)).unwrap());
    }
    assert!(admission(&harness).err().unwrap().contains("容量已满"));
    for read in pending {
        assert_eq!(result(&read).unwrap().value["data"], "YWJj");
        assert!(read.poll().is_none());
    }
    wait_outstanding(&harness.budget(), 0);
    let next = harness.read();
    release_read(fixture.next(Duration::from_secs(3)).unwrap());
    assert!(result(&next).is_ok());
    assert_eq!(
        worker_id,
        harness
            .runtime()
            .0
            .shared_file_worker
            .service
            .lock()
            .unwrap()
            .worker
            .as_ref()
            .unwrap()
            .thread()
            .id()
    );
    wait_outstanding(&harness.budget(), 0);
    println!(
        "one lazy worker; capacity {} includes active/queued/unconsumed results; consumed results release permits",
        shared_files::MAX_REQUESTS
    );
}

#[test]
fn abandoned_shared_file_consumers_cancel_queued_io_and_release_active_permits() {
    let fixture = Fixture::new();
    let harness = Harness::new(&fixture.address);
    let active = harness.read();
    let first = fixture.next(Duration::from_secs(3)).unwrap();
    let abandoned = harness.read();
    let survivor = harness.read();
    drop(abandoned);
    drop(active);
    assert_eq!(harness.budget().outstanding.load(Ordering::Acquire), 3);
    release_read(first);
    release_read(fixture.next(Duration::from_secs(3)).unwrap());
    assert!(result(&survivor).is_ok());
    wait_outstanding(&harness.budget(), 0);
    assert!(
        matches!(
            fixture.next(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ),
        "cancelled queued consumer must not issue HTTP"
    );
    println!(
        "abandoned queued request issued no HTTP; abandoned active request released after bounded I/O completion"
    );
}

#[test]
fn shared_file_deadline_includes_queue_without_retry_and_releases_capacity() {
    let fixture = Fixture::new();
    let harness = Harness::with_timeout(&fixture.address, Duration::from_millis(300));
    let started = Instant::now();
    let active = harness.read();
    let held = fixture.next(Duration::from_secs(3)).unwrap();
    let queued = harness.read();
    let active_error = result(&active).err().unwrap();
    let queued_error = result(&queued).err().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "queue must share the admission deadline, not receive another full timeout"
    );
    assert!(active_error.contains("未自动重试") || active_error.contains("不自动重试"));
    assert!(queued_error.contains("排队超时") || queued_error.contains("不自动重试"));
    assert!(active.poll().is_none() && queued.poll().is_none());
    wait_outstanding(&harness.budget(), 0);
    drop(held);
    while let Ok(request) = fixture.next(Duration::from_millis(100)) {
        assert_eq!(request.path, "/api/readFile");
        drop(request);
        assert!(
            fixture.next(Duration::from_millis(100)).is_err(),
            "no retry permitted"
        );
    }
    let next = harness.read();
    release_read(fixture.next(Duration::from_secs(3)).unwrap());
    assert!(result(&next).is_ok());
    wait_outstanding(&harness.budget(), 0);
    println!(
        "300ms admission deadline bounds active/queued reads; terminal once; no automatic retry; capacity recovers"
    );
}

#[test]
fn shared_file_workers_and_admission_are_runtime_local() {
    let first_fixture = Fixture::new();
    let first = Harness::new(&first_fixture.address);
    let reads: Vec<_> = (0..shared_files::MAX_REQUESTS)
        .map(|_| first.read())
        .collect();
    let held = first_fixture.next(Duration::from_secs(3)).unwrap();
    let second_fixture = Fixture::new();
    let second = Harness::new(&second_fixture.address);
    let independent = second.read();
    release_read(second_fixture.next(Duration::from_secs(3)).unwrap());
    assert!(result(&independent).is_ok());
    wait_outstanding(&second.budget(), 0);
    assert_eq!(
        first.budget().outstanding.load(Ordering::Acquire),
        shared_files::MAX_REQUESTS
    );
    drop(reads);
    release_read(held);
    wait_outstanding(&first.budget(), 0);
    assert!(first_fixture.next(Duration::from_millis(100)).is_err());
    println!("a full Runtime with held I/O does not consume another Runtime's worker or permits");
}

#[test]
fn runtime_drop_joins_shared_file_worker_and_completes_pending_results() {
    let fixture = Fixture::new();
    let harness = Harness::with_timeout(&fixture.address, Duration::from_millis(300));
    let active = harness.read();
    let held = fixture.next(Duration::from_secs(3)).unwrap();
    let queued = harness.read();
    let budget = harness.budget();
    let started = Instant::now();
    drop(harness);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(budget.closed.load(Ordering::Acquire));
    assert!(result(&active).is_err());
    assert!(result(&queued).err().unwrap().contains("已关闭"));
    assert!(active.poll().is_none() && queued.poll().is_none());
    wait_outstanding(&budget, 0);
    drop(held);
    assert!(fixture.next(Duration::from_millis(100)).is_err());
    println!(
        "Runtime drop joined its sole worker within the controlled 300ms I/O deadline; no queued HTTP or surviving permits"
    );
}

#[test]
fn dropping_all_shared_file_consumers_releases_held_io_at_deadline() {
    let fixture = Fixture::new();
    let harness = Harness::with_timeout(&fixture.address, Duration::from_millis(300));
    let active = harness.read();
    let held = fixture.next(Duration::from_secs(3)).unwrap();
    let queued: Vec<_> = (1..shared_files::MAX_REQUESTS)
        .map(|_| harness.read())
        .collect();
    let budget = harness.budget();
    drop(active);
    drop(queued);
    wait_outstanding(&budget, 0);
    drop(held);
    assert!(fixture.next(Duration::from_millis(100)).is_err());
    drop(harness);
    assert!(budget.closed.load(Ordering::Acquire));
    println!(
        "all consumers exited while HTTP was held; I/O deadline released all 8 permits without a response or queued HTTP"
    );
}
