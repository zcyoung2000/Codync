#!/usr/bin/env python3
"""Public Runtime, one isolated Host, transparent transport cuts; no UI/model."""
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
import json
import os
from pathlib import Path
import queue
import secrets
import shlex
import signal
import socket
import subprocess
import sys
import threading
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("runtime_host", ROOT / "tools/bot-runtime-host-qa.py")
support = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(support)
ALLOWED = {"hello", "history", "createBot", "deleteBot", "send"}


def close_transport(transport):
    try:
        transport.shutdown(socket.SHUT_RDWR)
    except OSError:
        pass
    transport.close()


class Observer(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, upstream, token, evidence):
        super().__init__(("127.0.0.1", 0), Handler)
        self.upstream = upstream
        self.token = token
        self.evidence = evidence
        self.lock = threading.RLock()
        self.condition = threading.Condition(self.lock)
        self.release_sse = threading.Event()
        self.release_sse.set()
        self.blocked = False
        self.phase = "initial"
        self.streams = {}
        self.counter = 0
        self.records = []

    def record(self, **value):
        with self.condition:
            value.update(phase=self.phase, monotonic=time.monotonic())
            self.records.append(value)
            with (self.evidence / "http-sse.jsonl").open("a") as output:
                output.write(json.dumps(value, ensure_ascii=False).replace(self.token, "[test-token-redacted]") + "\n")
            self.condition.notify_all()

    def cut(self, block=False):
        with self.lock:
            self.release_sse.clear()
            self.blocked = block
            streams = list(self.streams.values())
        if not streams:
            raise RuntimeError("no owned SSE forwarding connection to cut")
        for downstream, upstream in streams:
            close_transport(downstream)
            close_transport(upstream)
        self.record(event="owned_sse_cut", count=len(streams), blocked=block)

    def wait_hello(self, phase):
        with self.condition:
            ready = self.condition.wait_for(lambda: any(
                row.get("event") == "sse_forwarded" and row.get("type") == "hello"
                and row["phase"] == phase for row in self.records), timeout=20)
            if not ready:
                raise RuntimeError(f"no actual forwarded Host hello in {phase}")


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_GET(self):
        self.forward()

    def do_POST(self):
        self.forward()

    def forward(self):
        method = self.path.removeprefix("/api/") if self.path.startswith("/api/") else self.path
        stream = self.command == "GET" and self.path.startswith("/events?")
        if not (stream or self.command == "GET" and self.path == "/health"
                or self.command == "POST" and method in ALLOWED):
            self.server.record(event="unexpected_route", method=method)
            close_transport(self.connection)
            return
        length = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(length) if length else None
        payload = json.loads(body) if body else {}
        marker = payload.get("text") if method == "send" else None
        self.server.record(event="request", method=method, marker=marker)
        if stream and not self.server.release_sse.wait(timeout=20):
            self.server.record(event="held_transport_deadline", method=method)
            close_transport(self.connection)
            return
        with self.server.lock:
            blocked = self.server.blocked
        if blocked:
            self.server.record(event="transport_dropped_before_upstream", method=method, marker=marker)
            close_transport(self.connection)
            return
        connection = http.client.HTTPConnection("127.0.0.1", self.server.upstream, timeout=35)
        upstream_socket = None
        stream_id = None
        try:
            connection.connect()
            upstream_socket = connection.sock
            headers = {"Authorization": self.headers.get("Authorization", ""), "Content-Type": "application/json"}
            connection.request(self.command, self.path, body=body, headers=headers)
            self.server.record(event="forwarded_request", method=method, marker=marker)
            response = connection.getresponse()
            self.send_response_only(response.status)
            self.send_header("Content-Type", response.getheader("Content-Type", "application/json"))
            self.send_header("Connection", "close")
            self.end_headers()
            self.close_connection = True
            self.server.record(event="host_response", method=method, status=response.status)
            if stream and response.status == 200:
                with self.server.lock:
                    self.server.counter += 1
                    stream_id = self.server.counter
                    self.server.streams[stream_id] = (self.connection, upstream_socket)
                while line := response.readline():
                    self.wfile.write(line)
                    self.wfile.flush()
                    if line.startswith(b"data:"):
                        event = json.loads(line[5:])
                        self.server.record(event="sse_forwarded", streamId=stream_id, type=event.get("type"),
                                           payload=event)
            else:
                data = response.read()
                self.wfile.write(data)
                self.wfile.flush()
                self.server.record(event="http_forwarded", method=method, status=response.status,
                                   body=data.decode("utf-8", errors="backslashreplace"))
        except (OSError, http.client.HTTPException) as error:
            self.server.record(event="transport_error", method=method, error=type(error).__name__)
        finally:
            if stream_id is not None:
                with self.server.lock:
                    self.server.streams.pop(stream_id, None)
            connection.close()


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "reconnect_runtime_host",
                             "--message-format=json"], cwd=ROOT, capture_output=True, text=True, timeout=240)
    (evidence / "build.jsonl").write_text(result.stdout)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("probe build failed; Host not started")
    return Path(next(event["executable"] for event in map(json.loads, result.stdout.splitlines())
                     if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "reconnect_runtime_host"
                     and event.get("executable")))


def run_probe(binary, environment, evidence, observer, token_file, token):
    events = queue.Queue()
    errors = (evidence / "runtime.stderr.log").open("w")
    process = subprocess.Popen([str(binary)], env=environment, cwd=ROOT, stdout=subprocess.PIPE,
                               stderr=errors, text=True, start_new_session=True)

    def read():
        with (evidence / "runtime-main.jsonl").open("w") as output:
            for line in process.stdout:
                output.write(line)
                output.flush()
                events.put(json.loads(line))
        events.put(None)

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    deadline = time.monotonic() + 180
    received = []
    try:
        while True:
            event = events.get(timeout=max(0.01, deadline - time.monotonic()))
            if event is None:
                break
            received.append(event)
            kind = event.get("event")
            if kind == "disconnect_ready":
                observer.phase = "transport_cut"
                observer.cut()
                (evidence / "sse-cut").touch()
            elif kind == "transport_offline":
                observer.phase = "invalid_test_token"
                token_file.write_text(secrets.token_hex(32))
                observer.release_sse.set()
            elif kind == "authentication_failed":
                observer.phase = "restored_test_token"
                token_file.write_text(token)
                observer.wait_hello(observer.phase)
                (evidence / "authenticated-reconnected").touch()
            elif kind == "unavailable_ready":
                observer.phase = "host_transport_unavailable"
                observer.cut(block=True)
                (evidence / "transport-blocked").touch()
            elif kind == "unavailable_send_failed":
                observer.phase = "transport_recovered"
                observer.blocked = False
                observer.release_sse.set()
                observer.wait_hello(observer.phase)
                (evidence / "transport-reconnected").touch()
        status = process.wait(timeout=max(0.01, deadline - time.monotonic()))
        if status:
            raise RuntimeError(f"Runtime probe exit {status}; no mutation retried")
        return received, process.pid
    finally:
        if process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait(timeout=5)
        reader.join(timeout=5)
        process.stdout.close()
        errors.close()


def main():
    home, _store = support.fixture.validate_environment(os.environ)
    evidence = home / "reconnect-runtime-evidence"
    evidence.mkdir()
    gates = evidence / "gates"
    gates.mkdir()
    wire = evidence / "acp-wire.jsonl"
    wire.touch()
    token_file = home / "runtime-test-token"
    token_file.touch(mode=0o600)
    run_id = str(uuid.uuid4())
    environment = dict(os.environ, NSH_QA_CONTROLLED="1", NSH_QA_RUNTIME_GATE=str(gates), NSH_QA_WIRE=str(wire))
    environment.pop("CODYNC_TOKEN", None)
    host = support.fixture.IsolatedHost(environment, evidence)
    observer = thread = binary = runtime_environment = None
    state = home / "reconnect-runtime-state.json"
    report = {"success": False, "scope": "public Runtime + one real isolated Host + independent ACP; no UI/model",
              "runId": run_id, "evidence": str(evidence), "isolatedHome": str(home)}
    try:
        binary = build(evidence)
        host.start()
        token, identity = support.instance(host)
        assert identity["version"] == "2.57.2", "unexpected Host version"
        report["hostBefore"] = identity
        token_file.write_text(token)
        observer = Observer(int(environment["CODYNC_PORT"]), token, evidence)
        thread = threading.Thread(target=observer.serve_forever, daemon=True)
        thread.start()
        report["ports"] = {"host": int(environment["CODYNC_PORT"]), "observer": observer.server_address[1]}
        command = shlex.join([sys.executable, str(ROOT / "tools/controlled-chat-qa.py"), "--agent", f"--reconnect-run={run_id}"])
        runtime_environment = dict(environment, CODYNC_TOKEN_FILE=str(token_file),
                                   CODYNC_URL=f"http://127.0.0.1:{observer.server_address[1]}",
                                   CODYNC_PORT=str(observer.server_address[1]), CODYNC_QA_RUN_ID=run_id,
                                   CODYNC_QA_STATE=str(state), CODYNC_QA_AGENT_COMMAND=command,
                                   CODYNC_QA_EVIDENCE=str(evidence))
        events, runtime_pid = run_probe(binary, runtime_environment, evidence, observer, token_file, token)
        report["runtimePid"] = runtime_pid
        complete = next(event for event in events if event.get("event") == "complete")
        report["runtimeResult"] = complete
        records = [json.loads(line) for line in wire.read_text().splitlines()]
        prompts = [record for record in records if record["event"] == "runtime-prompt"]
        assert sorted(record["marker"] for record in prompts) == sorted(complete["markers"])
        for marker in complete["markers"]:
            assert [record["index"] for record in records if record["event"] == "runtime-chunk" and record.get("marker") == marker] == [1, 2]
            assert sum(record["event"] == "runtime-final" and record.get("marker") == marker for record in records) == 1
            assert sum(row.get("event") == "forwarded_request" and row.get("method") == "send"
                       and row.get("marker") == marker for row in observer.records) == 1
        failed = complete["failedMarker"]
        assert sum(row.get("event") == "request" and row.get("marker") == failed for row in observer.records) == 1
        assert not any(row.get("event") == "forwarded_request" and row.get("marker") == failed for row in observer.records)
        assert any(row.get("event") == "host_response" and row.get("status") == 401 for row in observer.records)
        assert not any(row.get("event") in {"unexpected_route", "held_transport_deadline"} for row in observer.records)
        for marker in complete["markers"]:
            updates = [row["payload"]["entry"] for row in observer.records if row.get("event") == "sse_forwarded"
                       and row.get("type") == "entry" and row["payload"]["entry"]["kind"] == "agent"
                       and marker in row["payload"]["entry"]["data"].get("text", "")]
            assert len({entry["id"] for entry in updates}) == 1
            assert len({entry["data"]["text"] for entry in updates if entry["data"].get("final") is False}) >= 2
            assert any(entry["data"].get("final") is True for entry in updates)
        _token, after = support.instance(host, token)
        assert identity == after and host.starts == 1
        report.update(hostAfter=after, hostStarts=host.starts, acpPids=sorted({row["pid"] for row in prompts}),
                      acpCommand=command, acpIdentity="controlled-qa-fixture/1; run-specific command and prompt markers",
                      automaticRecovery="SSE retries and reauthentication; no Runtime refresh/select during either reconnect",
                      manualActions="observer transport cut/restore; isolated client test-token replacement/restoration; final select for history verification",
                      failedSend="one failed Runtime result, one dropped request before upstream, zero Host/ACP delivery; no retry through subsequent exchange/history read",
                      success=True)
    except Exception as error:
        report["failure"] = f"{type(error).__name__}: {error}"
    finally:
        try:
            if observer is not None:
                observer.blocked = False
                observer.release_sse.set()
                token_file.write_text(observer.token)
            support.cleanup(host, observer, binary, runtime_environment, state, evidence, report)
        except Exception as error:
            report.update(success=False, cleanupFailure=str(error))
        finally:
            host.stop()
            if observer is not None:
                with observer.lock:
                    streams = list(observer.streams.values())
                for downstream, upstream in streams:
                    close_transport(downstream)
                    close_transport(upstream)
                observer.shutdown()
                observer.server_close()
            if thread is not None:
                thread.join(timeout=5)
            records = [json.loads(line) for line in wire.read_text().splitlines()]
            pids = sorted({row["pid"] for row in records if row["event"] == "runtime-prompt"})
            terminated = []
            for pid in pids:
                identity = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout
                if str(ROOT / "tools/controlled-chat-qa.py") in identity and f"--reconnect-run={run_id}" in identity:
                    os.kill(pid, signal.SIGTERM)
                    terminated.append(pid)
            remaining = []
            owned_pids = pids + ([report["hostBefore"]["pid"]] if "hostBefore" in report else [])
            if "runtimePid" in report:
                owned_pids.append(report["runtimePid"])
            for pid in owned_pids:
                deadline = time.monotonic() + 5
                while True:
                    identity = subprocess.run(["ps", "-p", str(pid), "-o", "command="],
                                              capture_output=True, text=True, timeout=5).stdout.strip()
                    if not identity:
                        break
                    if time.monotonic() >= deadline:
                        remaining.append({"pid": pid, "command": identity})
                        break
                    threading.Event().wait(0.02)
            listeners = {}
            for name, port in report.get("ports", {}).items():
                result = subprocess.run(["/usr/sbin/lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"],
                                        capture_output=True, text=True, timeout=5)
                listeners[name] = result.stdout.strip()
            report.update(hostStopped=host.process is None, observerStopped=thread is None or not thread.is_alive(),
                          acpResidualPidsTerminated=terminated, residualListeners=listeners, residualOwnedProcesses=remaining)
            if any(listeners.values()) or remaining:
                report.update(success=False, cleanupFailure="owned resource remains; no unrelated PID killed")
            (evidence / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
