#!/usr/bin/env python3
"""Independent Bot persistence fixture. Defaults to a side-effect-free plan.

Native UI execution requires --run-ui and a separately authorized UI environment.
Do not use it to bypass the existing HostFlow/native UI circuit breaker.
"""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import urllib.request
import uuid
import xml.etree.ElementTree as ElementTree

import ui_evidence

ROOT = Path(__file__).resolve().parents[1]
ENTRY = "nsh-client/BotPersistence.test.tsx"
STAGES = {
    "cancel": "bot persistence: cancel leaves the saved Bot unchanged",
    "save": "bot persistence: save and reopen the same Bot",
    "restart": "bot persistence: restart reads the saved Bot",
}
FIELDS = ("id", "name", "description", "backend", "command", "mode", "cwd", "projects")


def load_fixture():
    return json.loads((ROOT / "nsh-client/fixtures/bot-persistence.json").read_text())


def ui_command(nsh, stage):
    return [str(nsh), "test", ENTRY, "--filter", STAGES[stage], "--target", "macos"]


def plan():
    return {
        "scope": "Bot-only fixture; no HostFlow, sends, model requests or permission claims",
        "execution": "plan_only; no Host, UI, build or credentials accessed",
        "stages": [
            {"stage": stage, "command": ui_command("nsh", stage)} for stage in STAGES
        ],
        "boundary": "Native UI and visual acceptance remain blocked/unexecuted; a new entry does not reset failure counts",
        "permissionPersistence": "unconfirmed; null is not a passing value",
    }


def validate_environment(environment):
    evidence = ROOT / ".nsh/validation-native"
    home = Path(environment["HOME"]).resolve()
    store = Path(environment["CODYNC_HOME"]).resolve()
    port = int(environment["CODYNC_PORT"])
    if not home.is_relative_to(evidence) or store != home / ".codync":
        raise ValueError("requires the isolated HOME created by isolated-nsh.py")
    if not 0 < port < 65536 or environment["CODYNC_URL"] != f"http://127.0.0.1:{port}":
        raise ValueError("requires a dedicated loopback URL matching CODYNC_PORT")
    if environment.get("CODYNC_DISABLE_ACCOUNT_BOOTSTRAP") != "1" or environment.get("CODYNC_CLOUD") != "off":
        raise ValueError("account bootstrap and Cloud must be disabled")
    return home, store


def bot_fields(bot):
    return {field: bot.get(field) for field in FIELDS}


def exercise(host, run_ui, fixture, report=None):
    if report is None:
        report = {}
    report.update({
        "scope": "isolated Host + Bot-only UI; not HostFlow or model acceptance",
        "stages": {stage: "not_run" for stage in STAGES},
        "permissionPersistence": "not_tested; Host 2.57.2 support remains unconfirmed",
    })
    bot_id = None
    try:
        host.start()
        report["hostVersion"] = host.api("hello", {}).get("version")
        created = host.api("createBot", {
            "name": fixture["initialName"],
            "description": fixture["initialInstructions"],
            "backend": "custom",
            "command": fixture["command"],
            "mode": fixture["mode"],
            "cwd": str(host.workspace),
            "skills": [],
            "connectors": [],
        })["bot"]
        bot_id = created["id"]
        before = host.roster()
        original = bot_fields(before[bot_id])
        report["stages"]["cancel"] = "running"
        run_ui("cancel")
        after = host.roster()
        assert set(after) == set(before), "cancel created or removed a Bot"
        assert bot_fields(after[bot_id]) == original, "cancel changed saved Bot configuration"
        report["stages"]["cancel"] = "passed"
        report["stages"]["save"] = "running"
        run_ui("save")
        saved = bot_fields(host.roster()[bot_id])
        assert saved["name"] == fixture["savedName"], "saved name not read back"
        assert saved["description"] == fixture["savedInstructions"], "saved instructions not read back"
        for field in ("id", "backend", "command", "mode", "cwd", "projects"):
            assert saved[field] == original[field], f"save changed unrelated {field}"
        report["stages"]["save"] = "passed"
        report["stages"]["restart"] = "running"
        host.stop()
        host.start()
        restored = bot_fields(host.roster()[bot_id])
        assert restored == saved, "saved Bot fields differ after Host restart"
        report["restartDataReadback"] = "passed"
        run_ui("restart")
        report["stages"]["restart"] = "passed"
        report["success"] = True
        return report
    except Exception:
        report["success"] = False
        for stage, status in report["stages"].items():
            if status == "running":
                report["stages"][stage] = "failed"
        raise
    finally:
        active_error = sys.exc_info()[0]
        try:
            if bot_id is not None:
                host.api("deleteBot", {"botId": bot_id})
                assert bot_id not in host.roster(), "fixture Bot remains after delete"
                report["cleanup"] = "fixture Bot deleted"
        except Exception as error:
            report["success"] = False
            report["cleanupFailure"] = type(error).__name__
            if active_error is None:
                raise
        finally:
            host.stop()


def verify_ui_report(path, stage):
    cases = list(ElementTree.parse(path).getroot().iter("testcase"))
    if len(cases) != 1 or not cases[0].get("name", "").endswith(STAGES[stage]):
        raise RuntimeError("expected exactly one matching Bot UI test, not zero tests")
    if any(cases[0].find(kind) is not None for kind in ("failure", "error", "skipped")):
        raise RuntimeError("Bot UI test was failed or skipped")


class IsolatedHost:
    def __init__(self, environment, evidence):
        self.home, self.store = validate_environment(environment)
        self.environment = environment.copy()
        self.base = environment["CODYNC_URL"]
        self.workspace = self.home / "bot-persistence-workspace"
        self.evidence = evidence
        self.process = None
        self.log = None
        self.starts = 0

    def start(self):
        self.workspace.mkdir(exist_ok=True)
        self.starts += 1
        self.log = (self.evidence / f"host-{self.starts}.log").open("w")
        self.process = subprocess.Popen([
            "/opt/homebrew/bin/codync-host", "serve", "--port",
            self.environment["CODYNC_PORT"], "--bind", "127.0.0.1",
        ], env=self.environment, stdout=self.log, stderr=self.log)
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            if self.process.poll() is not None:
                raise RuntimeError("isolated Host exited before readiness")
            try:
                with urllib.request.urlopen(self.base + "/health", timeout=1):
                    if (self.store / "token").is_file():
                        return
            except OSError:
                time.sleep(0.1)
        raise RuntimeError("isolated Host readiness deadline exceeded")

    def stop(self):
        if self.process is not None:
            if self.process.poll() is None:
                self.process.terminate()
                try:
                    self.process.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    self.process.kill()
                    self.process.wait(timeout=5)
            self.process = None
        if self.log is not None:
            self.log.close()
            self.log = None

    def request(self, path, body=None):
        token = (self.store / "token").read_text().strip()
        return urllib.request.urlopen(urllib.request.Request(
            self.base + path,
            data=None if body is None else json.dumps(body).encode(),
            headers={"Authorization": "Bearer " + token, "Content-Type": "application/json"},
        ), timeout=10)

    def api(self, method, body):
        if method not in ("hello", "createBot", "deleteBot"):
            raise ValueError("fixture API method not allowed")
        with self.request("/api/" + method, body) as response:
            return json.load(response)

    def roster(self):
        bots = {}
        remaining = None
        with self.request("/events?since=0&client=desktop") as stream:
            for raw in stream:
                line = raw.decode().strip()
                if not line.startswith("data:"):
                    continue
                event = json.loads(line[5:])
                if event.get("type") == "hello":
                    remaining = event.get("catchUp", 0)
                    if remaining == 0:
                        break
                    continue
                if event.get("type") == "bot":
                    bot = event["bot"]
                    if bot.get("deleted"):
                        bots.pop(bot["id"], None)
                    else:
                        bots[bot["id"]] = bot
                if remaining is not None:
                    remaining -= 1
                    if remaining <= 0:
                        break
        return bots


def ui_input_identity():
    identity = ui_evidence.empty_identity()
    identity["kind"] = "development-host"
    errors = {}
    for relative in ("nsh-client/src/lib.rs", "nsh-client/src/chat_ui.rs", ENTRY, "nsh-client/nsh.json", "nsh-client/fixtures/bot-persistence.json"):
        try:
            content = (ROOT / relative).read_bytes()
            identity["source_sha256"][relative] = hashlib.sha256(content).hexdigest()
            if relative.endswith("nsh.json"):
                identity["bundle_id"] = json.loads(content)["id"]
            if relative.endswith("bot-persistence.json"):
                identity["fixture_sha256"] = hashlib.sha256(content).hexdigest()
        except (OSError, ValueError, KeyError) as error:
            identity["source_sha256"][relative] = ui_evidence.UNKNOWN
            errors[relative] = str(error)
    return identity, errors


def new_ui_record():
    identity, errors = ui_input_identity()
    record = ui_evidence.new_record(str(uuid.uuid4()), datetime.now(timezone.utc).isoformat(), identity)
    record["identity_errors"] = errors
    return record


def run_ui_stage(nsh, stage, evidence, report):
    records = report.setdefault("uiEvidence", {})
    if stage not in records:
        records[stage] = new_ui_record()
    record = records[stage]
    run_id = record["run"]["id"]
    identity, errors = ui_input_identity()
    record["identity_errors"].update(errors)
    junit = evidence / f"ui-{stage}.xml"
    log = evidence / f"ui-{stage}.log"
    command = ui_command(nsh, stage) + ["--junit", str(junit)]
    record["runner"] = {"command": command, "status": "unknown", "returncode": "unknown", "log": str(log), "junit": str(junit)}
    for name in ui_evidence.STAGES:
        ui_evidence.record_stage(record, name, "unknown", source="runner attempted; native per-stage telemetry unavailable")
    record["tests"].update(dict.fromkeys(("executed", "passed", "failed", "skipped"), "unknown"))
    try:
        with log.open("w") as output:
            result = subprocess.run(command, cwd=ROOT, env=os.environ.copy(), stdout=output, stderr=subprocess.STDOUT, timeout=180)
        record["runner"]["returncode"] = result.returncode
        if result.returncode:
            raise RuntimeError(f"Bot persistence UI {stage} failed; no retry (exit {result.returncode})")
        verify_ui_report(junit, stage)
        record["tests"].update(executed=1, passed=1, failed=0, skipped=0, run_id=run_id, source=str(junit))
        ui_evidence.record_stage(record, "test-execution", "passed", source=str(junit))
        record["runner"]["status"] = "passed"
    except Exception as error:
        raw_error = {"type": type(error).__name__, "message": str(error), "runner_output": "unknown"}
        try:
            raw_error["runner_output"] = log.read_text(errors="replace")
        except OSError as log_error:
            raw_error["log_read_error"] = str(log_error)
        record["runner"]["status"] = "failed"
        ui_evidence.record_stage(record, "test-execution", "unknown", source=str(log), raw_error=raw_error)
        raise
    finally:
        record["run"]["finished_at"] = datetime.now(timezone.utc).isoformat()
        record["assessment"] = ui_evidence.assess(record, run_id=run_id, identity=identity)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--plan", action="store_true", help="print the independent stages without starting any process (default)")
    action.add_argument("--run-ui", action="store_true", help="requires separately authorized native UI validation; never a circuit-breaker bypass")
    args = parser.parse_args(argv)
    if not args.run_ui:
        print(json.dumps(plan(), indent=2, ensure_ascii=False))
        return
    validate_environment(os.environ)
    evidence = Path(tempfile.mkdtemp(prefix="bot-persistence-", dir=ROOT / ".nsh/validation-native"))
    host = IsolatedHost(os.environ, evidence)
    nsh = Path(os.environ["NSH_REAL_HOME"]) / ".local/bin/nsh"

    def run_ui(stage):
        run_ui_stage(nsh, stage, evidence, report)

    report = {"success": False, "uiEvidence": {stage: new_ui_record() for stage in STAGES}, "evidenceBoundary": "success is the legacy Bot orchestration result; UI, external AX and WindowServer eligibility are recorded separately; no visual acceptance inferred"}
    try:
        exercise(host, run_ui, load_fixture(), report)
    except Exception as error:
        report.update(success=False, failure=type(error).__name__, failureDetail=str(error), boundary="inspect stage log; later stages not accepted")
        (evidence / "report.json").write_text(json.dumps(report, indent=2) + "\n")
        raise SystemExit(f"Bot persistence failed ({type(error).__name__}); evidence: {evidence}") from None
    (evidence / "report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(f"Bot persistence evidence: {evidence}")


if __name__ == "__main__":
    main()
