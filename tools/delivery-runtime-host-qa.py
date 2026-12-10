#!/usr/bin/env python3
"""Cut owned HTTP responses after real Host acceptance; no synthetic replies/UI/model."""
import http.client
from http.server import BaseHTTPRequestHandler
import importlib.util
import json
import os
from pathlib import Path
import queue
import shlex
import signal
import socket
import subprocess
import sys
import threading
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("reconnect_support", ROOT / "tools/reconnect-runtime-host-qa.py")
support = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(support)
fixture = support.support


def rows(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line.startswith("{")] if path.exists() else []


class Observer(support.Observer):
    def __init__(self, upstream, token, evidence):
        super().__init__(upstream, token, evidence)
        self.RequestHandlerClass = Handler
        self.drop_visible = threading.Event()
        self.pass_entries = threading.Event()
        self.pass_entries.set()


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_GET(self):
        self.forward()

    def do_POST(self):
        self.forward()

    def forward(self):
        method = self.path.removeprefix("/api/")
        stream = self.command == "GET" and self.path.startswith("/events?")
        allowed = stream or self.command == "GET" and self.path == "/health" or self.command == "POST" and method in support.ALLOWED
        if not allowed or (self.path != "/health" and self.headers.get("Authorization") != "Bearer " + self.server.token):
            self.server.record(event="unexpected_route_or_auth", method=method)
            support.close_transport(self.connection)
            return
        length = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(length) if length else None
        payload = json.loads(body) if body else {}
        marker = payload.get("text") if method == "send" else None
        nonce = payload.get("clientNonce") if method == "send" else None
        self.server.record(event="request", method=method, marker=marker, nonce=nonce)
        connection = http.client.HTTPConnection("127.0.0.1", self.server.upstream, timeout=35)
        stream_id = None
        try:
            connection.connect()
            upstream_socket = connection.sock
            connection.request(self.command, self.path, body=body, headers={
                "Authorization": self.headers.get("Authorization", ""), "Content-Type": "application/json"})
            self.server.record(event="forwarded_request", method=method, marker=marker, nonce=nonce)
            response = connection.getresponse()
            if method == "send":
                data = response.read()
                answer = json.loads(data)
                entry = answer.get("entry", {})
                assert response.status == 200 and entry.get("id") and entry.get("botId") == payload.get("botId")
                assert entry.get("data", {}).get("clientNonce") == nonce and nonce
                self.server.record(event="host_accepted", status=response.status, marker=marker, nonce=nonce, entry=entry)
                if self.server.phase == "visible" and not self.server.drop_visible.wait(timeout=25):
                    raise RuntimeError("visible Runtime confirmation barrier expired")
                support.close_transport(self.connection)
                self.server.record(event="http_response_cut", marker=marker, nonce=nonce, entryId=entry["id"], forwardedResponseBytes=0)
                (self.server.evidence / f"dropped-{self.server.phase}").touch()
                return
            self.send_response_only(response.status)
            self.send_header("Content-Type", response.getheader("Content-Type", "application/json"))
            self.send_header("Connection", "close")
            self.end_headers()
            self.close_connection = True
            if stream and response.status == 200:
                with self.server.lock:
                    self.server.counter += 1
                    stream_id = self.server.counter
                    self.server.streams[stream_id] = (self.connection, upstream_socket)
                while line := response.readline():
                    event = json.loads(line[5:]) if line.startswith(b"data:") else None
                    if event is not None:
                        self.server.record(event="sse_received", payload=event)
                    if event is not None and event.get("type") == "entry" and not self.server.pass_entries.wait(timeout=25):
                        raise RuntimeError("entry observation barrier expired")
                    self.wfile.write(line)
                    self.wfile.flush()
                    if event is not None:
                        self.server.record(event="sse_forwarded", type=event.get("type"), payload=event)
            else:
                data = response.read()
                self.server.record(event="http_forwarded", method=method, status=response.status,
                                   body=data.decode("utf-8", errors="backslashreplace"))
                self.wfile.write(data)
                self.wfile.flush()
        except (OSError, http.client.HTTPException, RuntimeError, AssertionError, ValueError) as error:
            self.server.record(event="proxy_error", method=method, error=f"{type(error).__name__}: {error}")
        finally:
            if stream_id is not None:
                with self.server.lock:
                    self.server.streams.pop(stream_id, None)
            connection.close()


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "delivery_runtime_host", "--message-format=json"],
                            cwd=ROOT, capture_output=True, text=True, timeout=180)
    (evidence / "build.jsonl").write_text(result.stdout)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("probe build failed; Host not started")
    return Path(next(event["executable"] for event in map(json.loads, result.stdout.splitlines())
                     if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "delivery_runtime_host" and event.get("executable")))


def probe(binary, environment, evidence, observer, report):
    messages = queue.Queue()
    with (evidence / "runtime-write.stderr.log").open("w") as errors:
        process = subprocess.Popen([str(binary)], env=environment, cwd=ROOT, stdout=subprocess.PIPE,
                                   stderr=errors, text=True, start_new_session=True)
        report["runtimePid"] = process.pid

        def read():
            try:
                with (evidence / "runtime-write.jsonl").open("w") as output:
                    for line in process.stdout:
                        output.write(line)
                        output.flush()
                        messages.put(json.loads(line))
            finally:
                messages.put(None)

        reader = threading.Thread(target=read, daemon=True)
        reader.start()
        deadline = time.monotonic() + 150
        try:
            while True:
                event = messages.get(timeout=max(0.01, deadline - time.monotonic()))
                if event is None:
                    break
                if event["event"] == "case_ready":
                    observer.phase = event["case"]
                    if event["case"] == "held":
                        observer.pass_entries.clear()
                    (evidence / f"ready-{event['case']}").touch()
                elif event["event"] == "ready_drop":
                    observer.drop_visible.set()
                elif event["event"] == "unknown_observed":
                    observer.pass_entries.set()
                    (evidence / "held-released").touch()
            result = process.wait(timeout=max(0.01, deadline - time.monotonic()))
            if result:
                raise RuntimeError(f"probe exit {result}; no mutation retried")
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


def verify(evidence, observer):
    events = rows(evidence / "runtime-write.jsonl")
    wire = rows(evidence / "acp-wire.jsonl")
    complete = next(event for event in events if event["event"] == "complete")
    mappings = complete["identities"]
    assert len(mappings) == 2 and len({item["nonce"] for item in mappings}) == 2
    assert len([event for event in events if event["event"] == "unknown_observed"]) == 1
    for item in mappings:
        marker = item["marker"]
        assert sum(row["event"] == "request" and row.get("method") == "send" and row.get("marker") == marker for row in observer.records) == 1
        accepted = [row for row in observer.records if row["event"] == "host_accepted" and row["marker"] == marker]
        assert len(accepted) == 1 and accepted[0]["entry"]["id"] == item["entryId"] and accepted[0]["nonce"] == item["nonce"]
        assert sum(row["event"] == "http_response_cut" and row["marker"] == marker and row["forwardedResponseBytes"] == 0 for row in observer.records) == 1
        assert sum(row["event"] == "runtime-prompt" and row.get("marker") == marker for row in wire) == 1
        assert [row["index"] for row in wire if row["event"] == "runtime-chunk" and row.get("marker") == marker] == [1, 2]
        assert sum(row["event"] == "runtime-final" and row.get("marker") == marker for row in wire) == 1
        assert any(row["id"] == item["entryId"] and row["nonce"] == item["nonce"] and row["text"] == marker for row in complete["transcript"])
    assert not any(row["event"] in {"proxy_error", "unexpected_route_or_auth"} for row in observer.records)
    assert len({entry["id"] for entry in complete["transcript"]}) == 4
    assert all(left["seq"] < right["seq"] for left, right in zip(complete["transcript"], complete["transcript"][1:]))
    return complete


def main():
    home, _store = fixture.fixture.validate_environment(os.environ)
    evidence = home / "delivery-runtime-evidence"
    evidence.mkdir()
    (evidence / "gates").mkdir()
    wire = evidence / "acp-wire.jsonl"
    wire.touch()
    run_id = str(uuid.uuid4())
    environment = dict(os.environ, NSH_QA_CONTROLLED="1", NSH_QA_RUNTIME_GATE=str(evidence / "gates"), NSH_QA_WIRE=str(wire))
    environment.pop("CODYNC_TOKEN", None)
    host = fixture.fixture.IsolatedHost(environment, evidence)
    observer = thread = binary = runtime_environment = None
    state = home / "delivery-state.json"
    report = {"success": False, "runId": run_id, "scope": "public Runtime + real isolated Host + independent ACP; owned HTTP response cuts", "evidence": str(evidence)}
    try:
        binary = build(evidence)
        host.start()
        token, identity = fixture.instance(host)
        assert identity["version"] == "2.57.2"
        report["hostIdentity"] = identity
        observer = Observer(int(environment["CODYNC_PORT"]), token, evidence)
        thread = threading.Thread(target=observer.serve_forever, daemon=True)
        thread.start()
        report["ports"] = {"host": int(environment["CODYNC_PORT"]), "observer": observer.server_address[1]}
        command = shlex.join([sys.executable, str(ROOT / "tools/controlled-chat-qa.py"), "--agent", f"--delivery-run={run_id}"])
        runtime_environment = dict(environment, CODYNC_TOKEN_FILE=str(host.store / "token"), CODYNC_URL=f"http://127.0.0.1:{observer.server_address[1]}",
                                   CODYNC_PORT=str(observer.server_address[1]), CODYNC_QA_RUN_ID=run_id, CODYNC_QA_STATE=str(state),
                                   CODYNC_QA_AGENT_COMMAND=command, CODYNC_QA_EVIDENCE=str(evidence))
        probe(binary, runtime_environment, evidence, observer, report)
        report["result"] = verify(evidence, observer)
        report.update(success=True, hostStarts=host.starts, acpIdentity="controlled-qa-fixture/1", automaticResends=0)
    except Exception as error:
        report["failure"] = f"{type(error).__name__}: {error}"
    finally:
        try:
            if observer is not None:
                observer.pass_entries.set()
                observer.drop_visible.set()
            fixture.cleanup(host, observer, binary, runtime_environment, state, evidence, report)
        except Exception as error:
            report.update(success=False, cleanupFailure=str(error))
        finally:
            host.stop()
            if observer is not None:
                with observer.lock:
                    streams = list(observer.streams.values())
                for downstream, upstream in streams:
                    support.close_transport(downstream)
                    support.close_transport(upstream)
                observer.shutdown()
                observer.server_close()
            if thread is not None:
                thread.join(timeout=5)
            pids = sorted({row["pid"] for row in rows(wire) if row["event"] == "runtime-prompt"})
            report["acpPids"] = pids
            remaining = []
            for pid in pids:
                owned = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout
                if str(ROOT / "tools/controlled-chat-qa.py") in owned and f"--delivery-run={run_id}" in owned:
                    os.kill(pid, signal.SIGTERM)
            for pid in pids + [report[key] for key in ["runtimePid"] if key in report] + ([report["hostIdentity"]["pid"]] if "hostIdentity" in report else []):
                deadline = time.monotonic() + 5
                while subprocess.run(["ps", "-p", str(pid), "-o", "pid="], capture_output=True, text=True, timeout=5).stdout.strip():
                    if time.monotonic() >= deadline:
                        remaining.append(pid)
                        break
                    threading.Event().wait(0.02)
            listeners = {}
            for name, port in report.get("ports", {}).items():
                listeners[name] = subprocess.run(["/usr/sbin/lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"], capture_output=True, text=True, timeout=5).stdout.strip()
            report.update(hostStopped=host.process is None, observerStopped=thread is None or not thread.is_alive(), residualPids=remaining, residualListeners=listeners)
            if remaining or any(listeners.values()):
                report.update(success=False, cleanupFailure="owned resources remain")
            (evidence / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
