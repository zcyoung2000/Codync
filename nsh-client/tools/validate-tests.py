import argparse
import json
from pathlib import Path
import subprocess
import sys
import time
from urllib.request import Request, urlopen
import xml.etree.ElementTree as ET


def start_observation_recorder(root, log_path, log):
    context = root / "tests/artifact-view"
    process = subprocess.Popen(["node", str(context / "recorder.mjs")], cwd=context, stdout=log, stderr=log)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        log.flush()
        if process.poll() is not None:
            raise RuntimeError("Artifact loopback recorder exited before binding")
        if "Artifact observation receiver http://127.0.0.1:18761" in log_path.read_text():
            return process
        time.sleep(0.05)
    process.terminate()
    process.wait(timeout=5)
    raise RuntimeError("Artifact loopback recorder did not report its exact loopback binding")


def stop_observation_recorder(process):
    if process.poll() is not None:
        return
    request = Request("http://127.0.0.1:18761/stop", data=b"", method="POST")
    try:
        with urlopen(request, timeout=2):
            pass
        process.wait(timeout=5)
    except Exception:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)


def main():
    parser = argparse.ArgumentParser(description="Run TSX suites in their app manifest contexts; OS bridge fixtures use their isolated launcher.")
    parser.add_argument("--nsh", default=str(Path.home() / ".local/bin/nsh"))
    parser.add_argument("--out", default=".nsh/validation-library-io/full-suite")
    parser.add_argument("--only", action="append", default=[])
    options = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    output = (root / options.out).resolve()
    output.mkdir(parents=True, exist_ok=True)
    headless = {"tests/workflow-collection/ModelAndGestures.test.tsx", "tests/workflow-links/Model.test.tsx"}
    isolated_fixture = {
        "tests/native-library-os-bridge/Read.test.tsx",
        "tests/native-library-os-bridge/CorruptArtifact.test.tsx",
        "tests/native-library-os-bridge/CorruptFile.test.tsx",
    }
    files = sorted(path for path in (root / "tests").rglob("*")
                   if (path.name.endswith(".test.ts") or path.name.endswith(".test.tsx"))
                   and ".nsh" not in path.relative_to(root).parts
                   and str(path.relative_to(root)) not in isolated_fixture
                   and (not options.only or str(path.relative_to(root)) in options.only))
    results = []
    for path in files:
        relative = str(path.relative_to(root))
        context = path.parent
        while not (context / "nsh.json").is_file():
            if context == root:
                raise RuntimeError(f"No app manifest for {relative}")
            context = context.parent
        for directory in (context, context.parent, root, root.parent):
            (directory / ".nsh/validation-tsx").mkdir(parents=True, exist_ok=True)
        name = relative.replace("/", "__")
        report = output / f"{name}.xml"
        command = [options.nsh, "test", str(path.relative_to(context)), "--junit", str(report)]
        if relative not in headless:
            command.extend(["--target", "macos"])
        log_path = output / f"{name}.log"
        recorder = None
        with log_path.open("w") as log:
            try:
                if relative == "tests/artifact-view/Observation.test.tsx":
                    recorder = start_observation_recorder(root, log_path, log)
                completed = subprocess.run(command, cwd=context, stdout=log, stderr=subprocess.STDOUT, timeout=600)
                code = completed.returncode
                if recorder is not None:
                    with urlopen("http://127.0.0.1:18761/records", timeout=2) as response:
                        records = json.loads(response.read())
                    (output / "artifact-observation-records.json").write_text(json.dumps(records, indent=2) + "\n")
                    paths = [record["path"] for record in records]
                    if "/control" not in paths or "/positive-nested-case-20261207" not in paths \
                            or "/negative-nested-case-20261207" in paths:
                        code = 1
            except subprocess.TimeoutExpired:
                code = 124
            except Exception as error:
                log.write(f"validation harness error: {error}\n")
                code = 125
            finally:
                if recorder is not None:
                    stop_observation_recorder(recorder)
        cases = ET.parse(report).getroot().findall(".//testcase") if report.exists() else []
        failures = sum(case.find("failure") is not None or case.find("error") is not None for case in cases)
        skipped = sum(case.find("skipped") is not None for case in cases)
        result = {"suite": relative, "cwd": str(context), "command": command, "exit": code,
                  "tests": len(cases), "passed": len(cases) - failures - skipped, "failed": failures, "skipped": skipped}
        results.append(result)
        (output / "results.json").write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n")
        print(f"{len(results)}/{len(files)} {relative}: exit={code} passed={result['passed']} failed={failures} skipped={skipped}", flush=True)
    totals = {key: sum(result[key] for result in results) for key in ("tests", "passed", "failed", "skipped")}
    totals["failed_commands"] = sum(result["exit"] != 0 or result["tests"] == 0 for result in results)
    (output / "summary.json").write_text(json.dumps(totals, indent=2) + "\n")
    print(json.dumps(totals), flush=True)
    print("3 native Library OS bridge suites require tools/nsh-library-os-fixture-host.py; they are excluded here to prevent default-Host access.", flush=True)
    return int(totals["failed_commands"] != 0 or totals["failed"] != 0)


if __name__ == "__main__":
    sys.exit(main())
