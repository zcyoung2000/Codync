#!/usr/bin/env python3
"""Real public Runtime/isolated Host/independent ACP queue acceptance; no UI/model."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shlex
import signal
import socket
import subprocess
import sys
import threading
import uuid

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("queue_support", ROOT / "tools/bot-runtime-host-qa.py")
support = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(support)


def rows(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line.startswith("{")] if path.exists() else []


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "queue_runtime_host", "--message-format=json"],
                            cwd=ROOT, capture_output=True, text=True, timeout=180)
    (evidence / "build.jsonl").write_text(result.stdout)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("queue probe build failed; no Host started")
    return Path(next(event["executable"] for event in map(json.loads, result.stdout.splitlines())
                     if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "queue_runtime_host"
                     and event.get("executable")))


def verify(evidence, run_id):
    runtime = rows(evidence / "runtime-write.jsonl")
    wire = rows(evidence / "acp-wire.jsonl")
    entries = [row["entry"] | {"rev": row["rev"]} for row in rows(evidence / "sse-entries.jsonl")]
    queued = next(row for row in runtime if row["event"] == "two_queued")
    bot, withdrawn, kept = queued["botId"], queued["withdrawnEntryId"], queued["keepEntryId"]
    first = next(row for row in runtime if row["event"] == "user_entry" and row["marker"] == f"NSH_QUEUE_FIRST_{run_id}")
    mapping = [row for row in runtime if row["event"] == "user_entry"]
    assert len(mapping) == 3 and len({row["entryId"] for row in mapping}) == len({row["nonce"] for row in mapping}) == 3
    for row in mapping:
        assert any(entry["botId"] == bot and entry["id"] == row["entryId"] and entry["data"]["text"] == row["marker"]
                   and entry["data"]["clientNonce"] == row["nonce"] for entry in entries), "send identity missing in real SSE"
    removed = next(entry for entry in entries if entry["botId"] == bot and entry["id"] == withdrawn
                   and entry["data"].get("removed") is True and entry["data"].get("status") == "cancelled")
    assert all(not entry["data"].get("removed") for entry in entries if entry["id"] == kept)
    assert any(entry["id"] == kept and entry["data"].get("status") == "queued" and entry["rev"] < removed["rev"] for entry in entries)
    assert not any(entry["id"] == withdrawn and not entry["data"].get("removed") and entry["rev"] > removed["rev"] for entry in entries)
    prompts = [row for row in wire if row["event"] == "queue-prompt"]
    markers = [f"NSH_QUEUE_FIRST_{run_id}", f"NSH_QUEUE_KEEP_{run_id}"]
    assert [row["marker"] for row in prompts] == markers, "withdrawn executed or unexpected ACP prompt order"
    assert [row["userEntryId"] for row in prompts] == [first["entryId"], kept], "ACP prompt is not bound to correct queued entry"
    assert len({row["requestId"] for row in prompts}) == 2
    assert [row["marker"] for row in wire if row["event"] == "queue-final"] == markers
    first_final = next(index for index, row in enumerate(wire) if row["event"] == "queue-final" and row["marker"] == markers[0])
    second_prompt = next(index for index, row in enumerate(wire) if row["event"] == "queue-prompt" and row["marker"] == markers[1])
    assert first_final < second_prompt and not any(row["event"] == "fixture-error" for row in wire)
    negatives = [row for row in runtime if row["event"] == "negative_verdict"]
    assert len(negatives) == 2 and all(row["outcome"] == "Rejected" and row["otherQueuedUnchanged"] for row in negatives)
    http = [row for row in rows(evidence / "http-observer.jsonl") if row["method"] == "unqueue"]
    assert len(http) == 3 and http[0]["status"] == 200
    assert all(row["status"] >= 400 and "that message isn't waiting any more" in row["body"] for row in http[1:])
    readback = next(row for row in rows(evidence / "runtime-read-delete.jsonl") if row["event"] == "fresh_history")
    assert readback["botId"] == bot and readback["queueCount"] == 0 and len(readback["transcript"]) == 4
    actions = [row | {"receipt": next(answer for answer in runtime if answer["event"] == "receipt" and answer["requestId"] == row["requestId"])}
               for row in runtime if row["event"] == "submitted" and row["method"] == "unqueue"]
    return {"botId": bot, "messages": mapping, "actions": actions, "withdrawalSse": removed,
            "acpPrompts": prompts, "negativeRequests": negatives, "unqueueHttp": http, "freshRuntimeHistory": readback}


def port_closed(port):
    with socket.socket() as connection:
        connection.settimeout(0.3)
        return connection.connect_ex(("127.0.0.1", port)) != 0


def main():
    home, _store = support.fixture.validate_environment(os.environ)
    evidence = home / "queue-runtime-evidence"
    evidence.mkdir()
    (home / "queue-gates").mkdir()
    wire = evidence / "acp-wire.jsonl"
    wire.touch()
    run_id = str(uuid.uuid4())
    environment = dict(os.environ, NSH_QA_CONTROLLED="1", NSH_QA_QUEUE_HOME=str(home), NSH_QA_WIRE=str(wire))
    host = support.fixture.IsolatedHost(environment, evidence)
    observer = worker = binary = runtime_environment = None
    state = home / "runtime-queue-state.json"
    report = {"success": False, "runId": run_id, "evidence": str(evidence), "isolatedHome": str(home),
              "scope": "public Runtime one-to-one queue + real isolated Host + independent deterministic ACP",
              "nativeUI": False, "visualAcceptance": False, "realModel": False,
              "permissionPersistence": "unconfirmed; not requested", "hostRestart": "not needed; new Runtime readback"}
    try:
        binary = build(evidence)
        report["probeSha256"] = hashlib.sha256(binary.read_bytes()).hexdigest()
        report["runtimeSha256"] = hashlib.sha256((ROOT / "nshm/src/lib.rs").read_bytes()).hexdigest()
        host.start()
        token, identity = support.instance(host)
        report["host"] = identity

        def event_hook(event):
            if event.get("type") == "entry":
                with (evidence / "sse-entries.jsonl").open("a") as output:
                    output.write(json.dumps(event, ensure_ascii=False) + "\n")

        observer = support.Observer(int(environment["CODYNC_PORT"]), token, evidence / "http-observer.jsonl",
                                    allowed={"hello", "history", "createBot", "deleteBot", "send", "unqueue"}, event_hook=event_hook)
        worker = threading.Thread(target=observer.serve_forever, daemon=True)
        worker.start()
        port = observer.server_address[1]
        report["ports"] = {"host": int(environment["CODYNC_PORT"]), "observer": port}
        command = shlex.join([sys.executable, str(ROOT / "tools/controlled-chat-qa.py"), "--agent"])
        runtime_environment = dict(environment, CODYNC_TOKEN=token, CODYNC_TOKEN_FILE=str(host.store / "token"),
                                   CODYNC_URL=f"http://127.0.0.1:{port}", CODYNC_PORT=str(port),
                                   CODYNC_QA_RUN_ID=run_id, CODYNC_QA_STATE=str(state), CODYNC_QA_AGENT_COMMAND=command)
        for phase in ("write", "read-delete"):
            observer.phase = phase
            support.probe(binary, phase, runtime_environment, evidence)
        report.update(verify(evidence, run_id), success=True)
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
            except Exception as error:
                report.update(success=False, hostStopFailure=str(error))
            finally:
                if observer is not None:
                    observer.shutdown()
                    observer.server_close()
                if worker is not None:
                    worker.join(timeout=5)
                report["hostStopped"] = host.process is None
                report["observerStopped"] = worker is None or not worker.is_alive()
                pids = sorted({entry["pid"] for entry in rows(wire) if entry["event"] == "queue-prompt"})
                report["acpPids"] = pids
                residual = []
                for pid in pids:
                    command = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout
                    if str(ROOT / "tools/controlled-chat-qa.py") in command and "--agent" in command:
                        os.kill(pid, signal.SIGTERM)
                        residual.append(pid)
                report["residualAcpPidsTerminated"] = residual
                report["portsClosed"] = {name: port_closed(port) for name, port in report.get("ports", {}).items()}
                if not report["hostStopped"] or not report["observerStopped"] or residual or not all(report["portsClosed"].values()):
                    report["success"] = False
                (evidence / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
