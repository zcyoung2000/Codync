#!/usr/bin/env python3
"""Bounded public Runtime startup fixture; never opens UI or a real Host.

Only CODYNC_URL/PORT differ from a minimal desktop environment so the test never
contacts the user's default port. Token discovery uses the unmodified HOME rule.
"""
import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import secrets
import signal
import socket
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parents[1]


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, port, token):
        super().__init__(("127.0.0.1", port), Handler)
        self.token = token
        self.finished = threading.Event()
        self.observed = []


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def answer(self, status, value):
        data = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/health":
            self.answer(200, {"version": "desktop-startup-fixture"})
            return
        valid = self.headers.get("Authorization") == "Bearer " + self.server.token
        self.server.observed.append({"path": self.path.split("?")[0], "authenticated": valid})
        if not valid:
            self.answer(401, {"error": "fixture unauthorized"})
        elif self.path.startswith("/events?"):
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            self.wfile.write(b'data: {"type":"hello","rev":0,"catchUp":0}\n\n')
            self.wfile.flush()
            self.server.finished.wait(12)
        else:
            self.answer(404, {"error": "unexpected route"})

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", "0")))
        valid = self.headers.get("Authorization") == "Bearer " + self.server.token
        self.server.observed.append({"path": self.path, "authenticated": valid})
        self.answer(200 if valid and self.path == "/api/hello" else 401,
                    {"version": "desktop-startup-fixture"} if valid else {"error": "fixture unauthorized"})


def serve(port):
    home = Path(os.environ["HOME"])
    token = (home / ".codync/token").read_text().strip()
    server = Server(port, token)
    (home / "host-launched.json").write_text(json.dumps({"pid": os.getpid(), "port": port, "argv": sys.argv[1:]}))
    server.timeout = 0.2
    deadline = time.monotonic() + 20
    try:
        while time.monotonic() < deadline:
            server.handle_request()
    finally:
        server.finished.set()
        server.server_close()


def terminate(process):
    if process.poll() is None:
        os.killpg(process.pid, signal.SIGTERM)
        try:
            process.wait(3)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait(3)


def main(cases):
    isolated = Path(os.environ["HOME"]).resolve()
    assert isolated.is_relative_to(ROOT / ".nsh/validation-native")
    evidence = isolated / "desktop-startup-evidence"
    evidence.mkdir()
    build = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "desktop_startup", "--message-format=json"],
                           cwd=ROOT, capture_output=True, text=True, timeout=180)
    (evidence / "build.log").write_text(build.stderr)
    assert build.returncode == 0, "probe build failed"
    binary = next(event["executable"] for event in map(json.loads, build.stdout.splitlines())
                  if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "desktop_startup" and event.get("executable"))
    report = {"scope": "isolated public Runtime startup with loopback fixture; not Finder GUI or real Host", "success": True,
              "safetyOverrides": ["CODYNC_URL", "CODYNC_PORT"], "cases": [],
              "runtimeSourceSha256": hashlib.sha256((ROOT / "nshm/src/lib.rs").read_bytes()).hexdigest()}
    for case in cases:
        home = isolated / case
        (home / ".codync").mkdir(parents=True)
        token = secrets.token_hex(32)
        token_file = home / ("recovery-token" if case == "recover" else ".codync/token")
        token_file.write_text("wrong-test-token" if case == "unauthorized" else token)
        token_file.chmod(0o600)
        server = worker = process = None
        result = {"case": case, "passed": False}
        try:
            if case in ("launch", "unavailable"):
                with socket.socket() as reservation:
                    reservation.bind(("127.0.0.1", 0))
                    port = reservation.getsockname()[1]
            else:
                server = Server(0, token)
                port = server.server_address[1]
                worker = threading.Thread(target=server.serve_forever)
                worker.start()
            if case == "launch":
                executable = home / ".local/bin/codync-host"
                executable.parent.mkdir(parents=True)
                executable.write_text(f"#!{sys.executable}\nimport runpy\nrunpy.run_path({str(Path(__file__).resolve())!r}, run_name='__main__')\n")
                executable.chmod(0o700)
            environment = {"HOME": str(home), "PATH": "/usr/bin:/bin:/usr/sbin:/sbin",
                           "CODYNC_URL": f"http://127.0.0.1:{port}", "CODYNC_PORT": str(port)}
            process = subprocess.Popen([binary, case], env=environment, cwd=home, text=True,
                                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
            stdout, stderr = process.communicate(timeout=15)
            assert token not in stdout + stderr
            (evidence / f"{case}.stdout.jsonl").write_text(stdout)
            (evidence / f"{case}.stderr.log").write_text(stderr)
            result.update(exit=process.returncode, port=port, passed=process.returncode == 0,
                          requests=[] if server is None else server.observed)
            marker = home / "host-launched.json"
            if marker.exists():
                child = json.loads(marker.read_text())
                assert child["argv"] == ["serve", "--port", str(port), "--bind", "127.0.0.1"]
                try:
                    os.kill(child["pid"], 0)
                    raise AssertionError("fixture child remained alive")
                except ProcessLookupError:
                    result["childExited"] = True
                result["fixtureChild"] = child
        except Exception as error:
            result["failure"] = f"{type(error).__name__}: {error}"
        finally:
            if process is not None:
                terminate(process)
            if server is not None:
                server.finished.set()
                server.shutdown()
                server.server_close()
                worker.join(3)
                assert not worker.is_alive()
            marker = home / "host-launched.json"
            if marker.exists():
                child = json.loads(marker.read_text())
                try:
                    os.kill(child["pid"], signal.SIGTERM)
                except ProcessLookupError:
                    pass
            with socket.socket() as check:
                check.settimeout(0.2)
                result["portClosed"] = check.connect_ex(("127.0.0.1", port)) != 0
            if not result["portClosed"]:
                result.update(passed=False, failure="fixture listener remained open")
            report["cases"].append(result)
            report["success"] &= result["passed"]
    (evidence / "acceptance.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({"evidence": str(evidence), **report}, indent=2))
    return 0 if report["success"] else 1


if __name__ == "__main__":
    if sys.argv[1:2] == ["serve"]:
        serve(int(sys.argv[sys.argv.index("--port") + 1]))
    else:
        parser = argparse.ArgumentParser()
        parser.add_argument("--case", choices=["launch", "read", "recover", "unauthorized", "unavailable"], action="append")
        arguments = parser.parse_args()
        raise SystemExit(main(arguments.case or ["launch", "read", "recover", "unauthorized", "unavailable"]))
