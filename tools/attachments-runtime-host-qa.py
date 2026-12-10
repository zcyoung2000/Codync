#!/usr/bin/env python3
"""Public Runtime attachment acceptance against an isolated Host and independent ACP."""
import base64
import hashlib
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
SPEC = importlib.util.spec_from_file_location("attachment_support", ROOT / "tools/bot-runtime-host-qa.py")
support = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(support)


def rows(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line.startswith("{")] if path.exists() else []


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "attachments_runtime_host", "--message-format=json"],
                            cwd=ROOT, capture_output=True, text=True, timeout=180)
    (evidence / "build.jsonl").write_text(result.stdout)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("probe build failed; Host not started")
    return Path(next(event["executable"] for event in map(json.loads, result.stdout.splitlines())
                     if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "attachments_runtime_host"
                     and event.get("executable")))


def main():
    home, _store = support.fixture.validate_environment(os.environ)
    if os.geteuid() == 0:
        raise RuntimeError("unreadable-file contract must run as an ordinary user")
    evidence = home / "attachments-runtime-evidence"
    evidence.mkdir()
    inputs = home / "attachment-inputs"
    inputs.mkdir()
    run_id = str(uuid.uuid4())
    text = f"NSH generated attachment fixture {run_id}\n中文内容\n".encode()
    pixel = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII=")
    expected = {}
    for name, data, media in [("qa-note.txt", text, "text/plain"), ("qa-pixel.png", pixel, "image/png")]:
        (inputs / name).write_bytes(data)
        expected[name] = {"size": len(data), "sha256": hashlib.sha256(data).hexdigest(), "fileMediaType": media}
    unreadable = inputs / "unreadable.txt"
    unreadable.write_text("fixture must not be uploaded")
    unreadable.chmod(0)
    wire = evidence / "acp-wire.jsonl"
    wire.touch()
    environment = dict(os.environ, NSH_QA_CONTROLLED="1", NSH_QA_ATTACHMENT_HOME=str(home), NSH_QA_WIRE=str(wire))
    host = support.fixture.IsolatedHost(environment, evidence)
    observer = worker = binary = runtime_environment = None
    state = home / "runtime-attachments-state.json"
    report = {"success": False, "scope": "public Runtime uploads/send/download/history + real isolated Host + independent deterministic ACP",
              "runId": run_id, "evidence": str(evidence), "isolatedHome": str(home), "fixtureFiles": expected,
              "nativeUI": False, "visualAcceptance": False, "realModel": False, "permissionPersistence": "unconfirmed; not probed"}
    try:
        binary = build(evidence)
        host.start()
        token, before = support.instance(host)
        report["beforeRestart"] = before

        def event_hook(event):
            if event.get("type") == "entry":
                with (evidence / "sse-entries.jsonl").open("a") as output:
                    output.write(json.dumps(event, ensure_ascii=False) + "\n")

        observer = support.Observer(int(environment["CODYNC_PORT"]), token, evidence / "http-observer.jsonl",
                                    allowed={"hello", "history", "createBot", "deleteBot", "send", "upload", "readUpload"}, event_hook=event_hook)
        worker = threading.Thread(target=observer.serve_forever, daemon=True)
        worker.start()
        port = observer.server_address[1]
        report["ports"] = {"host": int(environment["CODYNC_PORT"]), "observer": port}
        command = shlex.join([sys.executable, str(ROOT / "tools/controlled-chat-qa.py"), "--agent"])
        runtime_environment = dict(environment, CODYNC_TOKEN=token, CODYNC_TOKEN_FILE=str(host.store / "token"),
                                   CODYNC_URL=f"http://127.0.0.1:{port}", CODYNC_PORT=str(port),
                                   CODYNC_QA_RUN_ID=run_id, CODYNC_QA_STATE=str(state), CODYNC_QA_AGENT_COMMAND=command)
        observer.phase = "write"
        support.probe(binary, "write", runtime_environment, evidence)
        saved = json.loads(state.read_text())
        report.update(botId=saved["botId"], userEntryId=saved["userId"], attachments=saved["attachments"], transcriptBeforeRestart=saved["transcript"])
        received = [entry for entry in rows(wire) if entry["event"] == "attachment-prompt"]
        assert len(received) == 1, "expected exactly one ACP prompt, without duplicate send"
        prompt = received[0]
        assert prompt["marker"] == f"NSH_ATTACHMENT_CASE_{run_id}" and prompt["userEntryId"] == saved["userId"], "wrong ACP message identity"
        assert len(prompt["files"]) == 2 and len({item["name"] for item in prompt["files"]}) == 2
        for actual in prompt["files"]:
            fixture = expected[actual["name"]]
            assert all(actual[key] == fixture[key] for key in ("size", "sha256", "fileMediaType")), "ACP bytes/type mismatch"
            meta = next(item for item in saved["attachments"] if item["name"] == actual["name"])
            assert actual["id"] == meta["id"] and actual["size"] == meta["size"], "upload/message/ACP identity mismatch"
            assert (actual["pngSignature"] is True) == (actual["name"] == "qa-pixel.png")
        report["acpReceived"] = prompt
        failures = [entry for entry in rows(evidence / "runtime-write.jsonl") if entry["event"] == "local_read_rejected"]
        assert {entry["fixture"] for entry in failures} == {"missing.txt", "unreadable.txt"}
        http = rows(evidence / "http-observer.jsonl")
        assert sum(entry["method"] == "upload" for entry in http) == 2, "local failures unexpectedly uploaded or upload duplicated"
        assert sum(entry["method"] == "send" for entry in http) == 1, "local failures sent or successful send duplicated"
        assert all(entry.get("status") == 200 for entry in http), "HTTP error; retain exact observer body"
        report["localReadFailures"] = failures
        host.stop()
        host.start()
        _token, after = support.instance(host, token)
        assert before["pid"] != after["pid"] and all(before[key] == after[key] for key in ("hostId", "computerId", "version"))
        report["afterRestart"] = after
        observer.phase = "read-delete"
        support.probe(binary, "read-delete", runtime_environment, evidence)
        restored = rows(evidence / "runtime-read-delete.jsonl")
        history = next(entry for entry in restored if entry["event"] == "restart_history_exact")
        assert history["transcript"] == saved["transcript"]
        downloads = [entry for entry in restored if entry["event"] == "restart_download_exact"]
        assert len(downloads) == 2
        for item in downloads:
            assert all(item[key] == expected[item["name"]][key] for key in ("size", "sha256"))
        report.update(success=True, restartHistoryExact=True, restartDownloads=downloads, transcriptAfterRestart=history["transcript"])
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
                if worker is not None:
                    worker.join(timeout=5)
                report["hostStopped"] = host.process is None
                report["observerStopped"] = worker is None or not worker.is_alive()
                unreadable.chmod(0o600)
                pids = sorted({entry["pid"] for entry in rows(wire) if entry["event"] == "attachment-agent-started"})
                report["acpPids"] = pids
                residual = []
                for pid in pids:
                    identity = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout
                    if str(ROOT / "tools/controlled-chat-qa.py") in identity and "--agent" in identity:
                        os.kill(pid, signal.SIGTERM)
                        residual.append(pid)
                report["residualAcpPidsTerminated"] = residual
                (evidence / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
