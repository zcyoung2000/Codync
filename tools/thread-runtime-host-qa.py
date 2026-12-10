#!/usr/bin/env python3
"""One-to-one thread isolation via public Runtime, isolated Host and existing ACP."""
import fcntl
import http.client
import importlib.util
import json
import os
from pathlib import Path
import re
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
ALLOWED = {"hello", "history", "createBot", "deleteBot", "startThread", "threadEntries", "olderThreads", "send"}
MARKER = r"NSH_RUNTIME_REPLY_[a-f0-9-]{36}"


def agent():
    evidence = Path(os.environ["CODYNC_QA_EVIDENCE"]).resolve()
    if not evidence.is_relative_to(ROOT / ".nsh/validation-native") or os.environ.get("NSH_QA_CONTROLLED") != "1":
        raise RuntimeError("ACP recorder requires explicit isolated evidence")
    child = subprocess.Popen([sys.executable, str(ROOT / "tools/controlled-chat-qa.py"), "--agent",
                              "--thread-child=" + os.environ["CODYNC_QA_RUN_ID"]],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    requests = {}
    lock = threading.Lock()

    def record(direction, message):
        with lock:
            method = message.get("method")
            ident = message.get("id")
            if direction == "host_to_agent" and ident is not None:
                requests[ident] = method
            params = message.get("params", {})
            result = message.get("result", {})
            text = "\n".join(part.get("text", "") for part in params.get("prompt", []) if part.get("type") == "text")
            row = {"direction": direction, "wrapperPid": os.getpid(), "agentPid": child.pid,
                   "method": method or requests.get(ident), "requestId": ident,
                   "sessionId": params.get("sessionId", result.get("sessionId")),
                   "markers": re.findall(MARKER, text),
                   "userEntryIds": re.findall(r"\[Codync: message ([a-f0-9-]{36})\]", text)}
            if "agentInfo" in result:
                row["agentInfo"] = result["agentInfo"]
            if "stopReason" in result:
                row["stopReason"] = result["stopReason"]
            if "error" in message:
                row["errorCode"] = message["error"].get("code")
            update = params.get("update", {})
            if update.get("sessionUpdate") == "agent_message_chunk":
                row["chunk"] = update.get("content", {}).get("text")
            with (evidence / "acp-protocol.jsonl").open("a") as output:
                fcntl.flock(output, fcntl.LOCK_EX)
                output.write(json.dumps(row, ensure_ascii=False) + "\n")
                output.flush()
                fcntl.flock(output, fcntl.LOCK_UN)

    def read():
        for raw in child.stdout:
            record("agent_to_host", json.loads(raw))
            sys.stdout.buffer.write(raw)
            sys.stdout.buffer.flush()

    def terminate(_signum, _frame):
        raise SystemExit(0)

    signal.signal(signal.SIGTERM, terminate)
    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    try:
        for raw in sys.stdin.buffer:
            record("host_to_agent", json.loads(raw))
            child.stdin.write(raw)
            child.stdin.flush()
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(timeout=5)
        reader.join(timeout=5)
        child.stdin.close()
        child.stdout.close()


class Observer(support.Observer):
    def __init__(self, port, token, evidence, gates):
        super().__init__(port, token, evidence / "http.jsonl", allowed=ALLOWED)
        self.RequestHandlerClass = Handler
        self.evidence = evidence
        self.gates = gates

    def event(self, event):
        self.record({"event": "sse", "payload": event})
        entry = event.get("entry", {})
        text = entry.get("data", {}).get("text", "")
        if entry.get("kind") == "agent" and entry.get("data", {}).get("final") is False:
            for marker, index in re.findall(f"({MARKER})_CHUNK([12])", text):
                (self.gates / f"{marker}-{index}").touch()


class Handler(support.Handler):
    def forward(self):
        method = self.path.removeprefix("/api/") if self.path.startswith("/api/") else self.path
        stream = self.command == "GET" and self.path.startswith("/events?")
        valid = (stream or self.command == "GET" and self.path == "/health"
                 or self.command == "POST" and method in ALLOWED)
        if not valid or (self.path != "/health" and self.headers.get("Authorization") != "Bearer " + self.server.token):
            self.server.record({"event": "unexpected_route_or_auth", "method": method})
            self.connection.close()
            return
        length = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(length) if length else None
        self.server.record({"event": "request", "method": method, "body": json.loads(body) if body else None})
        connection = http.client.HTTPConnection("127.0.0.1", self.server.upstream_port, timeout=35)
        try:
            connection.request(self.command, self.path, body=body, headers={
                "Authorization": self.headers.get("Authorization", ""), "Content-Type": "application/json"})
            response = connection.getresponse()
            self.send_response_only(response.status)
            self.send_header("Content-Type", response.getheader("Content-Type", "application/json"))
            self.send_header("Connection", "close")
            self.end_headers()
            self.close_connection = True
            if stream and response.status == 200:
                while line := response.readline():
                    self.wfile.write(line)
                    self.wfile.flush()
                    if line.startswith(b"data:"):
                        self.server.event(json.loads(line[5:]))
            else:
                data = response.read()
                self.wfile.write(data)
                self.wfile.flush()
                self.server.record({"event": "response", "method": method, "status": response.status,
                                    "body": json.loads(data) if data else None})
        except (OSError, http.client.HTTPException) as error:
            self.server.record({"event": "transport_error", "method": method, "error": type(error).__name__})
        finally:
            connection.close()


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "thread_runtime_host", "--message-format=json"],
                            cwd=ROOT, capture_output=True, text=True, timeout=240)
    (evidence / "build.jsonl").write_text(result.stdout)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("probe build failed; Host not started")
    return Path(next(event["executable"] for event in map(json.loads, result.stdout.splitlines())
                     if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "thread_runtime_host"
                     and event.get("executable")))


def rows(filename):
    return [json.loads(line) for line in filename.read_text().splitlines()] if filename.exists() else []


def main():
    home, _store = support.fixture.validate_environment(os.environ)
    evidence = home / "thread-runtime-evidence"
    evidence.mkdir()
    gates = evidence / "gates"
    gates.mkdir()
    wire = evidence / "acp-wire.jsonl"
    wire.touch()
    run_id = str(uuid.uuid4())
    environment = {key: value for key, value in os.environ.items() if not key.startswith("NSH_QA_")}
    environment.update(NSH_QA_CONTROLLED="1", NSH_QA_RUNTIME_GATE=str(gates), NSH_QA_WIRE=str(wire),
                       CODYNC_QA_RUN_ID=run_id, CODYNC_QA_EVIDENCE=str(evidence))
    host = support.fixture.IsolatedHost(environment, evidence)
    observer = thread = binary = runtime_environment = None
    state = home / "thread-runtime-state.json"
    report = {"success": False, "scope": "public thread Runtime + real isolated Host + existing deterministic ACP; no UI/model",
              "runId": run_id, "evidence": str(evidence), "isolatedHome": str(home)}
    try:
        binary = build(evidence)
        host.start()
        token, before = support.instance(host)
        assert before["version"] == "2.57.2"
        report["hostBefore"] = before
        observer = Observer(int(environment["CODYNC_PORT"]), token, evidence, gates)
        thread = threading.Thread(target=observer.serve_forever, daemon=True)
        thread.start()
        report["ports"] = {"host": int(environment["CODYNC_PORT"]), "observer": observer.server_address[1]}
        command = shlex.join([sys.executable, str(ROOT / "tools/thread-runtime-host-qa.py"), "--agent", f"--thread-run={run_id}"])
        runtime_environment = dict(environment, CODYNC_TOKEN=token, CODYNC_TOKEN_FILE=str(host.store / "token"),
                                   CODYNC_URL=f"http://127.0.0.1:{observer.server_address[1]}",
                                   CODYNC_PORT=str(observer.server_address[1]), CODYNC_QA_STATE=str(state),
                                   CODYNC_QA_AGENT_COMMAND=command)
        observer.phase = "write"
        support.probe(binary, "write", runtime_environment, evidence)
        observer.phase = "restore-delete"
        support.probe(binary, "restore-delete", runtime_environment, evidence)
        saved = json.loads(state.read_text())
        protocol = rows(evidence / "acp-protocol.jsonl")
        wire_rows = rows(wire)
        http = rows(evidence / "http.jsonl")
        prompts = [row for row in protocol if row["direction"] == "host_to_agent" and row["method"] == "session/prompt"]
        markers = [marker for entry in saved["threads"] for marker in entry["markers"]]
        assert len(prompts) == 4
        for marker in markers:
            matching = [row for row in prompts if row["markers"] and row["markers"][-1] == marker]
            assert len(matching) == 1, f"prompt count for {marker}"
            prompt = matching[0]
            assert any(row["direction"] == "agent_to_host" and row["method"] == "session/prompt"
                       and row["wrapperPid"] == prompt["wrapperPid"] and row["requestId"] == prompt["requestId"]
                       and row.get("stopReason") == "end_turn" for row in protocol)
            assert [row["index"] for row in wire_rows if row["event"] == "runtime-chunk" and row.get("marker") == marker] == [1, 2]
        assert sum(row["event"] == "runtime-final" for row in wire_rows) == 4
        assert any(row.get("agentInfo", {}).get("name") == "controlled-qa-fixture" for row in protocol)
        assert not any(row.get("errorCode") for row in protocol)
        assert not any(row["event"] == "unexpected_route_or_auth" for row in http)
        assert all(row["status"] == 200 for row in http if row["event"] == "response")
        assert sum(row["event"] == "request" and row["method"] == "startThread" for row in http) == 2
        assert sum(row["event"] == "request" and row["method"] == "send" for row in http) == 2
        assert saved["restored"] and saved["deleted"]
        runtime_pids = [row["runtimePid"] for filename in ("runtime-write.jsonl", "runtime-restore-delete.jsonl")
                        for row in rows(evidence / filename) if row.get("event") == "connected"]
        assert len(set(runtime_pids)) == 2
        _token, after = support.instance(host, token)
        assert before == after and host.starts == 1
        mappings = []
        for entry in saved["threads"]:
            histories = [row["body"]["entries"] for row in http if row["event"] == "response"
                         and row["method"] == "threadEntries"
                         and row["body"].get("thread", {}).get("id") == entry["selection"]["threadId"]]
            turns = []
            for marker in entry["markers"]:
                user = next(row for row in histories[-1] if row["kind"] == "user" and row["data"].get("text") == marker)
                final = next(row for row in histories[-1] if row["kind"] == "agent" and row["data"].get("final") is True
                             and row["data"].get("text") == f"{marker}_CHUNK1 {marker}_CHUNK2 ")
                prompt = next(row for row in prompts if row["markers"] and row["markers"][-1] == marker)
                assert isinstance(user["turn"], int) and user["turn"] == final["turn"]
                assert prompt["userEntryIds"][-1] == user["id"]
                turns.append({"marker": marker, "hostTurn": user["turn"], "userEntryId": user["id"],
                              "agentEntryId": final["id"], "wrapperPid": prompt["wrapperPid"],
                              "agentPid": prompt["agentPid"], "acpSessionId": prompt["sessionId"],
                              "acpPromptRequestId": prompt["requestId"]})
            assert len({turn["hostTurn"] for turn in turns}) == 2
            mappings.append({"label": entry["label"], "selection": entry["selection"], "transcript": entry["transcript"],
                             "turns": turns,
                             "acpPrompts": [row for row in prompts if row["markers"] and row["markers"][-1] in entry["markers"]]})
        report.update(success=True, hostAfter=after, hostStarts=host.starts, runtimePids=runtime_pids,
                      botId=saved["botId"], threadMappings=mappings, acpCommand=command,
                      wrapperPids=sorted({row["wrapperPid"] for row in protocol}),
                      acpPids=sorted({row["agentPid"] for row in protocol}),
                      threadSwitches=3, newRuntimeRestores=2, threadSends=2, acpTurns=4,
                      sessionBoundary="session IDs are recorded with process identity; no global thread/session equivalence assumed")
    except Exception as error:
        report["failure"] = f"{type(error).__name__}: {error}"
    finally:
        try:
            support.cleanup(host, observer, binary, runtime_environment, state, evidence, report)
        except Exception as error:
            report.update(success=False, cleanupFailure=str(error))
        finally:
            host.stop()
            if observer is not None:
                observer.shutdown()
                observer.server_close()
            if thread is not None:
                thread.join(timeout=5)
            protocol = rows(evidence / "acp-protocol.jsonl")
            wrapper_pids = {row["wrapperPid"] for row in protocol}
            agent_pids = {row["agentPid"] for row in protocol}
            terminated = []
            for pid in wrapper_pids | agent_pids:
                identity = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout
                own_wrapper = str(ROOT / "tools/thread-runtime-host-qa.py") in identity and f"--thread-run={run_id}" in identity
                own_agent = str(ROOT / "tools/controlled-chat-qa.py") in identity and f"--thread-child={run_id}" in identity
                if own_wrapper or own_agent:
                    os.kill(pid, signal.SIGTERM)
                    terminated.append(pid)
            owned_pids = wrapper_pids | agent_pids | set(report.get("runtimePids", []))
            if "hostBefore" in report:
                owned_pids.add(report["hostBefore"]["pid"])
            remaining = []
            for pid in sorted(owned_pids):
                deadline = time.monotonic() + 5
                while True:
                    identity = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout.strip()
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
                          residualOwnedProcesses=remaining, residualListeners=listeners, residualOwnPidsTerminated=terminated)
            if remaining or any(listeners.values()):
                report.update(success=False, cleanupFailure="own resource remains; no unrelated PID killed")
            (evidence / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    if "--agent" in sys.argv:
        agent()
    else:
        main()
