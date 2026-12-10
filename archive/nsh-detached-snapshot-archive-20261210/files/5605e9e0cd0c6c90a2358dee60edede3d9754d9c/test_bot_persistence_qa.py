"""Fixture orchestration contracts only: no real Host, NSH runner or UI launched."""
import copy
import importlib.util
import io
import json
from contextlib import redirect_stdout
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("bot_persistence_qa", Path(__file__).with_name("bot-persistence-qa.py"))
qa = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(qa)


class ControlledHost:
    def __init__(self):
        self.workspace = Path("/isolated/workspace")
        self.bots = {"unrelated": {"id": "unrelated", "name": "Other fixture Bot"}}
        self.starts = 0
        self.running = False
        self.methods = []
        self.reset_on_restart = False

    def start(self):
        self.starts += 1
        self.running = True
        if self.starts == 2 and self.reset_on_restart:
            self.bots["fixture"]["description"] = "not persisted"

    def stop(self):
        self.running = False

    def api(self, method, body):
        self.methods.append(method)
        if method == "hello":
            return {"version": "controlled-fixture-not-a-real-Host"}
        if method == "createBot":
            bot = dict(body, id="fixture")
            self.bots["fixture"] = bot
            return {"bot": bot}
        if method == "deleteBot":
            self.bots.pop(body["botId"], None)
            return {}
        raise AssertionError(f"unexpected API method {method}")

    def roster(self):
        return copy.deepcopy(self.bots)


class BotPersistenceEntryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = qa.load_fixture()
        self.host = ControlledHost()
        self.stages = []

    def run_ui(self, stage):
        self.stages.append(stage)
        if stage == "save":
            self.host.bots["fixture"].update(name=self.fixture["savedName"], description=self.fixture["savedInstructions"])

    def test_default_plan_never_starts_a_host_ui_or_build(self):
        with patch.object(qa.subprocess, "Popen", side_effect=AssertionError("unexpected process")), patch.object(qa.subprocess, "run", side_effect=AssertionError("unexpected runner")), redirect_stdout(io.StringIO()) as output:
            qa.main([])
        result = json.loads(output.getvalue())
        self.assertIn("plan_only", result["execution"])
        self.assertNotIn("HostFlow.test.tsx", output.getvalue())

    def test_stage_filters_match_only_the_bot_entry_declarations(self):
        source = (qa.ROOT / qa.ENTRY).read_text()
        names = re.findall(r'test\("([^\"]+)"', source)
        self.assertEqual(list(qa.STAGES.values()), names)
        self.assertNotIn("HostFlow", source)
        for stage in qa.STAGES:
            command = qa.ui_command("/isolated/nsh", stage)
            self.assertEqual(command[2], qa.ENTRY)
            self.assertEqual(command[command.index("--filter") + 1], qa.STAGES[stage])
        legacy = (qa.ROOT / "tools/native-host-qa.py").read_text()
        self.assertNotIn("BotPersistence.test.tsx", legacy)
        self.assertNotIn("botSettingsRestartUiRun", legacy)

    def test_controlled_stage_order_restart_and_target_only_cleanup(self):
        report = qa.exercise(self.host, self.run_ui, self.fixture)
        self.assertEqual(self.stages, ["cancel", "save", "restart"])
        self.assertEqual(self.host.starts, 2)
        self.assertEqual(report["stages"], dict.fromkeys(qa.STAGES, "passed"))
        self.assertEqual(report["restartDataReadback"], "passed")
        self.assertIn("unconfirmed", report["permissionPersistence"])
        self.assertEqual(set(self.host.bots), {"unrelated"})
        self.assertFalse(self.host.running)
        self.assertEqual(self.host.methods, ["hello", "createBot", "deleteBot"])

    def test_cancel_mutation_is_rejected_before_save_or_restart(self):
        def mutate_cancel(stage):
            self.stages.append(stage)
            self.host.bots["fixture"]["description"] = "unexpected write"

        report = {}
        with self.assertRaisesRegex(AssertionError, "cancel changed"):
            qa.exercise(self.host, mutate_cancel, self.fixture, report)
        self.assertEqual(self.stages, ["cancel"])
        self.assertEqual(report["stages"]["save"], "not_run")
        self.assertEqual(set(self.host.bots), {"unrelated"})
        self.assertFalse(self.host.running)

    def test_nonpersisted_restart_data_is_not_accepted(self):
        self.host.reset_on_restart = True
        with self.assertRaisesRegex(AssertionError, "after Host restart"):
            qa.exercise(self.host, self.run_ui, self.fixture)
        self.assertEqual(self.stages, ["cancel", "save"])
        self.assertFalse(self.host.running)

    def test_failed_ui_stops_once_and_preserves_partial_stage_result(self):
        report = {}

        def fail_save(stage):
            self.stages.append(stage)
            if stage == "save":
                raise RuntimeError("controlled UI failure; not a real UI attempt")

        with self.assertRaisesRegex(RuntimeError, "controlled UI failure"):
            qa.exercise(self.host, fail_save, self.fixture, report)
        self.assertEqual(self.stages, ["cancel", "save"])
        self.assertEqual(report["stages"], {"cancel": "passed", "save": "failed", "restart": "not_run"})
        self.assertFalse(self.host.running)
        self.assertEqual(set(self.host.bots), {"unrelated"})

    def test_production_and_nonloopback_environments_are_rejected(self):
        environment = {"HOME": str(qa.ROOT / ".nsh/validation-native/contract-only-home"), "CODYNC_HOME": str(qa.ROOT / ".nsh/validation-native/contract-only-home/.codync"), "CODYNC_PORT": "43210", "CODYNC_URL": "http://127.0.0.1:43210", "CODYNC_DISABLE_ACCOUNT_BOOTSTRAP": "1", "CODYNC_CLOUD": "off"}
        qa.validate_environment(environment)
        for changed in ({"HOME": "/Users/Henry"}, {"CODYNC_URL": "https://example.com"}, {"CODYNC_CLOUD": "on"}, {"CODYNC_PORT": "0"}):
            with self.assertRaises(ValueError):
                qa.validate_environment(dict(environment, **changed))

    def test_zero_skipped_or_wrong_ui_test_cannot_pass(self):
        name = qa.STAGES["cancel"]
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "result.xml"
            for xml in ('<testsuite tests="0"/>', '<testsuite><testcase name="other"/></testsuite>', f'<testsuite><testcase name="{name}"><skipped/></testcase></testsuite>', f'<testsuite><testcase name="{name}"><failure/></testcase></testsuite>'):
                report.write_text(xml)
                with self.assertRaises(RuntimeError):
                    qa.verify_ui_report(report, "cancel")
            report.write_text(f'<testsuite><testcase name="{name}"/></testsuite>')
            qa.verify_ui_report(report, "cancel")


if __name__ == "__main__":
    unittest.main()
