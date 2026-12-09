import argparse
import json
from pathlib import Path
import subprocess
import sys
import xml.etree.ElementTree as ET


def main():
    parser = argparse.ArgumentParser(description="Run every TSX suite in its own app manifest context.")
    parser.add_argument("--nsh", default=str(Path.home() / ".local/bin/nsh"))
    parser.add_argument("--out", default=".nsh/validation-library-io/full-suite")
    options = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    output = (root / options.out).resolve()
    output.mkdir(parents=True, exist_ok=True)
    headless = {"tests/workflow-collection/ModelAndGestures.test.tsx", "tests/workflow-links/Model.test.tsx"}
    files = sorted(path for path in (root / "tests").rglob("*")
                   if (path.name.endswith(".test.ts") or path.name.endswith(".test.tsx"))
                   and ".nsh" not in path.relative_to(root).parts)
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
        with (output / f"{name}.log").open("w") as log:
            try:
                completed = subprocess.run(command, cwd=context, stdout=log, stderr=subprocess.STDOUT, timeout=600)
                code = completed.returncode
            except subprocess.TimeoutExpired:
                code = 124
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
    return int(totals["failed_commands"] != 0 or totals["failed"] != 0)


if __name__ == "__main__":
    sys.exit(main())
