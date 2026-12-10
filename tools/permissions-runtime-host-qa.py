#!/usr/bin/env python3
"""Bounded public Runtime permission decisions through a real isolated Host/ACP."""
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
SPEC = importlib.util.spec_from_file_location("permission_support", ROOT / "tools/bot-runtime-host-qa.py")
support = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(support)


def rows(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line.startswith("{")] if path.exists() else []


def build(evidence):
    result = subprocess.run(["cargo", "build", "-p", "codync-nshm", "--example", "permissions_runtime_host", "--message-format=json"],
                            cwd=ROOT, capture_output=True, text=True, timeout=180)
    (evidence / "build.jsonl").write_text(result.stdout)
    (evidence / "build.stderr.log").write_text(result.stderr)
    if result.returncode:
        raise RuntimeError("probe build failed; Host not started")
    return Path(next(event["executable"] for event in map(json.loads, result.stdout.splitlines())
                     if event.get("reason") == "compiler-artifact" and event.get("target", {}).get("name") == "permissions_runtime_host"
                     and event.get("executable")))


def main():
    home, _store = support.fixture.validate_environment(os.environ)
    evidence = home / "permissions-runtime-evidence"
    evidence.mkdir()
    wire = evidence / "acp-wire.jsonl"
    wire.touch()
    run_id = str(uuid.uuid4())
    environment = dict(os.environ, NSH_QA_CONTROLLED="1", NSH_QA_PERMISSION_HOME=str(home), NSH_QA_WIRE=str(wire))
    host = support.fixture.IsolatedHost(environment, evidence)
    observer = worker = binary = runtime_environment = None
    state = home / "runtime-permissions-state.json"
    report = {"success": False, "runId": run_id, "evidence": str(evidence), "isolatedHome": str(home),
              "scope": "public Runtime decisions + real isolated Host + independent deterministic inert ACP requests",
              "nativeUI": False, "visualAcceptance": False, "realModel": False,
              "permissionPersistence": "unconfirmed; not requested", "toolExecuted": False}
    try:
        binary = build(evidence)
        report["probeSha256"] = hashlib.sha256(binary.read_bytes()).hexdigest()
        host.start()
        token, identity = support.instance(host)
        report["host"] = identity

        def event_hook(event):
            if event.get("type") == "entry":
                with (evidence / "sse-entries.jsonl").open("a") as output:
                    output.write(json.dumps(event, ensure_ascii=False) + "\n")

        observer = support.Observer(int(environment["CODYNC_PORT"]), token, evidence / "http-observer.jsonl",
                                    allowed={"hello", "history", "createBot", "deleteBot", "send", "respondPermission"}, event_hook=event_hook)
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
        runtime = rows(evidence / "runtime-write.jsonl")
        requests = [entry["wire"] for entry in rows(wire) if entry["event"] == "permission-request-wire"]
        responses = [entry["wire"] for entry in rows(wire) if entry["event"] == "permission-response-wire"]
        cards = [entry for entry in runtime if entry["event"] == "answered_card"]
        assert len(requests) == len(responses) == len(cards) == 2
        mapping = []
        for index, option in enumerate(("allow-once", "reject-once")):
            request, response, card = requests[index], responses[index], cards[index]
            assert request["id"] == response["id"] == f"NSH_PERMISSION_CASE_{run_id}-request-{index}"
            assert request["params"]["toolCall"]["toolCallId"] == card["data"]["toolCallId"]
            assert response["result"] == {"outcome": {"outcome": "selected", "optionId": option}}
            assert card["data"]["selected"] == option and card["data"]["status"] == "answered"
            stage = "allow_once" if index == 0 else "reject_once"
            submission = next(entry for entry in runtime if entry["event"] == "submitted" and entry["stage"] == stage)
            assert submission["body"] == {"entryId": card["entryId"], "optionId": option}
            mapping.append({"runtimeRequestId": submission["requestId"], "entryId": card["entryId"], "botId": card["botId"],
                            "acpRequestId": request["id"], "toolCallId": card["data"]["toolCallId"], "optionId": option,
                            "outcome": response["result"]})
        negatives = [entry for entry in runtime if entry["event"] == "negative_verdict"]
        assert len(negatives) == 3 and all(entry["rejected"] and entry["otherPendingUnchanged"] for entry in negatives)
        assert any(entry["event"] == "permission-turn-complete" and entry["toolExecuted"] is False for entry in rows(wire))
        http = rows(evidence / "http-observer.jsonl")
        assert sum(entry["method"] == "respondPermission" for entry in http) == 2, "invalid decisions reached Host"
        assert all(entry.get("status") == 200 for entry in http), "HTTP failure retained in observer"
        report.update(success=True, decisions=mapping, negativeRequests=negatives, pendingCount=0)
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
                pids = sorted({entry["pid"] for entry in rows(wire) if entry["event"] == "permission-agent-started"})
                report["acpPids"] = pids
                residual = []
                for pid in pids:
                    command = subprocess.run(["ps", "-p", str(pid), "-o", "command="], capture_output=True, text=True, timeout=5).stdout
                    if str(ROOT / "tools/controlled-chat-qa.py") in command and "--agent" in command:
                        os.kill(pid, signal.SIGTERM)
                        residual.append(pid)
                report["residualAcpPidsTerminated"] = residual
                (evidence / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not report["success"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
