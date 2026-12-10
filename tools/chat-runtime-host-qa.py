#!/usr/bin/env python3
"""Real Runtime/Host/independent deterministic ACP acceptance; no native UI/model."""
import importlib.util
import json
import os
from pathlib import Path
import shlex
import signal
import subprocess
import sys
import threading
import uuid

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("runtime_host", ROOT / "tools/bot-runtime-host-qa.py")
support = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(support)


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "chat_runtime_host", "--message-format=json"],
                            cwd=ROOT, capture_output=True, text=True, timeout=180)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("probe build failed; Host not started")
    return Path(next(event["executable"] for event in map(json.loads, result.stdout.splitlines())
                     if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "chat_runtime_host"
                     and event.get("executable")))


def main():
    home, _store = support.fixture.validate_environment(os.environ)
    evidence = home / "chat-runtime-evidence"
    evidence.mkdir()
    gate = evidence / "gates"
    gate.mkdir()
    wire = evidence / "acp-wire.jsonl"
    wire.touch()
    run_id = str(uuid.uuid4())
    environment = dict(os.environ, NSH_QA_CONTROLLED="1", NSH_QA_RUNTIME_GATE=str(gate), NSH_QA_WIRE=str(wire))
    host = support.fixture.IsolatedHost(environment, evidence)
    observer = thread = binary = runtime_environment = None
    state = home / "runtime-chat-state.json"
    report = {"success": False, "scope": "public Runtime + real isolated Host + independent deterministic ACP; not UI or model",
              "runId": run_id, "evidence": str(evidence), "isolatedHome": str(home)}
    entries = []
    try:
        binary = build(evidence)
        host.start()
        token, before = support.instance(host)
        report["beforeRestart"] = before

        def event_hook(event):
            if event.get("type") == "entry":
                entries.append(event)
                with (evidence / "sse-entries.jsonl").open("a") as output:
                    output.write(json.dumps(event, ensure_ascii=False) + "\n")

        observer = support.Observer(int(environment["CODYNC_PORT"]), token, evidence / "http-observer.jsonl",
                                    allowed={"hello", "history", "createBot", "deleteBot", "send", "stop"}, event_hook=event_hook)
        thread = threading.Thread(target=observer.serve_forever, daemon=True)
        thread.start()
        port = observer.server_address[1]
        report["ports"] = {"host": int(environment["CODYNC_PORT"]), "observer": port}
        command = shlex.join([sys.executable, str(ROOT / "tools/controlled-chat-qa.py"), "--agent"])
        runtime_environment = dict(environment, CODYNC_TOKEN=token, CODYNC_TOKEN_FILE=str(host.store / "token"),
                                   CODYNC_URL=f"http://127.0.0.1:{port}", CODYNC_PORT=str(port),
                                   CODYNC_QA_RUN_ID=run_id, CODYNC_QA_STATE=str(state), CODYNC_QA_AGENT_COMMAND=command)
        observer.phase = "write"
        support.probe(binary, "write", runtime_environment, evidence)
        report["sendStreamFinalReselectStop"] = "passed"
        records = [json.loads(line) for line in wire.read_text().splitlines()]
        reply = f"NSH_RUNTIME_REPLY_{run_id}"
        stop = f"NSH_RUNTIME_STOP_{run_id}"
        for marker in [reply, stop]:
            assert sum(record["event"] == "runtime-prompt" and record.get("marker") == marker for record in records) == 1
            assert [record["index"] for record in records if record["event"] == "runtime-chunk" and record.get("marker") == marker] == [1, 2]
        assert any(record["event"] == "runtime-final" and record.get("marker") == reply for record in records)
        assert any(record["event"] == "runtime-cancelled" and record.get("marker") == stop for record in records)
        assert not any(record["event"] == "runtime-final" and record.get("marker") == stop for record in records)
        report["acpPids"] = sorted({record["pid"] for record in records if record["event"] == "runtime-prompt"})
        saved = json.loads(state.read_text())
        report["botId"] = saved["botId"]
        report["transcriptBeforeRestart"] = saved["transcript"]
        for marker in [reply, stop]:
            updates = [event["entry"] for event in entries if event["entry"]["botId"] == saved["botId"]
                       and event["entry"]["kind"] == "agent" and marker in event["entry"]["data"].get("text", "")]
            partials = [entry for entry in updates if entry["data"].get("final") is False]
            assert len({entry["data"]["text"] for entry in partials}) >= 2, "missing actual SSE stream updates"
            assert len({entry["id"] for entry in partials}) == 1, "SSE stream identity changed"
            assert any(entry["data"].get("final") is True for entry in updates) == (marker == reply)
        host.stop()
        host.start()
        _token, after = support.instance(host, token)
        assert before["pid"] != after["pid"]
        assert all(before[key] == after[key] for key in ("hostId", "computerId", "version"))
        report["afterRestart"] = after
        observer.phase = "read-delete"
        support.probe(binary, "read-delete", runtime_environment, evidence)
        report["restartHistoryExactAndDelete"] = "passed"
        report["success"] = True
    except Exception as error:
        report["failure"] = f"{type(error).__name__}: {error}"
    finally:
        try:
            support.cleanup(host, observer, binary, runtime_environment, state, evidence, report)
        except Exception as error:
            report.update(success=False, cleanupFailure=str(error))
        finally:
            try:
                host.stop()
            finally:
                if observer is not None:
                    observer.shutdown()
                    observer.server_close()
                if thread is not None:
                    thread.join(timeout=5)
                report["hostStopped"] = host.process is None
                report["observerStopped"] = thread is None or not thread.is_alive()
                records = [json.loads(line) for line in wire.read_text().splitlines()]
                pids = sorted({record["pid"] for record in records if record["event"] == "runtime-prompt"})
                live = []
                for pid in pids:
                    try:
                        os.kill(pid, 0)
                    except ProcessLookupError:
                        continue
                    identity = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout
                    if str(ROOT / "tools/controlled-chat-qa.py") in identity and "--agent" in identity:
                        os.kill(pid, signal.SIGTERM)
                        live.append(pid)
                report["acpResidualPidsTerminated"] = live
                (evidence / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
