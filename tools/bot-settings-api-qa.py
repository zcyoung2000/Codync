#!/usr/bin/env python3
"""Exercise Bot CRUD and restart persistence through an isolated official Host API."""
import json
import os
from pathlib import Path
import subprocess
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
HOME = Path(os.environ["HOME"]).resolve()
STORE = Path(os.environ["CODYNC_HOME"]).resolve()
BASE = os.environ["CODYNC_URL"]
EVIDENCE = ROOT / ".nsh/validation-native"
REPORT = EVIDENCE / "bot-settings-api-report.json"
HOST = "/opt/homebrew/bin/codync-host"

if not HOME.is_relative_to(EVIDENCE) or STORE != HOME / ".codync":
    raise SystemExit("requires the isolated HOME created by isolated-nsh.py")

log = (EVIDENCE / "bot-settings-api-host.log").open("w")
process = None
bot_id = None
report = {"scope": "isolated Host API only; no model, no credentials"}


def start_host():
    global process
    process = subprocess.Popen(
        [HOST, "serve", "--port", os.environ["CODYNC_PORT"], "--bind", "127.0.0.1"],
        env=os.environ.copy(),
        stdout=log,
        stderr=log,
    )
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError("isolated Host exited before becoming ready")
        try:
            with urllib.request.urlopen(BASE + "/health", timeout=1):
                if (STORE / "token").is_file():
                    return
        except OSError:
            time.sleep(0.1)
    raise RuntimeError("isolated Host readiness deadline exceeded")


def stop_host():
    global process
    if process is not None and process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
    process = None


def read_token():
    return (STORE / "token").read_text().strip()


def api(method, body):
    request = urllib.request.Request(
        BASE + "/api/" + method,
        data=json.dumps(body).encode(),
        headers={
            "Authorization": "Bearer " + read_token(),
            "Content-Type": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=8) as response:
            return json.load(response)
    except urllib.error.HTTPError as error:
        detail = error.read().decode(errors="replace")
        raise RuntimeError(f"isolated Host {method} failed: HTTP {error.code}: {detail}") from error


def roster():
    request = urllib.request.Request(
        BASE + "/events?since=0&client=desktop",
        headers={"Authorization": "Bearer " + read_token()},
    )
    bots = {}
    remaining = None
    with urllib.request.urlopen(request, timeout=8) as stream:
        for raw in stream:
            line = raw.decode(errors="replace").strip()
            if not line.startswith("data:"):
                continue
            event = json.loads(line[5:])
            if event.get("type") == "hello":
                remaining = event.get("catchUp", 0)
                if remaining == 0:
                    break
                continue
            if event.get("type") == "bot":
                bot = event.get("bot", {})
                bot_id = bot.get("id")
                if bot_id:
                    if bot.get("deleted"):
                        bots.pop(bot_id, None)
                    else:
                        bots[bot_id] = bot
            if remaining is not None:
                remaining -= 1
                if remaining <= 0:
                    break
    return bots


try:
    (HOME / "workspace").mkdir(parents=True, exist_ok=True)
    (HOME / "project").mkdir(parents=True, exist_ok=True)
    start_host()
    token = read_token()
    version = api("hello", {}).get("version")
    report["hostVersion"] = version
    created = api(
        "createBot",
        {
            "name": "NSH Bot Settings API QA",
            "description": "Initial isolated instructions",
            "backend": "custom",
            "command": "/usr/bin/false",
            "cwd": str(HOME / "workspace"),
            "projects": [str(HOME / "project")],
            "permission": "ask",
            "mode": "auto",
            "notify": False,
            "pinned": True,
            "maxThreads": 3,
            "modelOptions": {"thinking": "low"},
            "skills": [],
            "connectors": [],
        },
    )["bot"]
    bot_id = created["id"]
    assert created.get("permission") in (None, "ask")
    assert created["mode"] == "auto"
    report["created"] = {"id": bot_id, "permission": created.get("permission"), "mode": created.get("mode")}

    updated = api(
        "updateBot",
        {
            "id": bot_id,
            "name": "NSH Bot Settings API QA Edited",
            "description": "Updated isolated instructions\nSecond instruction line",
            "backend": "custom",
            "command": "/usr/bin/false",
            "cwd": created["cwd"],
            "projects": created["projects"],
            "permission": "ask",
        },
    )["bot"]
    assert updated["name"] == "NSH Bot Settings API QA Edited"
    assert updated["description"] == "Updated isolated instructions\nSecond instruction line"
    assert updated["mode"] == "auto", "omitted Agent mode must remain unchanged"
    assert updated["pinned"] is True, "omitted existing settings must remain unchanged"
    assert updated["cwd"] == created["cwd"], "omitted workspace must remain unchanged"
    assert updated["projects"] == created["projects"], "project paths must round-trip"
    auto_permission = api("updateBot", {"id": bot_id, "permission": "auto"})["bot"]
    if auto_permission.get("permission") is not None:
        assert auto_permission["permission"] == "auto"
    report["updated"] = {
        "name": updated["name"],
        "descriptionRoundTrip": updated["description"],
        "modePreserved": updated["mode"],
        "pinnedPreserved": updated["pinned"],
        "workspacePreserved": updated["cwd"],
        "projectsPreserved": updated["projects"],
        "autoPermissionResponse": auto_permission.get("permission"),
    }

    visible = roster().get(bot_id)
    assert visible and visible["name"] == updated["name"]
    stop_host()
    (EVIDENCE / "bot-settings-api-host-restart.log").open("w").close()
    start_host()
    assert read_token() == token, "isolated Host token changed on restart"
    restored = roster().get(bot_id)
    assert restored is not None, "Bot missing from Host event roster after restart"
    assert restored["name"] == updated["name"]
    assert restored["description"] == updated["description"]
    assert restored["mode"] == "auto"
    assert restored.get("permission") in (None, "auto")
    report["restartReadback"] = {
        "botPresent": True,
        "name": restored["name"],
        "descriptionRoundTrip": restored["description"],
        "mode": restored["mode"],
    }
    api("deleteBot", {"botId": bot_id})
    assert bot_id not in roster(), "isolated Bot remains after deleteBot"
    report["deleted"] = True
    report["success"] = True
except Exception as error:
    report["error"] = str(error)
    raise
finally:
    if bot_id and process is not None and process.poll() is None:
        try:
            api("deleteBot", {"botId": bot_id})
        except Exception:
            pass
    stop_host()
    log.close()
    REPORT.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
