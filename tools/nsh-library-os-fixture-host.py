#!/usr/bin/env python3
"""Loopback-only synthetic Host and isolated NSH Library acceptance launcher."""

import argparse
import base64
import hashlib
import hmac
import http.server
import json
import os
from pathlib import Path
import secrets
import signal
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import urllib.parse


ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "nsh-client/tests/native-library-os-bridge"
NATIVE_EXT = ROOT / "nsh-client/ext/codync-native"
FIXTURE_PROJECT_FILES = (
    "App.tsx", "controller.ts", "data.json", "nsh.json", "nsh.lock", "README.md",
    "Read.test.tsx", "CorruptArtifact.test.tsx", "CorruptFile.test.tsx",
)
CHUNK = 384 * 1024
REQUEST_LIMIT = 64 * 1024
MODES = ("build", "read", "corrupt-artifact", "corrupt-file", "os")


def encoded_json(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()


def private_json(path, value):
    with path.open("x", encoding="utf-8") as output:
        os.chmod(path, 0o600)
        json.dump(value, output, indent=2, ensure_ascii=False)
        output.write("\n")


class Dataset:
    def __init__(self):
        self.spec = json.loads((APP / "data.json").read_text())
        self.html = self.spec["html"].encode()
        self.file = (self.spec["fileLine"] * self.spec["fileRepeats"]).encode()
        self.artifact = {
            "id": self.spec["artifactId"], "botId": self.spec["botId"],
            "entryId": None, "title": self.spec["marker"],
            "size": len(self.html), "sha256": hashlib.sha256(self.html).hexdigest(),
            "createdAt": self.spec["timestamp"], "updatedAt": self.spec["timestamp"], "rev": 1,
        }
        self.files = {}
        for identity, entry, name, content in [
            ("fileId", "entryId", "fileName", self.file),
            ("emptyId", "emptyEntryId", "emptyName", b""),
        ]:
            metadata = {"id": self.spec[identity], "name": self.spec[name], "size": len(content),
                        "sha256": hashlib.sha256(content).hexdigest()}
            self.files[self.spec[identity]] = (self.spec[entry], metadata, content)

    def catalog(self):
        return {"items": [{"kind": "artifact", "artifact": self.artifact}] + [
            {"kind": "file", "entryId": entry, "at": self.spec["timestamp"], "file": metadata}
            for entry, metadata, _content in self.files.values()
        ]}

    def events(self):
        return [
            {"type": "hello", "rev": 3, "catchUp": 2},
            *[{"type": "bot", "rev": index + 2, "bot": {
                "id": bot, "name": self.spec["marker"] if index == 0 else "Fixture other Bot",
                "backend": "fixture", "status": "idle", "rev": index + 2, "deleted": False,
                "work": [], "lead": False,
            }} for index, bot in enumerate([self.spec["botId"], self.spec["otherBotId"]])],
        ]


def exact_body(body, fields):
    return isinstance(body, dict) and set(body) == set(fields)


def unique_object(pairs):
    value = {}
    for key, item in pairs:
        if key in value:
            raise ValueError("duplicate JSON key")
        value[key] = item
    return value


class FixtureServer(http.server.ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 16
    allow_reuse_address = False

    def __init__(self, run_dir, fault="none", read_delay_ms=0):
        self.run_dir = Path(run_dir).absolute()
        self.dataset = Dataset()
        self.fault = fault
        self.read_delay_ms = read_delay_ms
        self.token = secrets.token_hex(32)
        self.stopping = threading.Event()
        self.slots = threading.BoundedSemaphore(16)
        self.audit_lock = threading.Lock()
        self.thread = None
        self.records = []
        self.loopback_guard = None
        super().__init__(("127.0.0.1", 0), FixtureHandler)
        self.authority = f"127.0.0.1:{self.server_port}"
        self.url = f"http://{self.authority}"
        created_run_dir = False
        try:
            if not socket.has_ipv6:
                raise RuntimeError("IPv6 localhost reservation is unavailable; refusing an ambiguous sandbox endpoint")
            self.loopback_guard = socket.socket(socket.AF_INET6, socket.SOCK_STREAM)
            self.loopback_guard.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 1)
            self.loopback_guard.bind(("::1", self.server_port))
            self.loopback_guard.listen(16)
            self.run_dir.mkdir(mode=0o700, parents=False, exist_ok=False)
            created_run_dir = True
            self.run_dir = self.run_dir.resolve(strict=True)
            for directory in ("home", "state", "tmp", "out", "expected"):
                (self.run_dir / directory).mkdir(mode=0o700)
            token_file = self.run_dir / "token"
            token_file.write_text(self.token)
            token_file.chmod(0o600)
            self.audit_path = self.run_dir / "requests.jsonl"
            self.audit_path.touch(mode=0o600, exist_ok=False)
            self.active_path = self.run_dir / "active.json"
            private_json(self.active_path, {"pid": os.getpid()})
            self.host_launch_sentinel = self.run_dir / "host-launch-sentinel"
            self.host_launch_sentinel.write_text(
                "#!/bin/sh\numask 077\nprintf '%s\\n' attempted > \"$CODYNC_HOST_SENTINEL_RECORD\"\nexit 78\n"
            )
            self.host_launch_sentinel.chmod(0o700)
            expected = {"fixture-artifact.html": self.dataset.html,
                        self.dataset.spec["fileName"]: self.dataset.file,
                        self.dataset.spec["emptyName"]: b""}
            for name, content in expected.items():
                path = self.run_dir / "expected" / name
                path.write_bytes(content)
                path.chmod(0o600)
            self.manifest = {
                "marker": self.dataset.spec["marker"], "url": self.url,
                "pid": os.getpid(), "fault": fault, "readDelayMs": read_delay_ms,
                "catalog": self.dataset.catalog(), "chunkBytes": CHUNK,
                "expected": {name: {"size": len(content), "sha256": hashlib.sha256(content).hexdigest()}
                             for name, content in expected.items()},
                "osAcceptance": "not-run", "productionHostBinaryConfigured": False,
                "hostLaunchSentinel": str(self.host_launch_sentinel),
            }
            private_json(self.run_dir / "manifest.json", self.manifest)
            private_json(self.run_dir / "environment.json", self.runtime_environment())
        except BaseException as error:
            if self.loopback_guard is not None:
                self.loopback_guard.close()
            self.server_close()
            if created_run_dir:
                shutil.rmtree(self.run_dir)
            if isinstance(error, OSError):
                raise RuntimeError("cannot create the isolated loopback fixture") from error
            raise

    def runtime_environment(self):
        return {"HOME": str(self.run_dir / "home"), "CODYNC_HOME": str(self.run_dir / "state"),
                "TMPDIR": str(self.run_dir / "tmp"), "TMP": str(self.run_dir / "tmp"),
                "CODYNC_TOKEN_FILE": str(self.run_dir / "token"),
                "CODYNC_URL": self.url, "CODYNC_PORT": str(self.server_port),
                "CODYNC_HOST_BIN": str(self.host_launch_sentinel),
                "CODYNC_HOST_SENTINEL_RECORD": str(self.run_dir / "host-launch-attempted"),
                "XDG_CONFIG_HOME": str(self.run_dir / "home/.config"),
                "XDG_DATA_HOME": str(self.run_dir / "home/.local/share"),
                "XDG_CACHE_HOME": str(self.run_dir / "home/.cache")}

    def process_request(self, request, client_address):
        if not self.slots.acquire(blocking=False):
            self.shutdown_request(request)
            return
        try:
            super().process_request(request, client_address)
        except BaseException:
            self.slots.release()
            raise

    def process_request_thread(self, request, client_address):
        try:
            super().process_request_thread(request, client_address)
        finally:
            self.slots.release()

    def record(self, method, route, status, authenticated=False, body=None):
        known = {"/health", "/events", "/api/hello", "/api/history", "/api/library",
                 "/api/readArtifact", "/api/readFile"}
        record = {"method": method, "route": route if route in known else "<unknown>",
                  "status": status, "authenticated": authenticated}
        if isinstance(body, dict) and route in known:
            record["body"] = body
        with self.audit_lock:
            self.records.append(record)
            with self.audit_path.open("ab") as output:
                output.write(encoded_json(record) + b"\n")

    def start(self):
        self.thread = threading.Thread(target=self.serve_forever, kwargs={"poll_interval": 0.05})
        self.thread.start()
        return self

    def close(self):
        self.stopping.set()
        if self.thread is not None:
            self.shutdown()
            self.thread.join(timeout=5)
            if self.thread.is_alive():
                raise RuntimeError("fixture server did not stop")
        self.server_close()
        if self.loopback_guard is not None:
            self.loopback_guard.close()
        if self.active_path.exists():
            self.active_path.unlink()


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def setup(self):
        super().setup()
        self.connection.settimeout(5)
        self.authenticated = False
        self.body = None

    def log_message(self, _format, *_args):
        pass

    def send_error(self, code, message=None, explain=None):
        self.answer(code, {"error": "unsupported fixture request"})

    def answer(self, status, body):
        payload = encoded_json(body)
        self.server.record(self.command, self.path.split("?")[0], status, self.authenticated,
                           self.body if status == 200 else None)
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True
        try:
            self.wfile.write(payload)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def admit(self, auth=True):
        if self.client_address[0] != "127.0.0.1" or self.headers.get_all("Host") != [self.server.authority]:
            self.answer(403, {"error": "literal loopback Host required"})
            return False
        if self.headers.get("Origin") or self.headers.get("Transfer-Encoding"):
            self.answer(403, {"error": "browser origins and transfer encoding refused"})
            return False
        values = self.headers.get_all("Authorization", [])
        self.authenticated = len(values) == 1 and hmac.compare_digest(
            values[0].encode(), f"Bearer {self.server.token}".encode())
        if auth and not self.authenticated:
            self.answer(401, {"error": "fixture authentication required"})
            return False
        return True

    def do_GET(self):
        if not self.admit(auth=self.path != "/health"):
            return
        if self.path == "/health":
            self.answer(200, {"version": self.server.dataset.spec["marker"]})
            return
        parsed = urllib.parse.urlsplit(self.path)
        query = urllib.parse.parse_qs(parsed.query, keep_blank_values=True)
        if parsed.path != "/events" or set(query) != {"since", "client"} or query["client"] != ["desktop"] \
                or len(query["since"]) != 1 or not query["since"][0].isdigit():
            self.answer(404, {"error": "unknown fixture route"})
            return
        self.server.record("GET", "/events", 200, True)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True
        try:
            for event in self.server.dataset.events():
                self.wfile.write(b"data: " + encoded_json(event) + b"\n\n")
            self.wfile.flush()
            while not self.server.stopping.wait(0.5):
                self.wfile.write(b": fixture heartbeat\n\n")
                self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError, TimeoutError):
            pass

    def do_POST(self):
        if not self.admit():
            return
        lengths = self.headers.get_all("Content-Length", [])
        if len(lengths) != 1 or not lengths[0].isdigit() or not 0 < int(lengths[0]) <= REQUEST_LIMIT:
            self.answer(413, {"error": "bounded Content-Length required"})
            return
        try:
            self.body = json.loads(self.rfile.read(int(lengths[0])), object_pairs_hook=unique_object)
        except (ValueError, TimeoutError):
            self.answer(400, {"error": "invalid JSON"})
            return
        status, value = self.dispatch(self.path, self.body)
        self.answer(status, value)

    def dispatch(self, route, body):
        dataset = self.server.dataset
        owners = (dataset.spec["botId"], dataset.spec["otherBotId"])
        if route == "/api/hello" and exact_body(body, ()):
            return 200, {"version": dataset.spec["marker"], "rev": 3}
        if route == "/api/history" and exact_body(body, ("botId", "beforeSeq", "limit")):
            if body["botId"] in owners and type(body["beforeSeq"]) is int and body["beforeSeq"] > 0 \
                    and type(body["limit"]) is int and 1 <= body["limit"] <= 200:
                return 200, {"entries": [], "hasMore": False}
        if route == "/api/library" and exact_body(body, ("botId",)) and body["botId"] in owners:
            return 200, dataset.catalog() if body["botId"] == owners[0] else {"items": []}
        content = None
        artifact = False
        if route == "/api/readArtifact" and exact_body(body, ("botId", "artifactId", "offset")) \
                and body["botId"] == owners[0] and body["artifactId"] == dataset.artifact["id"]:
            content = dataset.html
            artifact = True
        if route == "/api/readFile" and exact_body(body, ("entryId", "fileId", "offset")):
            target = dataset.files.get(body["fileId"]) if isinstance(body["fileId"], str) else None
            if target and target[0] == body["entryId"]:
                content = target[2]
        if content is not None:
            offset = body["offset"]
            if type(offset) is not int or offset < 0 or offset % CHUNK != 0 \
                    or (offset >= len(content) and not (offset == 0 and len(content) == 0)):
                return 400, {"error": "invalid chunk offset"}
            self.server.stopping.wait(self.server.read_delay_ms / 1000)
            chunk = content[offset:offset + CHUNK]
            fault = "corrupt-artifact" if artifact else "corrupt-file"
            if self.server.fault == fault and chunk:
                chunk = bytes([chunk[0] ^ 1]) + chunk[1:]
            result = {"size": len(content), "data": base64.b64encode(chunk).decode()}
            if artifact:
                result["artifact"] = dataset.artifact
            return 200, result
        known = {"/api/hello", "/api/history", "/api/library", "/api/readArtifact", "/api/readFile"}
        return (400 if route in known else 404), {"error": "fixture route or exact target refused"}


def verify_outputs(run_dir, artifact, bot_file, empty, absent):
    run_dir = Path(run_dir).resolve(strict=True)
    manifest = json.loads((run_dir / "manifest.json").read_text())
    checked = []
    output_dir = run_dir / "out"
    if output_dir.is_symlink() or not output_dir.is_dir():
        raise ValueError("out must remain a real directory in this fixture run")
    for kind, name in [("fixture-artifact.html", artifact),
                       (Dataset().spec["fileName"], bot_file), (Dataset().spec["emptyName"], empty)]:
        if name is None:
            continue
        path = run_dir / "out" / name
        if Path(name).name != name or path.is_symlink() or not path.is_file():
            raise ValueError("verify accepts an ordinary file directly in this run's out directory")
        content = path.read_bytes()
        expected = manifest["expected"][kind]
        if len(content) != expected["size"] or hashlib.sha256(content).hexdigest() != expected["sha256"]:
            raise ValueError(f"full byte/hash mismatch: {name}")
        checked.append(name)
    for name in absent:
        candidate = output_dir / name
        if Path(name).name != name or candidate.exists() or candidate.is_symlink():
            raise ValueError(f"cancelled output exists or invalid name: {name}")
    partials = [path.name for path in (run_dir / "out").iterdir() if path.name.endswith(".partial")]
    if partials:
        raise ValueError(f"unremoved partial files: {partials}")
    return {"verified": checked, "absent": absent, "partials": partials}


def isolated_environment(server, tool_home):
    tool_home = Path(tool_home).resolve(strict=True)
    environment = server.runtime_environment()
    environment.update({"PATH": f"{tool_home}/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                        "LANG": "en_US.UTF-8", "CARGO_NET_OFFLINE": "true", "RUSTUP_AUTO_INSTALL": "0",
                        "RUSTUP_HOME": str(tool_home / ".rustup"),
                        "NSH_RUNTIME": str(tool_home / ".nsh/runtime"),
                        "HTTP_PROXY": "http://127.0.0.1:9", "HTTPS_PROXY": "http://127.0.0.1:9",
                        "ALL_PROXY": "http://127.0.0.1:9", "NO_PROXY": "127.0.0.1,::1"})
    cargo_home = server.run_dir / "home/.cargo"
    cargo_home.mkdir(mode=0o700)
    for child in ("registry", "git"):
        source = tool_home / ".cargo" / child
        if source.is_dir():
            (cargo_home / child).symlink_to(source, target_is_directory=True)
    environment["CARGO_HOME"] = str(cargo_home)
    nsh_home = server.run_dir / "home/.nsh"
    nsh_home.mkdir(mode=0o700)
    for child in ("bin", "runtime"):
        source = tool_home / ".nsh" / child
        if source.is_dir():
            (nsh_home / child).symlink_to(source, target_is_directory=True)
    return environment


def prepare_project(server):
    project = server.run_dir / "project"
    project.mkdir(mode=0o700)
    missing = [name for name in FIXTURE_PROJECT_FILES if not (APP / name).is_file()]
    if missing:
        raise RuntimeError(f"fixture project files are missing: {', '.join(missing)}")
    for name in FIXTURE_PROJECT_FILES:
        shutil.copyfile(APP / name, project / name)
    relative_native_ext = os.path.relpath(NATIVE_EXT, project)
    manifest = json.loads((project / "nsh.json").read_text())
    manifest["dependencies"]["codync-native"]["path"] = relative_native_ext
    (project / "nsh.json").write_text(json.dumps(manifest, indent=2) + "\n")
    lock = json.loads((project / "nsh.lock").read_text())
    for package in lock.get("packages", []):
        if package.get("name") == "codync-native":
            package["path"] = relative_native_ext
    (project / "nsh.lock").write_text(json.dumps(lock, indent=2) + "\n")
    return project


def sandbox_command(server, command, tool_home):
    if sys.platform != "darwin" or not Path("/usr/bin/sandbox-exec").is_file():
        raise RuntimeError("this launcher requires macOS sandbox-exec; no unsandboxed fallback")
    tool_home = Path(tool_home).resolve(strict=True)
    run_dir = server.run_dir.resolve(strict=True)
    repository = ROOT.resolve(strict=True)
    if run_dir.is_relative_to(tool_home) or run_dir.is_relative_to(repository):
        raise RuntimeError("run directory must be outside the real user home and repository")
    denied = [tool_home / "Library/Keychains", Path("/Library/Keychains"),
              Path("/System/Library/Keychains"), tool_home / ".codync/token",
              tool_home / ".codync/nsh-remote", tool_home / ".ssh", tool_home / ".aws",
              tool_home / ".config/gcloud", tool_home / ".cargo/credentials",
              tool_home / ".cargo/credentials.toml"]
    denied = [str(path.resolve(strict=False)) for path in denied]
    profile = server.run_dir / "fixture.sb"
    profile.write_text(
        '(version 1)\n(allow default)\n(deny network*)\n'
        f'(allow network-outbound (remote ip "localhost:{server.server_port}"))\n'
        '(deny mach-lookup (global-name "com.apple.securityd") (global-name "com.apple.securityd.xpc"))\n'
        f'(deny file-write* (subpath {json.dumps(str(tool_home))}))\n'
        f'(deny file-write* (subpath {json.dumps(str(repository))}))\n'
        + "".join(f"(deny file-read* file-write* (subpath {json.dumps(path)}))\n" for path in denied)
    )
    return ["/usr/bin/sandbox-exec", "-f", str(profile), *command]


def attest(path):
    if path is None:
        raise ValueError("OS mode requires an operator-reviewed disposable macOS VM attestation")
    value = json.loads(Path(path).read_text())
    required = ("disposableMacOS", "networkDisconnected", "noProductionCredentials",
                "noSharedFolders", "noSharedClipboard", "noHostBrowserHandoff")
    if any(value.get(field) is not True for field in required) or not isinstance(value.get("evidence"), str) \
            or not value["evidence"].strip():
        raise ValueError("incomplete isolation attestation; it is not proof by itself")
    return value


def require_native_source():
    source = ROOT / "official-electron/host/src/remote/crypto.rs"
    if not source.is_file():
        raise RuntimeError(
            "fixture UI build blocked: required ignored source is absent: "
            "official-electron/host/src/remote/crypto.rs (nshm/src/remote/mod.rs:23); "
            "restore the required local source snapshot, no substitute is synthesized"
        )
    return source


def validate_run_dir(run_dir):
    path = Path(run_dir).absolute()
    if path.exists() or path.is_symlink() or not path.name.startswith("nsh-library-os-fixture-"):
        raise ValueError("run directory must be a new, non-symlink path")
    parent = path.parent.resolve(strict=False)
    candidate = parent / path.name
    home = Path.home().resolve(strict=True)
    repository = ROOT.resolve(strict=True)
    if candidate.is_relative_to(home) or candidate.is_relative_to(repository):
        raise ValueError("run directory must be outside the real user home and repository")
    if candidate.parent != Path(tempfile.gettempdir()).resolve(strict=True):
        raise ValueError("run directory must be a direct child of the system temporary directory")
    return candidate


def cleanup_run(run_dir):
    raw_path = Path(run_dir)
    evidence = Path(tempfile.gettempdir()).resolve(strict=True)
    if raw_path.is_symlink():
        raise ValueError("cleanup refuses symlink run directories")
    path = raw_path.resolve(strict=True)
    if path.parent != evidence or not path.name.startswith("nsh-library-os-fixture-"):
        raise ValueError("cleanup accepts only a direct fixture child of the system temporary directory")
    active_path = path / "active.json"
    if active_path.exists() or active_path.is_symlink():
        raise ValueError("fixture is still active; stop it before cleanup")
    manifest_path = path / "manifest.json"
    if manifest_path.is_symlink() or not manifest_path.is_file():
        raise ValueError("cleanup requires a fixture manifest")
    manifest = json.loads(manifest_path.read_text())
    if manifest.get("marker") != "CODYNC-OS-FIXTURE-v1" or not manifest.get("url", "").startswith("http://127.0.0.1:"):
        raise ValueError("refusing to remove a directory without the fixture marker")
    shutil.rmtree(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("serve", "run"):
        command = commands.add_parser(action)
        command.add_argument("--run-dir", type=Path, required=True)
        command.add_argument("--read-delay-ms", type=int, choices=range(0, 5001), default=0, metavar="0..5000")
        if action == "run":
            command.add_argument("--mode", choices=MODES, default="read")
            command.add_argument("--nsh", type=Path, default=Path.home() / ".local/bin/nsh")
            command.add_argument("--isolation-attestation", type=Path)
        else:
            command.add_argument("--fault", choices=("none", "corrupt-artifact", "corrupt-file"), default="none")
    verify = commands.add_parser("verify")
    verify.add_argument("--run-dir", type=Path, required=True)
    verify.add_argument("--artifact")
    verify.add_argument("--bot-file")
    verify.add_argument("--empty")
    verify.add_argument("--absent", action="append", default=[])
    cleanup = commands.add_parser("cleanup")
    cleanup.add_argument("--run-dir", type=Path, required=True)
    args = parser.parse_args()
    if args.action == "cleanup":
        cleanup_run(args.run_dir)
        print("Fixture evidence removed")
        return 0
    if args.action == "verify":
        print(json.dumps(verify_outputs(args.run_dir, args.artifact, args.bot_file, args.empty, args.absent)))
        return 0
    if args.action == "run":
        require_native_source()
    validate_run_dir(args.run_dir)
    isolation = attest(args.isolation_attestation) if args.action == "run" and args.mode == "os" else None
    fault = args.fault if args.action == "serve" else args.mode if args.mode.startswith("corrupt-") else "none"
    server = FixtureServer(args.run_dir.absolute(), fault, args.read_delay_ms).start()
    print(f"Fixture {server.url}; evidence {server.run_dir}", flush=True)
    child = None
    try:
        project = prepare_project(server)
        if args.action == "serve":
            signal.signal(signal.SIGTERM, lambda _number, _frame: server.stopping.set())
            while not server.stopping.wait(0.5):
                pass
            return 0
        environment = isolated_environment(server, Path.home())
        cli = str(args.nsh.resolve(strict=True))
        if args.mode == "os":
            private_json(server.run_dir / "isolation-attestation.json", isolation)
            command = [cli, "run", "App.tsx", "--target", "macos"]
        elif args.mode == "build":
            command = [cli, "build", "App.tsx"]
        else:
            file = {"read": "Read.test.tsx", "corrupt-artifact": "CorruptArtifact.test.tsx",
                    "corrupt-file": "CorruptFile.test.tsx"}[args.mode]
            command = [cli, "test", file, "--junit", str(server.run_dir / "junit.xml")]
        wrapped = sandbox_command(server, command, Path.home())
        private_json(server.run_dir / "invocation.json", {"command": command, "mode": args.mode,
                     "cwd": str(project), "networkPolicy": "sandbox permits only the fixture's exact loopback port; OS default-app containment is not claimed",
                     "credentialPolicy": "clean environment, temporary token, securityd and known credential paths denied"})
        with (server.run_dir / "nsh.log").open("wb") as output:
            child = subprocess.Popen(wrapped, cwd=project, env=environment, stdout=output, stderr=subprocess.STDOUT)
            try:
                code = child.wait(timeout=None if args.mode == "os" else 600)
            except subprocess.TimeoutExpired:
                child.terminate()
                code = child.wait(timeout=15)
                raise RuntimeError(f"fixture command exceeded 600s ({code})")
        unexpected = [record for record in server.records if record["status"] != 200]
        private_json(server.run_dir / "result.json", {"exitCode": code, "mode": args.mode,
                     "unexpectedRequests": unexpected, "osAcceptance": "manual inspection required" if isolation else "not-run",
                     "hostLaunchAttempted": (server.run_dir / "host-launch-attempted").exists()})
        print(f"NSH exit {code}; unexpected requests {len(unexpected)}; log {server.run_dir / 'nsh.log'}", flush=True)
        return code if code else int(bool(unexpected) or (server.run_dir / "host-launch-attempted").exists())
    finally:
        if child is not None and child.poll() is None:
            child.terminate()
            child.wait(timeout=15)
        server.close()


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, RuntimeError) as error:
        raise SystemExit(str(error))
