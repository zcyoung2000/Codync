// Cargo integration test that exercises the installed official Rust Host against
// a temporary CODYNC_HOME. It never reads or changes the user's real Host state.
#[cfg(test)]
mod official_host_smoke {
    use crate::{Config, api_call, read_token};
    use reqwest::blocking::Client;
    use serde_json::{Value, json};
    use std::env;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::process::{Command as ProcessCommand, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    struct IsolatedHost {
        child: std::process::Child,
        home: PathBuf,
    }

    impl Drop for IsolatedHost {
        fn drop(&mut self) {
            #[cfg(unix)]
            let _ = ProcessCommand::new("/bin/kill")
                .args(["-TERM", &self.child.id().to_string()])
                .status();
            #[cfg(not(unix))]
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.home);
        }
    }

    #[test]
    fn official_host_bot_edit_attachment_and_chat_round_trip_use_isolated_home() {
        use base64::Engine as _;

        let host_bin = env::var("CODYNC_TEST_HOST_BIN").unwrap_or_else(|_| "codync-host".into());
        let port = TcpListener::bind("127.0.0.1:0")
            .expect("reserve a free loopback port")
            .local_addr()
            .unwrap()
            .port();
        let home = env::temp_dir().join(format!("codync-nsh-bot-qa-{}-{port}", std::process::id()));
        std::fs::create_dir_all(&home).expect("create isolated CODYNC_HOME");
        let child = ProcessCommand::new(&host_bin)
            .args(["serve", "--port", &port.to_string(), "--bind", "127.0.0.1"])
            .env("CODYNC_HOME", &home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| {
                panic!("start isolated official codync-host ({host_bin}): {error}")
            });
        let mut host = IsolatedHost {
            child,
            home: home.clone(),
        };
        let base_url = format!("http://127.0.0.1:{port}");
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(8))
            .build()
            .expect("build QA HTTP client");
        let started = Instant::now();
        while client.get(format!("{base_url}/health")).send().is_err()
            || !home.join("token").is_file()
        {
            if let Some(status) = host.child.try_wait().expect("check isolated Host") {
                panic!("isolated official Host exited during startup: {status}");
            }
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "isolated Host did not become ready"
            );
            thread::sleep(Duration::from_millis(100));
        }
        let config = Config {
            base_url: base_url.clone(),
            port,
            host_bin,
            token_path: home.join("token"),
        };
        let token = read_token(&config).expect("isolated Host token");
        let bot = api_call(
            &client,
            &config,
            &token,
            "createBot",
            json!({
                "name": "NSH QA bot",
                "description": "isolated API behavior test",
                "backend": "custom",
                "command": "/usr/bin/false",
                "cwd": home.to_string_lossy(),
                "permission": "ask",
                "mode": "auto",
                "skills": [],
                "connectors": [],
                "projects": [home.to_string_lossy()]
            }),
        )
        .expect("official createBot")["bot"]
            .clone();
        let bot_id = bot["id"].as_str().expect("created bot ID").to_owned();
        assert_eq!(bot["backend"], "custom");

        let edited = api_call(
            &client,
            &config,
            &token,
            "updateBot",
            json!({
                "id": bot_id,
                "name": "NSH QA bot edited",
                "description": "round-trip verified",
                "backend": "custom",
                "command": "/usr/bin/false",
                "cwd": home.to_string_lossy(),
                "projects": [home.to_string_lossy()],
                "permission": "auto",
                "mode": "auto",
                "model": null,
                "avatarColor": "green",
                "avatarShape": "blob",
                "skills": [],
                "connectors": [],
                "fastMode": false,
                "pinned": true,
                "hidden": false,
                "notify": false,
                "computer": false,
                "manageTeam": false,
                "sharedMemory": false,
                "harnessMemory": false,
                "fallbacks": [],
                "modelOptions": {},
                "maxThreads": 3,
                "threadWorktrees": false,
                "slowNearLimit": false,
                "worktreeMode": "sideBySide"
            }),
        )
        .expect("official updateBot")["bot"]
            .clone();
        assert_eq!(edited["name"], "NSH QA bot edited");
        // 2.57 removes the legacy permission field; mode is still round-tripped.
        assert_eq!(edited["mode"], "auto");
        if !edited["permission"].is_null() {
            assert_eq!(edited["permission"], "auto");
        }
        assert_eq!(edited["pinned"], true);
        assert_eq!(edited["avatarColor"], "green");

        let upload_id = uuid::Uuid::new_v4().to_string();
        let payload = b"isolated attachment round trip";
        let uploaded = api_call(
            &client,
            &config,
            &token,
            "upload",
            json!({
                "botId": bot_id,
                "uploadId": upload_id,
                "name": "qa.txt",
                "data": base64::engine::general_purpose::STANDARD.encode(payload),
                "offset": 0,
                "done": true
            }),
        )
        .expect("official attachment upload");
        assert_eq!(uploaded["attachment"]["name"], "qa.txt");

        let sent = api_call(
            &client,
            &config,
            &token,
            "send",
            json!({
                "botId": bot_id,
                "text": "NSH protocol smoke",
                "clientNonce": format!("nsh-qa-{port}"),
                "attachments": [upload_id]
            }),
        )
        .expect("official send");
        assert_eq!(sent["entry"]["kind"], "user");
        assert_eq!(sent["entry"]["data"]["text"], "NSH protocol smoke");
        assert_eq!(sent["entry"]["data"]["attachments"][0]["name"], "qa.txt");

        let history = api_call(
            &client,
            &config,
            &token,
            "history",
            json!({
                "botId": bot_id,
                "beforeSeq": i64::MAX,
                "limit": 20
            }),
        )
        .expect("official history");
        assert!(history["entries"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|entry| entry["data"]["clientNonce"] == format!("nsh-qa-{port}"))
        }));

        let cursor = api_call(&client, &config, &token, "hello", json!({}))
            .expect("read Host cursor before thread smoke")["rev"]
            .as_i64()
            .expect("Host revision");
        let response = client
            .get(format!("{base_url}/events?since={cursor}&client=desktop"))
            .bearer_auth(&token)
            .send()
            .expect("open live SSE for thread smoke");
        let (event_tx, event_rx) = std::sync::mpsc::channel::<Value>();
        thread::spawn(move || {
            for line in BufReader::new(response).lines().map_while(Result::ok) {
                if let Some(data) = line.strip_prefix("data:")
                    && let Ok(event) = serde_json::from_str::<Value>(data.trim())
                    && event_tx.send(event).is_err()
                {
                    break;
                }
            }
        });

        let started = api_call(
            &client,
            &config,
            &token,
            "startThread",
            json!({"botId": bot_id, "text": "NSH isolated thread round trip", "setup": null}),
        )
        .expect("official startThread");
        let task_id = started["taskId"]
            .as_str()
            .expect("startThread task ID")
            .to_owned();
        let owner_bot_id = started["botId"]
            .as_str()
            .expect("startThread parent Bot ID")
            .to_owned();
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut thread_id = None;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = event_rx.recv_timeout(remaining.min(Duration::from_secs(2))) else {
                continue;
            };
            if event["type"] == "bot"
                && event["bot"]["id"] == owner_bot_id
                && let Some(work) = event["bot"]["work"].as_array()
                && let Some(row) = work.iter().find(|row| row["id"] == task_id)
                && let Some(id) = row["thread"].as_str()
            {
                thread_id = Some(id.to_owned());
                break;
            }
        }
        let thread_id =
            thread_id.expect("Host roster event should resolve taskId to a distinct thread ID");
        assert_ne!(thread_id, task_id, "taskId is not a threadId");

        let transcript = api_call(
            &client,
            &config,
            &token,
            "threadEntries",
            json!({"botId": owner_bot_id, "threadId": thread_id}),
        )
        .expect("official threadEntries");
        assert_eq!(transcript["thread"]["id"], thread_id);
        assert!(transcript["entries"].as_array().is_some_and(|entries| {
            entries
                .iter()
                .any(|entry| entry["data"]["text"] == "NSH isolated thread round trip")
        }));

        let thread_send = api_call(
            &client,
            &config,
            &token,
            "send",
            json!({"botId": owner_bot_id, "taskId": task_id, "text": "NSH thread SSE probe", "clientNonce": format!("nsh-thread-qa-{port}"), "attachments": []}),
        )
        .expect("official thread send");
        let thread_entry_id = thread_send["entry"]["id"]
            .as_str()
            .expect("thread entry ID");
        assert_eq!(thread_send["entry"]["botId"], thread_id);
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut saw_live_thread_entry = false;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = event_rx.recv_timeout(remaining.min(Duration::from_secs(2))) else {
                continue;
            };
            if event["type"] == "threadEntry" && event["entry"]["id"] == thread_entry_id {
                saw_live_thread_entry = true;
                break;
            }
        }
        assert!(
            saw_live_thread_entry,
            "thread sends should arrive as official threadEntry SSE events"
        );
        api_call(
            &client,
            &config,
            &token,
            "renameWork",
            json!({"botId": owner_bot_id, "taskId": task_id, "title": "NSH renamed thread"}),
        )
        .expect("official renameWork");
        let renamed = api_call(
            &client,
            &config,
            &token,
            "threadEntries",
            json!({"botId": owner_bot_id, "threadId": thread_id}),
        )
        .expect("official threadEntries after rename");
        assert_eq!(renamed["thread"]["title"], "NSH renamed thread");

        let routine = api_call(&client, &config, &token, "saveRoutine", json!({
            "botId": bot_id,
            "name": "NSH QA routine",
            "instruction": "This is an isolated smoke test",
            "schedule": {"kind":"cron", "calendarStyle":"daily", "hour":9, "minute":0, "zone":"UTC"}
        })).expect("official saveRoutine")["routine"].clone();
        let routine_id = routine["id"].as_str().expect("routine ID").to_owned();
        assert_eq!(routine["name"], "NSH QA routine");
        let routines = api_call(
            &client,
            &config,
            &token,
            "routines",
            json!({"botId": bot_id}),
        )
        .expect("official routines listing");
        assert!(
            routines["routines"]
                .as_array()
                .is_some_and(|items| items.iter().any(|row| row["id"] == routine_id))
        );
        api_call(
            &client,
            &config,
            &token,
            "setRoutineEnabled",
            json!({"botId": bot_id, "id": routine_id, "enabled": false}),
        )
        .expect("official setRoutineEnabled");
        let paused = api_call(
            &client,
            &config,
            &token,
            "routines",
            json!({"botId": bot_id}),
        )
        .expect("official routines after pause");
        assert!(paused["routines"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|row| row["id"] == routine_id && row["enabled"] == false)
        }));
        api_call(
            &client,
            &config,
            &token,
            "runRoutine",
            json!({"botId": bot_id, "id": routine_id}),
        )
        .expect("official runRoutine");
        api_call(
            &client,
            &config,
            &token,
            "deleteRoutine",
            json!({"botId": bot_id, "id": routine_id}),
        )
        .expect("official deleteRoutine");

        let workflow = api_call(
            &client,
            &config,
            &token,
            "createWorkflow",
            json!({"title":"NSH QA workflow"}),
        )
        .expect("official createWorkflow")["workflow"]
            .clone();
        let workflow_id = workflow["id"].as_str().expect("workflow ID").to_owned();
        assert_eq!(workflow["title"], "NSH QA workflow");
        let workflows = api_call(&client, &config, &token, "workflows", json!({}))
            .expect("official workflows listing");
        assert!(
            workflows["workflows"]
                .as_array()
                .is_some_and(|items| items.iter().any(|row| row["id"] == workflow_id))
        );
        api_call(
            &client,
            &config,
            &token,
            "setWorkflowEnabled",
            json!({"id": workflow_id, "enabled": false}),
        )
        .expect("official setWorkflowEnabled");
        api_call(
            &client,
            &config,
            &token,
            "deleteWorkflow",
            json!({"id": workflow_id}),
        )
        .expect("official deleteWorkflow");

        api_call(
            &client,
            &config,
            &token,
            "deleteBot",
            json!({"botId": bot_id}),
        )
        .expect("official deleteBot");
        drop(host);
    }

    #[test]
    fn official_host_native_ui_chat_and_thread_round_trip_use_isolated_home() {
        if env::var("CODYNC_RUN_NSH_UI_E2E").as_deref() != Ok("1") {
            return;
        }
        let host_bin = env::var("CODYNC_TEST_HOST_BIN").unwrap_or_else(|_| "codync-host".into());
        let port = TcpListener::bind("127.0.0.1:0")
            .expect("reserve a free loopback port")
            .local_addr()
            .unwrap()
            .port();
        let home = env::temp_dir().join(format!("codync-nsh-ui-qa-{}-{port}", std::process::id()));
        std::fs::create_dir_all(&home).expect("create isolated UI E2E CODYNC_HOME");
        let child = ProcessCommand::new(&host_bin)
            .args(["serve", "--port", &port.to_string(), "--bind", "127.0.0.1"])
            .env("CODYNC_HOME", &home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("start isolated official Host ({host_bin}): {error}"));
        let mut host = IsolatedHost {
            child,
            home: home.clone(),
        };
        let base_url = format!("http://127.0.0.1:{port}");
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(8))
            .build()
            .expect("build isolated UI E2E HTTP client");
        let started = Instant::now();
        while client.get(format!("{base_url}/health")).send().is_err()
            || !home.join("token").is_file()
        {
            if let Some(status) = host.child.try_wait().expect("check isolated Host") {
                panic!("isolated UI Host exited during startup: {status}");
            }
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "isolated UI Host did not become ready"
            );
            thread::sleep(Duration::from_millis(100));
        }
        let config = Config {
            base_url: base_url.clone(),
            port,
            host_bin: host_bin.clone(),
            token_path: home.join("token"),
        };
        let token = read_token(&config).expect("isolated UI Host token");
        std::fs::create_dir_all(home.join("ui-project"))
            .expect("create isolated Bot project folder");
        api_call(
            &client,
            &config,
            &token,
            "createBot",
            json!({
                "name": "NSH UI E2E Bot",
                "description": "temporary native UI acceptance fixture",
                "backend": "custom",
                "command": "/usr/bin/false",
                "cwd": home.join("ui-project").to_string_lossy(),
                "permission": "ask",
                "mode": "auto",
                "skills": [],
                "connectors": [],
                "projects": [home.join("ui-project").to_string_lossy()]
            }),
        )
        .expect("create isolated UI E2E Bot");

        let nsh = env::var("CODYNC_TEST_NSH_BIN")
            .unwrap_or_else(|_| "/Users/Henry/.local/bin/nsh".into());
        let nsh_project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../nsh-client");
        let test_source = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/HostE2E.test.tsx"),
        )
        .expect("read opt-in native UI E2E test");
        assert!(
            test_source.contains("test.skip("),
            "UI E2E test must be opt-in by default"
        );
        let test_body = test_source.replacen("test.skip(", "test(", 1);
        let test_name = format!("HostE2E-{}-{port}.test.tsx", std::process::id());
        let test_path = nsh_project.join(&test_name);
        struct RemoveTestFile(PathBuf);
        impl Drop for RemoveTestFile {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        std::fs::write(&test_path, test_body).expect("activate temporary opt-in UI test");
        let _test_file = RemoveTestFile(test_path);
        let output = ProcessCommand::new(&nsh)
            .args(["test", &test_name])
            .current_dir(&nsh_project)
            .env("CODYNC_URL", &base_url)
            .env("CODYNC_TOKEN_FILE", &config.token_path)
            .env("CODYNC_HOST_BIN", &host_bin)
            .env("CODYNC_HOME", &home)
            .output()
            .unwrap_or_else(|error| panic!("run real NSH UI E2E with `{nsh}`: {error}"));
        assert!(
            output.status.success(),
            "NSH UI E2E failed (status {}):\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        drop(host);
    }

    #[test]
    fn official_host_health_hello_and_sse_use_an_isolated_home() {
        let host_bin = env::var("CODYNC_TEST_HOST_BIN").unwrap_or_else(|_| "codync-host".into());
        let port = TcpListener::bind("127.0.0.1:0")
            .expect("reserve a free loopback port")
            .local_addr()
            .unwrap()
            .port();
        let home =
            env::temp_dir().join(format!("codync-nsh-host-qa-{}-{port}", std::process::id()));
        std::fs::create_dir_all(&home).expect("create isolated CODYNC_HOME");
        let child = ProcessCommand::new(&host_bin)
            .arg("serve")
            .arg("--port")
            .arg(port.to_string())
            .arg("--bind")
            .arg("127.0.0.1")
            .env("CODYNC_HOME", &home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| {
                panic!("start isolated official codync-host ({host_bin}): {error}")
            });
        let mut host = IsolatedHost {
            child,
            home: home.clone(),
        };
        let base_url = format!("http://127.0.0.1:{port}");
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
            .expect("build QA HTTP client");

        let started = Instant::now();
        loop {
            if let Some(status) = host.child.try_wait().expect("check isolated Host process") {
                panic!("isolated official Host exited during startup: {status}");
            }
            if client.get(format!("{base_url}/health")).send().is_ok()
                && home.join("token").is_file()
            {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "isolated Host did not become ready"
            );
            thread::sleep(Duration::from_millis(100));
        }

        let config = Config {
            base_url: base_url.clone(),
            port,
            host_bin,
            token_path: home.join("token"),
        };
        let token = read_token(&config).expect("isolated Host created a private token file");
        let hello = api_call(&client, &config, &token, "hello", json!({}))
            .expect("official Host hello API should work");
        let version = hello["version"].as_str().expect("official Host version");
        assert!(
            version.starts_with("2."),
            "unsupported Host version: {version}"
        );
        assert!(hello["rev"].is_i64());

        let response = client
            .get(format!("{base_url}/events?since=0&client=desktop"))
            .bearer_auth(&token)
            .send()
            .expect("open official Host event stream");
        assert!(response.status().is_success());
        let event = BufReader::new(response)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| line.strip_prefix("data:").map(str::trim).map(str::to_owned))
            .find_map(|data| serde_json::from_str::<Value>(&data).ok())
            .expect("official SSE stream should send its hello event");
        assert_eq!(event["type"], "hello");
        assert!(event["hostId"].as_str().is_some_and(|id| !id.is_empty()));
        drop(host);
    }
}
