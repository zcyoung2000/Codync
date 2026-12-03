//! Opt-in lifecycle verification with only disposable Host state and fake credentials.
use super::*;
use std::net::{TcpListener, UdpSocket};
use std::time::Instant;

struct Owned {
    process: HostProcess,
}
impl Drop for Owned {
    fn drop(&mut self) {
        terminate_owned_host(&self.process);
    }
}
fn wait_ready(base: &str) {
    let http = Client::builder()
        .timeout(Duration::from_millis(500))
        .no_proxy()
        .build()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if http
            .get(format!("{base}/health"))
            .send()
            .is_ok_and(|r| r.status().is_success())
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "temporary Host did not become ready"
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "explicit opt-in temporary official Host binds to all interfaces, never production data"]
fn official_host_bind_is_explicit_reversible_and_external_hosts_are_not_taken_over() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = tempfile::Builder::new()
        .prefix("codync-nsh-bind-qa-")
        .tempdir()
        .unwrap();
    let binary =
        env::var("CODYNC_TEST_HOST_BIN").unwrap_or_else(|_| "/opt/homebrew/bin/codync-host".into());
    let seed = ProcessCommand::new("python3").args(["-c", "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('CREATE TABLE kv(k TEXT PRIMARY KEY,v TEXT NOT NULL)'); c.execute(\"INSERT INTO kv VALUES('analytics_enabled','false')\"); c.commit()"])
        .arg(home.path().join("codync.db")).status().unwrap();
    assert!(seed.success());
    let wrapper = home.path().join("isolated-host.py");
    let environment = json!({"HOME":home.path(),"CODYNC_HOME":home.path(),"PATH":"/usr/bin:/bin:/opt/homebrew/bin","CODYNC_CLOUD":"off","CODYNC_CLOUD_URL":"http://127.0.0.1:1"});
    std::fs::write(
        &wrapper,
        format!(
            "#!/usr/bin/python3\nimport os,sys\nos.execve({},[{}]+sys.argv[1:],{})\n",
            json!(binary),
            json!(binary),
            environment
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let config = Config {
        base_url: format!("http://127.0.0.1:{port}"),
        port,
        host_bin: wrapper.to_string_lossy().into(),
        token_path: home.path().join("token"),
    };
    let state = Arc::new(Mutex::new(Snapshot::default()));
    let owner = Owned {
        process: HostProcess(Mutex::new(None)),
    };
    start_host(&config, &state, &owner.process);
    wait_ready(&config.base_url);
    assert!(state.lock().unwrap().host_owned);
    assert_eq!(state.lock().unwrap().host_bind, Some(HostBind::Loopback));
    let original = owner.process.0.lock().unwrap().as_ref().unwrap().id();
    change_host_bind(
        &config,
        &state,
        &owner.process,
        HostBind::PhoneAllInterfaces,
    );
    wait_ready(&config.base_url);
    assert_ne!(
        original,
        owner.process.0.lock().unwrap().as_ref().unwrap().id()
    );
    assert_eq!(
        state.lock().unwrap().host_bind,
        Some(HostBind::PhoneAllInterfaces)
    );
    let token = std::fs::read_to_string(&config.token_path).unwrap();
    let client = Client::builder()
        .timeout(Duration::from_secs(2))
        .no_proxy()
        .build()
        .unwrap();
    assert!(
        client
            .post(format!("{}/api/hello", config.base_url))
            .bearer_auth(token.trim())
            .json(&json!({}))
            .send()
            .unwrap()
            .status()
            .is_success()
    );
    // Prefer a physical macOS interface; a system VPN may route documentation IPs to
    // a virtual adapter whose own address is not locally reachable.
    #[cfg(target_os = "macos")]
    let physical = (0..8).find_map(|index| {
        ProcessCommand::new("/usr/sbin/ipconfig")
            .args(["getifaddr", &format!("en{index}")])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .and_then(|ip| ip.trim().parse::<std::net::IpAddr>().ok())
    });
    #[cfg(not(target_os = "macos"))]
    let physical: Option<std::net::IpAddr> = None;
    // UDP connect chooses a local route only; no packet is sent to this documentation address.
    let route = UdpSocket::bind("0.0.0.0:0").unwrap();
    route.connect("192.0.2.1:9").unwrap();
    let ip = physical.unwrap_or_else(|| route.local_addr().unwrap().ip());
    assert!(
        !ip.is_loopback() && !ip.is_unspecified(),
        "nonloopback interface required for this opt-in test"
    );
    let lan = format!("http://{ip}:{port}");
    assert_eq!(
        client
            .get(format!("{lan}/health"))
            .send()
            .unwrap()
            .status()
            .as_u16(),
        200
    );
    assert_eq!(
        client
            .post(format!("{lan}/api/hello"))
            .bearer_auth(token.trim())
            .json(&json!({}))
            .send()
            .unwrap()
            .status()
            .as_u16(),
        401,
        "official Host refuses Bearer API from nonloopback peers even with a valid token"
    );
    assert_eq!(
        client
            .get(format!("{lan}/events?since=0&client=desktop"))
            .bearer_auth(token.trim())
            .send()
            .unwrap()
            .status()
            .as_u16(),
        401
    );
    let other = Owned {
        process: HostProcess(Mutex::new(None)),
    };
    let other_state = Arc::new(Mutex::new(Snapshot::default()));
    change_host_bind(
        &config,
        &other_state,
        &other.process,
        HostBind::PhoneAllInterfaces,
    );
    assert!(
        other.process.0.lock().unwrap().is_none(),
        "external Host was not taken over"
    );
    assert!(!other_state.lock().unwrap().host_owned);
    stop_host(&other_state, &other.process);
    assert!(
        client
            .get(format!("{lan}/health"))
            .send()
            .unwrap()
            .status()
            .is_success()
    );
    change_host_bind(&config, &state, &owner.process, HostBind::Loopback);
    wait_ready(&config.base_url);
    assert_eq!(state.lock().unwrap().host_bind, Some(HostBind::Loopback));
    assert!(
        client.get(format!("{lan}/health")).send().is_err(),
        "restoring loopback closes LAN listener"
    );
    stop_host(&state, &owner.process);
    assert!(!state.lock().unwrap().host_owned);
    assert_eq!(state.lock().unwrap().host_bind, None);
    assert!(owner.process.0.lock().unwrap().is_none());
}
