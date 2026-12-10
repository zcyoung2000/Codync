"""Synthetic contracts only. Never launches a real Host, UI, compiler or capture tool."""
import copy
from contextlib import redirect_stdout
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import ui_evidence as evidence

SPEC = importlib.util.spec_from_file_location("bot_evidence_entry", Path(__file__).with_name("bot-persistence-qa.py"))
qa = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(qa)
RUN = "synthetic-current-run"
IDENTITY = {
    "kind": "packaged-app", "source_sha256": {"fixture.rs": "a" * 64},
    "executable_sha256": "b" * 64, "bundle_id": "dev.test.synthetic",
    "fixture_sha256": "c" * 64,
}


def observed_record():
    record = evidence.new_record(RUN, "2026-12-06T10:00:00+08:00", IDENTITY)
    record["run"]["finished_at"] = "2026-12-06T10:00:01+08:00"
    record["target"].update(copy.deepcopy(IDENTITY), executable_path="/synthetic/app", pid=42, window_id=43)
    record["capture_host"].update(executable_path="/synthetic/capture", executable_sha256="d" * 64, pid=44)
    for stage in evidence.STAGES:
        evidence.record_stage(record, stage, "passed", source="synthetic-observation.json")
    record["tests"].update(executed=1, passed=1, failed=0, skipped=0, run_id=RUN, source="synthetic-junit.xml")
    record["screenshot"].update(path="/synthetic/not-a-real-image.png", sha256="e" * 64, backend="windowserver", run_id=RUN, source="synthetic-capture.json")
    return record


def assess(record, **kwargs):
    return evidence.assess(record, run_id=kwargs.get("run_id", RUN), identity=kwargs.get("identity", IDENTITY))


class EvidenceContracts(unittest.TestCase):
    def test_default_record_never_claims_execution_or_acceptance(self):
        record = evidence.new_record(RUN, "2026-12-06T10:00:00+08:00", evidence.empty_identity())
        self.assertTrue(all(stage["status"] == "not-run" for stage in record["stages"].values()))
        result = assess(record)
        for key in ("current_identity_matches", "scene_execution_eligible", "external_ax_eligible", "product_windowserver_capture_eligible"):
            self.assertFalse(result[key])

    def test_well_formed_synthetic_declarations_only_establish_eligibility(self):
        result = assess(observed_record())
        self.assertTrue(result["scene_execution_eligible"])
        self.assertTrue(result["external_ax_eligible"])
        self.assertTrue(result["product_windowserver_capture_eligible"])
        self.assertIn("not-assessed", result["product_ui_acceptance"])

    def test_old_run_is_not_current_even_if_self_consistent(self):
        result = assess(observed_record(), run_id="a-new-invocation")
        self.assertFalse(result["current_identity_matches"])
        self.assertFalse(result["product_windowserver_capture_eligible"])

    def test_old_source_fixture_bundle_or_executable_is_rejected(self):
        for field, value in (("source_sha256", {"fixture.rs": "f" * 64}), ("fixture_sha256", "f" * 64), ("executable_sha256", "f" * 64), ("bundle_id", "dev.test.old")):
            with self.subTest(field=field):
                record = observed_record()
                record["target"][field] = value
                self.assertFalse(assess(record)["current_identity_matches"])
                self.assertFalse(assess(record)["product_windowserver_capture_eligible"])

    def test_old_report_cannot_override_the_callers_current_identity(self):
        identity = copy.deepcopy(IDENTITY)
        identity["fixture_sha256"] = "f" * 64
        self.assertFalse(assess(observed_record(), identity=identity)["current_identity_matches"])

    def test_png_existence_does_not_identify_its_backend(self):
        for backend in ("unknown", "in-process", "unrecognized-backend"):
            with self.subTest(backend=backend):
                record = observed_record()
                record["screenshot"].update(backend=backend, exists=True)
                self.assertFalse(assess(record)["product_windowserver_capture_eligible"])

    def test_old_screenshot_is_not_rebound_to_the_new_run(self):
        record = observed_record()
        record["screenshot"]["run_id"] = "old-fixture-run"
        self.assertFalse(assess(record)["product_windowserver_capture_eligible"])

    def test_internal_accessibility_never_implies_external_ax(self):
        record = observed_record()
        evidence.record_stage(record, "external-ax", "unknown", raw_error="AX surface unresolved")
        result = assess(record)
        self.assertTrue(result["scene_execution_eligible"])
        self.assertFalse(result["external_ax_eligible"])
        self.assertTrue(result["product_windowserver_capture_eligible"])

    def test_build_without_native_host_or_fixture_readiness_is_not_a_scene_run(self):
        for stage in ("host-ready", "fixture-ready", "internal-scene-tree"):
            with self.subTest(stage=stage):
                record = observed_record()
                evidence.record_stage(record, stage, "unknown")
                self.assertFalse(assess(record)["scene_execution_eligible"])

    def test_zero_skipped_failed_or_unknown_tests_are_never_passing(self):
        for counts in ((0, 0, 0, 0), (1, 0, 0, 1), (1, 0, 1, 0), ("unknown", "unknown", "unknown", "unknown")):
            with self.subTest(counts=counts):
                record = observed_record()
                record["tests"].update(zip(("executed", "passed", "failed", "skipped"), counts))
                self.assertFalse(assess(record)["scene_execution_eligible"])
        record = observed_record()
        evidence.record_stage(record, "test-execution", "not-run")
        self.assertFalse(assess(record)["scene_execution_eligible"])

    def test_unknown_capture_identity_does_not_prove_external_ax_or_capture(self):
        record = observed_record()
        record["capture_host"]["pid"] = "unknown"
        result = assess(record)
        self.assertFalse(result["external_ax_eligible"])
        self.assertFalse(result["product_windowserver_capture_eligible"])

    def test_development_host_is_not_the_packaged_product(self):
        record = observed_record()
        identity = copy.deepcopy(IDENTITY)
        identity["kind"] = "development-host"
        record["target"]["kind"] = identity["kind"]
        record["expected_identity"] = identity
        self.assertTrue(assess(record, identity=identity)["scene_execution_eligible"])
        self.assertFalse(assess(record, identity=identity)["product_windowserver_capture_eligible"])

    def test_unknowns_raw_errors_and_extensions_survive_without_mutation(self):
        record = observed_record()
        error = {"message": "No content produced (neither AX tree nor screenshot succeeded)", "code": "unknown"}
        evidence.record_stage(record, "external-ax", "failed", source="existing-log-fragment", raw_error=error)
        record["capture_host"]["bundle_id"] = "unknown"
        record["future_field"] = {"unclassified": "unknown"}
        before = copy.deepcopy(record)
        assess(record)
        self.assertEqual(record, before)
        self.assertEqual(json.loads(json.dumps(record)), before)
        error["message"] = "caller changed its own object"
        self.assertNotEqual(record["stages"]["external-ax"]["raw_error"], error)

    def test_stage_provenance_and_known_time_are_required(self):
        for field, value in (("run_id", "old-run"), ("source", "unknown")):
            record = observed_record()
            record["stages"]["host-ready"][field] = value
            self.assertFalse(assess(record)["scene_execution_eligible"])
        record = observed_record()
        record["run"]["started_at"] = "2026-12-06T10:00:00"
        self.assertFalse(assess(record)["current_identity_matches"])

    def test_unknown_stage_or_status_is_rejected(self):
        for name, status in (("permissions-granted", "passed"), ("build", "success")):
            with self.assertRaises(ValueError):
                evidence.record_stage(observed_record(), name, status)

    def test_unfinished_or_reversed_intervals_are_not_current_acceptance(self):
        for finished in ("unknown", "2026-12-06T09:59:59+08:00"):
            record = observed_record()
            record["run"]["finished_at"] = finished
            self.assertFalse(assess(record)["scene_execution_eligible"])


class BotEntryEvidenceContracts(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="contract-", dir=qa.ROOT / ".nsh/validation-ui-evidence")
        self.addCleanup(self.directory.cleanup)
        self.output = Path(self.directory.name)
        self.report = {}

    def run_stage(self, callback):
        with patch.object(qa, "ui_input_identity", return_value=(evidence.empty_identity(), {})), patch.object(qa.subprocess, "Popen", side_effect=AssertionError("real process forbidden")), patch.object(qa.subprocess, "run", side_effect=callback):
            qa.run_ui_stage(Path("/synthetic/nsh"), "cancel", self.output, self.report)

    def test_input_hashes_are_snapshots_not_observed_binary_identity(self):
        inputs = {"nsh-client/src/lib.rs": "synthetic Rust input", qa.ENTRY: "synthetic test input", "nsh-client/nsh.json": '{"id":"dev.test.expected"}', "nsh-client/fixtures/bot-persistence.json": '{"fixture":"synthetic"}'}
        for relative, content in inputs.items():
            target = self.output / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(content)
        with patch.object(qa, "ROOT", self.output):
            identity, errors = qa.ui_input_identity()
        for relative, content in inputs.items():
            self.assertEqual(identity["source_sha256"][relative], qa.hashlib.sha256(content.encode()).hexdigest())
        self.assertEqual(identity["fixture_sha256"], identity["source_sha256"]["nsh-client/fixtures/bot-persistence.json"])
        self.assertEqual(identity["bundle_id"], "dev.test.expected")
        self.assertEqual(identity["executable_sha256"], "unknown")
        self.assertEqual(identity["source_sha256"]["nsh-client/src/chat_ui.rs"], "unknown")
        self.assertIn("nsh-client/src/chat_ui.rs", errors)

    def test_exact_junit_success_does_not_infer_uninstrumented_stages(self):
        def runner(command, **kwargs):
            junit = Path(command[command.index("--junit") + 1])
            junit.write_text(f'<testsuite><testcase name="{qa.STAGES["cancel"]}"/></testsuite>')
            kwargs["stdout"].write("synthetic runner output only\n")
            return SimpleNamespace(returncode=0)

        self.run_stage(runner)
        record = self.report["uiEvidence"]["cancel"]
        self.assertEqual(record["stages"]["test-execution"]["status"], "passed")
        self.assertEqual(record["tests"]["executed"], 1)
        for stage in evidence.STAGES[:-1]:
            self.assertEqual(record["stages"][stage]["status"], "unknown")
        self.assertFalse(record["assessment"]["scene_execution_eligible"])
        self.assertEqual(record["target"]["executable_sha256"], "unknown")
        self.assertEqual(record["screenshot"]["backend"], "unknown")

    def test_timeout_preserves_raw_output_without_guessing_a_failure_stage(self):
        raw = "built the development host for macOS (15m 41s)\n"

        def runner(command, **kwargs):
            kwargs["stdout"].write(raw)
            raise subprocess.TimeoutExpired(command, 180)

        with self.assertRaises(subprocess.TimeoutExpired):
            self.run_stage(runner)
        record = self.report["uiEvidence"]["cancel"]
        self.assertEqual(record["stages"]["build"]["status"], "unknown")
        self.assertEqual(record["stages"]["host-ready"]["status"], "unknown")
        self.assertEqual(record["stages"]["test-execution"]["status"], "unknown")
        self.assertEqual(record["runner"]["status"], "failed")
        self.assertEqual(record["stages"]["test-execution"]["raw_error"]["runner_output"], raw)
        self.assertFalse(record["assessment"]["tests_passed"])

    def test_zero_junit_tests_is_a_recorded_failure(self):
        def runner(command, **kwargs):
            Path(command[command.index("--junit") + 1]).write_text('<testsuite tests="0"/>')
            return SimpleNamespace(returncode=0)

        with self.assertRaisesRegex(RuntimeError, "exactly one"):
            self.run_stage(runner)
        record = self.report["uiEvidence"]["cancel"]
        self.assertEqual(record["stages"]["test-execution"]["status"], "unknown")
        self.assertEqual(record["runner"]["status"], "failed")
        self.assertFalse(record["assessment"]["tests_passed"])

    def test_fixture_setup_failure_retains_all_not_run_ui_records(self):
        with patch.object(qa, "validate_environment"), patch.object(qa, "IsolatedHost"), patch.object(qa, "load_fixture", return_value={}), patch.object(qa, "ui_input_identity", return_value=(evidence.empty_identity(), {})), patch.object(qa.tempfile, "mkdtemp", return_value=str(self.output)), patch.dict(qa.os.environ, NSH_REAL_HOME="/synthetic"), patch.object(qa, "exercise", side_effect=RuntimeError("synthetic fixture setup failure")), patch.object(qa.subprocess, "Popen", side_effect=AssertionError("process forbidden")), patch.object(qa.subprocess, "run", side_effect=AssertionError("runner forbidden")):
            with self.assertRaises(SystemExit):
                qa.main(["--run-ui"])
        report = json.loads((self.output / "report.json").read_text())
        self.assertEqual(report["failureDetail"], "synthetic fixture setup failure")
        self.assertEqual(set(report["uiEvidence"]), set(qa.STAGES))
        for record in report["uiEvidence"].values():
            self.assertTrue(all(stage["status"] == "not-run" for stage in record["stages"].values()))
            self.assertEqual(record["run"]["finished_at"], "unknown")

    def test_default_plan_keeps_the_execution_gate(self):
        with patch.object(qa.subprocess, "Popen", side_effect=AssertionError("process forbidden")), patch.object(qa.subprocess, "run", side_effect=AssertionError("runner forbidden")), redirect_stdout(io.StringIO()) as output:
            qa.main([])
        self.assertIn("plan_only", json.loads(output.getvalue())["execution"])


if __name__ == "__main__":
    unittest.main()
