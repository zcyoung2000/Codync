#!/usr/bin/env python3
"""Bounded real Runtime/Host Bot data acceptance, without UI or model requests.

Run through this worktree's isolated-nsh.py. All mutations use the Rust example's
public Runtime entry; the HTTP observer preserves exact failed response bodies.
"""
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import threading
import uuid

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("bot_persistence", ROOT / "tools/bot-persistence-qa.py")
fixture = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(fixture)
ALLOWED = {"hello", "history", "createBot", "updateBot", "deleteBot"}


class Observer(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, port, token, trace, allowed=None, event_hook=None):
        super().__init__(("127.0.0.1", 0), Handler)
        self.upstream_port = port
        self.token = token
        self.trace = trace
        self.phase = "not_started"
        self.lock = threading.Lock()
        self.allowed = ALLOWED if allowed is None else allowed
        self.event_hook = event_hook

    def record(self, value):
        value["phase"] = self.phase
        with self.lock:
            with self.trace.open("a") as output:
                output.write(json.dumps(value, ensure_ascii=False).replace(self.token, "[test-token-redacted]") + "\n")


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_GET(self):
        self.forward()

    def do_POST(self):
        self.forward()

    def forward(self):
        method = self.path.removeprefix("/api/") if self.path.startswith("/api/") else None
        allowed = method in self.server.allowed if self.command == "POST" else self.path == "/health" or self.path.startswith("/events?")
        authenticated = self.headers.get("Authorization") == "Bearer " + self.server.token
        if not allowed or (self.path != "/health" and not authenticated):
            self.send_error(403, "fixture observer rejected unexpected route/auth")
            return
        connection = http.client.HTTPConnection("127.0.0.1", self.server.upstream_port, timeout=25)
        try:
            length = int(self.headers.get("Content-Length", "0"))
            body = self.rfile.read(length) if length else None
            connection.request(self.command, self.path, body=body, headers={
                "Authorization": "Bearer " + self.server.token,
                "Content-Type": "application/json",
            })
            response = connection.getresponse()
            self.send_response(response.status)
            self.send_header("Content-Type", response.getheader("Content-Type", "application/json"))
            self.send_header("Connection", "close")
            self.end_headers()
            if self.path.startswith("/events?") and response.status == 200:
                while line := response.readline():
                    if self.server.event_hook is not None and line.startswith(b"data:"):
                        self.server.event_hook(json.loads(line[5:]))
                    self.wfile.write(line)
                    self.wfile.flush()
            else:
                data = response.read()
                record = {"method": method or self.path, "status": response.status}
                try:
                    answer = json.loads(data)
                except (ValueError, UnicodeDecodeError):
                    answer = None
                if response.status >= 400 or answer is None or (isinstance(answer, dict) and answer.get("error")):
                    record["body"] = data.decode("utf-8", errors="backslashreplace")
                self.server.record(record)
                self.wfile.write(data)
        except (OSError, http.client.HTTPException) as error:
            self.server.record({"method": method or self.path, "transportError": type(error).__name__})
        finally:
            connection.close()


def probe(binary, phase, environment, evidence):
    with (evidence / f"runtime-{phase}.jsonl").open("w") as output, (evidence / f"runtime-{phase}.stderr.log").open("w") as errors:
        process = subprocess.Popen([str(binary), phase], env=environment, cwd=ROOT,
                                   stdout=output, stderr=errors, start_new_session=True)
        try:
            status = process.wait(timeout=100)
            if status:
                raise RuntimeError(f"Runtime phase {phase} failed with exit {status}; no mutation retried")
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait(timeout=5)


def instance(host, token=None):
    if host.process is None or host.process.poll() is not None:
        raise RuntimeError("fixture Host PID not alive")
    owner = subprocess.run(["/usr/sbin/lsof", "-nP", "-a", "-p", str(host.process.pid),
                            f"-iTCP:{host.environment['CODYNC_PORT']}", "-sTCP:LISTEN", "-t"],
                           capture_output=True, text=True, timeout=5, check=True).stdout.strip()
    if owner != str(host.process.pid):
        raise RuntimeError("dedicated listener is not owned by the fixture Host PID")
    token_path = host.store / "token"
    actual = token_path.read_text().strip()
    if not re.fullmatch(r"[0-9a-f]{64}", actual) or token_path.stat().st_mode & 0o777 != 0o600:
        raise RuntimeError("fresh isolated Host must generate a private random test token")
    if token is not None and actual != token:
        raise RuntimeError("test token identity changed after restart")
    identity = host.api("hello", {})
    result = {key: identity[key] for key in ("version", "hostId", "computerId")}
    if not all(isinstance(value, str) and value for value in result.values()):
        raise RuntimeError("Host instance identity missing")
    return actual, dict(result, pid=host.process.pid)


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "bot_persistence_runtime", "--message-format=json"],
                            cwd=ROOT, capture_output=True, text=True, timeout=180)
    (evidence / "build.jsonl").write_text(result.stdout)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("Runtime probe build failed; no Host started")
    artifacts = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
    return Path(next(entry["executable"] for entry in artifacts if entry.get("reason") == "compiler-artifact"
                     and entry.get("target", {}).get("name") == "bot_persistence_runtime" and entry.get("executable")))


def cleanup(host, observer, binary, environment, state, evidence, report):
    saved = json.loads(state.read_text()) if state.exists() else {}
    events = [json.loads(line) for path in evidence.glob("runtime-*.jsonl")
              for line in path.read_text().splitlines() if line.startswith("{")]
    delete_submitted = any(event.get("stage") == "delete" and event.get("event") == "submitted" for event in events)
    if saved.get("deleted"):
        report["cleanup"] = "tracked delete acknowledged and SSE absence verified"
    elif delete_submitted:
        report["cleanup"] = "delete already submitted; no blind retry; isolated data preserved"
        report["success"] = False
    elif saved.get("botId") and environment is not None and binary is not None and host.process is not None and host.process.poll() is None:
        observer.phase = "cleanup"
        probe(binary, "cleanup", environment, evidence)
        report["cleanup"] = "confirmed fixture Bot deleted through tracked Runtime"
    else:
        report["cleanup"] = "no confirmed Bot identity; isolated data preserved, no guessed deletion"


def main():
    home, _store = fixture.validate_environment(os.environ)
    evidence = home / "runtime-host-evidence"
    evidence.mkdir()
    host = fixture.IsolatedHost(os.environ, evidence)
    observer = None
    thread = None
    environment = None
    binary = None
    report = {"success": False, "scope": "real public Runtime + isolated Host, no native UI/visual/model", "evidence": str(evidence),
              "permissionPersistence": "unconfirmed; not requested or accepted by this run"}
    state = home / "runtime-bot-state.json"
    try:
        binary = build(evidence)
        host.start()
        token, before = instance(host)
        report["beforeRestart"] = before
        observer = Observer(int(os.environ["CODYNC_PORT"]), token, evidence / "http-observer.jsonl")
        thread = threading.Thread(target=observer.serve_forever, daemon=True)
        thread.start()
        port = observer.server_address[1]
        environment = dict(os.environ, CODYNC_TOKEN=token, CODYNC_TOKEN_FILE=str(host.store / "token"),
                           CODYNC_PORT=str(port), CODYNC_URL=f"http://127.0.0.1:{port}",
                           CODYNC_QA_RUN_ID=str(uuid.uuid4()), CODYNC_QA_STATE=str(state))
        observer.phase = "write"
        probe(binary, "write", environment, evidence)
        report["write"] = "passed"
        host.stop()
        host.start()
        _token, after = instance(host, token)
        for key in ("version", "hostId", "computerId"):
            if before[key] != after[key]:
                raise RuntimeError(f"Host restart changed {key}")
        if before["pid"] == after["pid"]:
            raise RuntimeError("Host PID did not change across restart")
        report["afterRestart"] = after
        observer.phase = "read-delete"
        probe(binary, "read-delete", environment, evidence)
        report["restartReadbackAndDelete"] = "passed"
        report["success"] = True
    except Exception as error:
        report["failure"] = str(error)
    finally:
        try:
            cleanup(host, observer, binary, environment, state, evidence, report)
        except Exception as error:
            report.update(success=False, cleanupFailure=str(error))
        finally:
            try:
                host.stop()
            except Exception as error:
                report.update(success=False, hostStopFailure=str(error))
            finally:
                if observer is not None:
                    observer.shutdown()
                    observer.server_close()
                if thread is not None:
                    thread.join(timeout=5)
                report["hostStopped"] = host.process is None
                report["observerStopped"] = thread is None or not thread.is_alive()
        (evidence / "report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(json.dumps(report, indent=2, ensure_ascii=False))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
