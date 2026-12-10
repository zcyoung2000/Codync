"""Pure-data evidence contracts, not probes or permission/visual acceptance.

host-ready means the native UI host, not the separate Codync Host service.
Eligibility checks declared provenance; it does not establish that it is true.
"""
import copy
from datetime import datetime
import re

UNKNOWN = "unknown"
STAGES = (
    "build", "host-ready", "fixture-ready", "internal-scene-tree",
    "external-ax", "screenshot", "test-execution",
)
STATUSES = ("not-run", UNKNOWN, "passed", "failed")


def empty_identity():
    return {
        "kind": UNKNOWN, "source_sha256": {}, "executable_sha256": UNKNOWN,
        "bundle_id": UNKNOWN, "fixture_sha256": UNKNOWN,
    }


def new_record(run_id, started_at, expected_identity):
    return {
        "schema_version": 1,
        "run": {"id": run_id, "started_at": started_at, "finished_at": UNKNOWN},
        "expected_identity": copy.deepcopy(expected_identity),
        "target": dict(empty_identity(), executable_path=UNKNOWN, pid=UNKNOWN, window_id=UNKNOWN),
        "capture_host": {
            "executable_path": UNKNOWN, "executable_sha256": UNKNOWN,
            "bundle_id": UNKNOWN, "pid": UNKNOWN,
        },
        "stages": {
            name: {"status": "not-run", "run_id": run_id, "source": UNKNOWN, "raw_error": UNKNOWN}
            for name in STAGES
        },
        "tests": dict.fromkeys(("executed", "passed", "failed", "skipped"), 0)
        | {"run_id": UNKNOWN, "source": UNKNOWN},
        "screenshot": {
            "path": UNKNOWN, "sha256": UNKNOWN, "backend": UNKNOWN,
            "run_id": UNKNOWN, "source": UNKNOWN,
        },
    }


def record_stage(record, name, status, *, source=UNKNOWN, raw_error=UNKNOWN):
    if name not in STAGES or status not in STATUSES:
        raise ValueError("unknown evidence stage or status")
    record["stages"][name] = {
        "status": status, "run_id": record["run"]["id"],
        "source": source, "raw_error": copy.deepcopy(raw_error),
    }


def _known(value):
    return isinstance(value, str) and bool(value.strip()) and value != UNKNOWN


def _sha256(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def _positive_integer(value):
    return type(value) is int and value > 0


def assess(record, *, run_id, identity):
    """Compare to the caller's current identity, never just an old report's own expectations."""
    run = record.get("run", {})
    target = record.get("target", {})
    issues = []
    if not _known(run_id) or run.get("id") != run_id:
        issues.append("run does not match the current invocation")
    try:
        started = datetime.fromisoformat(run.get("started_at", ""))
        finished = datetime.fromisoformat(run.get("finished_at", ""))
        if started.utcoffset() is None or finished.utcoffset() is None or finished < started:
            raise ValueError("unknown or inconsistent interval")
    except (TypeError, ValueError):
        issues.append("run interval is unknown, inconsistent or lacks a timezone")
    if record.get("schema_version") != 1 or record.get("expected_identity") != identity:
        issues.append("schema or expected identity differs from the current request")
    sources = identity.get("source_sha256", {})
    if not sources or not all(_known(name) and _sha256(digest) for name, digest in sources.items()) or target.get("source_sha256") != sources:
        issues.append("source hashes are unknown or mismatched")
    for field in ("executable_sha256", "fixture_sha256"):
        if not _sha256(identity.get(field)) or target.get(field) != identity[field]:
            issues.append(f"{field} is unknown or mismatched")
    if not _known(identity.get("bundle_id")) or target.get("bundle_id") != identity["bundle_id"]:
        issues.append("bundle identity is unknown or mismatched")
    if identity.get("kind") not in ("development-host", "packaged-app") or target.get("kind") != identity["kind"]:
        issues.append("target kind is unknown or mismatched")
    current = not issues

    def passed(name):
        stage = record.get("stages", {}).get(name, {})
        return stage.get("status") == "passed" and stage.get("run_id") == run_id and _known(stage.get("source"))

    counts = record.get("tests", {})
    numbers = [counts.get(field) for field in ("executed", "passed", "failed", "skipped")]
    tests_passed = (
        all(type(number) is int and number >= 0 for number in numbers)
        and numbers[0] > 0 and numbers[0] == numbers[1] and numbers[2:] == [0, 0]
        and counts.get("run_id") == run_id and _known(counts.get("source"))
        and passed("test-execution")
    )
    required = ("build", "host-ready", "fixture-ready", "internal-scene-tree")
    missing = [name for name in required if not passed(name)]
    scene = current and not missing and tests_passed
    capture_host = record.get("capture_host", {})
    capture_identified = (
        _known(capture_host.get("executable_path"))
        and _sha256(capture_host.get("executable_sha256"))
        and _positive_integer(capture_host.get("pid"))
    )
    window_identified = _positive_integer(target.get("pid")) and _positive_integer(target.get("window_id"))
    screenshot = record.get("screenshot", {})
    windowserver = (
        scene and target.get("kind") == "packaged-app" and capture_identified and window_identified
        and passed("screenshot") and screenshot.get("backend") == "windowserver"
        and screenshot.get("run_id") == run_id and _known(screenshot.get("path"))
        and _sha256(screenshot.get("sha256")) and _known(screenshot.get("source"))
    )
    return {
        "current_identity_matches": current,
        "scene_execution_eligible": scene,
        "external_ax_eligible": current and passed("host-ready") and passed("external-ax") and capture_identified and window_identified,
        "product_windowserver_capture_eligible": windowserver,
        "product_ui_acceptance": "not-assessed; requires separate interaction and model visual review",
        "identity_issues": issues,
        "missing_scene_stages": missing,
        "tests_passed": tests_passed,
    }
