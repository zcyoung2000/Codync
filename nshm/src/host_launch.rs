use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

pub(super) fn binary(home: &Path) -> PathBuf {
    if let Some(explicit) = env::var_os("CODYNC_HOST_BIN") {
        return explicit.into();
    }
    let mut candidates = Vec::new();
    if let Ok(executable) = env::current_exe()
        && let Some(bundled) = bundled_host(&executable)
    {
        candidates.push(bundled);
    }
    candidates.extend(search_paths(home, env::var_os("PATH").as_deref()));
    first_executable(candidates).unwrap_or_else(|| "codync-host".into())
}

fn bundled_host(executable: &Path) -> Option<PathBuf> {
    let directory = executable.parent()?;
    let contents = directory.parent()?;
    (directory.file_name()? == "MacOS" && contents.file_name()? == "Contents")
        .then(|| contents.join("Resources/codync-host"))
}

fn search_paths(home: &Path, path: Option<&OsStr>) -> Vec<PathBuf> {
    let mut candidates: Vec<_> = path
        .into_iter()
        .flat_map(env::split_paths)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join("codync-host"))
        .collect();
    candidates.extend([
        home.join(".local/bin/codync-host"),
        "/opt/homebrew/bin/codync-host".into(),
        "/usr/local/bin/codync-host".into(),
        "/usr/bin/codync-host".into(),
        home.join(".cargo/bin/codync-host"),
    ]);
    candidates
}

fn first_executable(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|candidate| {
        candidate.metadata().is_ok_and(|metadata| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                metadata.is_file()
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_success_without_valid_credentials_does_not_mark_host_connected() {
        use crate::{Config, HostBind, HostProcess, Snapshot, start_host_with_bind};
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let finished = Arc::new(AtomicBool::new(false));
        let done = finished.clone();
        let server = std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut request = String::new();
                let mut reader = BufReader::new(&mut stream);
                reader.read_line(&mut request).unwrap();
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header == "\r\n" {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:")
                    {
                        length = value.trim().parse::<usize>().unwrap();
                    }
                }
                reader.read_exact(&mut vec![0; length]).unwrap();
                let (status, body) = if request.starts_with("GET /health ") {
                    ("200 OK", r#"{"version":"fixture"}"#)
                } else {
                    ("401 Unauthorized", r#"{"error":"fixture unauthorized"}"#)
                };
                write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let directory = tempfile::tempdir().unwrap();
        let token_path = directory.path().join("token");
        std::fs::write(&token_path, "isolated-test-token").unwrap();
        let config = Config {
            base_url: format!("http://127.0.0.1:{port}"),
            port,
            host_bin: "fixture-must-not-execute".into(),
            token_path,
        };
        let state = Arc::new(Mutex::new(Snapshot::default()));
        start_host_with_bind(
            &config,
            &state,
            &HostProcess(Mutex::new(None)),
            HostBind::Loopback,
        );
        finished.store(true, Ordering::SeqCst);
        server.join().unwrap();
        let snapshot = state.lock().unwrap();
        assert!(
            !snapshot.online,
            "unauthenticated health is not a connected Host"
        );
        assert!(!snapshot.host_owned);
        assert!(snapshot.notice.contains("401"));
    }

    #[test]
    fn desktop_paths_include_official_install_locations_without_shell_exports() {
        let paths = search_paths(Path::new("/isolated"), Some(OsStr::new("/usr/bin:/bin")));
        assert_eq!(paths[0], Path::new("/usr/bin/codync-host"));
        assert!(paths.contains(&PathBuf::from("/isolated/.local/bin/codync-host")));
        assert!(paths.contains(&PathBuf::from("/opt/homebrew/bin/codync-host")));
        assert!(paths.contains(&PathBuf::from("/usr/local/bin/codync-host")));
        assert!(paths.contains(&PathBuf::from("/isolated/.cargo/bin/codync-host")));
    }

    #[test]
    fn desktop_discovery_does_not_add_current_working_directory() {
        let paths = search_paths(Path::new("/isolated"), Some(OsStr::new(":.:relative:/bin")));
        assert!(paths.iter().all(|path| path.is_absolute()));
        assert_eq!(paths[0], Path::new("/bin/codync-host"));
    }

    #[test]
    fn bundled_host_requires_macos_bundle_structure() {
        assert_eq!(
            bundled_host(Path::new("/App.app/Contents/MacOS/App")),
            Some("/App.app/Contents/Resources/codync-host".into())
        );
        assert_eq!(bundled_host(Path::new("/target/debug/App")), None);
    }

    #[test]
    #[cfg(unix)]
    fn discovery_skips_non_executable_files_and_preserves_precedence() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("missing");
        let blocked = directory.path().join("blocked");
        let first = directory.path().join("first");
        let second = directory.path().join("second");
        for (path, mode) in [(&blocked, 0o600), (&first, 0o700), (&second, 0o700)] {
            std::fs::write(path, "fixture").unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        assert_eq!(
            first_executable([
                missing,
                directory.path().to_owned(),
                blocked,
                first.clone(),
                second
            ]),
            Some(first)
        );
    }
}
