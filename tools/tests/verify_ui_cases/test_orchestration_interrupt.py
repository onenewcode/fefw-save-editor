"""Interrupted runs must report a status that matches how the process exits."""

from .common import *  # noqa: F403
from .orchestration_base import OrchestrationBase


def _report(*statuses: str) -> dict:
    """The minimal report shape `finalize_report` aggregates."""
    return {
        "errors": [],
        "scenarios": [
            {"id": f"scene{index}", "status": status, "assertions": []}
            for index, status in enumerate(statuses)
        ],
        "function_coverage": {"required_count": 0, "functions": []},
    }


class OrchestrationInterruptTests(OrchestrationBase):
    def report(self):
        from ui_verification.runner_reporting import finalize_report

        return _report("passed", "passed"), finalize_report

    def test_interrupt_is_recorded_and_never_passes(self):
        from ui_verification.runner_interrupt import record_interruption

        report, finalize = self.report()
        # Give one scenario an apparent pass so the aggregate would otherwise be green.
        for scenario in report["scenarios"]:
            scenario["status"] = "passed"
        record_interruption(report, "loaded")
        finalize(report)

        self.assertTrue(report["interrupted"])
        self.assertIn("native verification was interrupted", report["errors"])
        self.assertEqual(report["interrupted_environment"], "loaded")
        self.assertEqual(
            report["exit_code"],
            2,
            "an interrupted run must not exit as a pass",
        )
        self.assertEqual(report["status"], "not_verified")

    def test_completed_scenarios_keep_their_reason(self):
        from ui_verification.runner_interrupt import record_interruption

        report, finalize = self.report()
        report["scenarios"][0].update(status="passed")
        report["scenarios"][1].update(status="not_verified", reason="window vanished")
        record_interruption(report)
        finalize(report)

        self.assertEqual(report["scenarios"][0]["status"], "passed")
        self.assertEqual(report["scenarios"][1]["reason"], "window vanished")
        self.assertNotIn("interrupted_environment", report)

    def test_interrupt_during_fixture_preparation_is_reported(self):
        with mock.patch(
            "ui_verification.runner.copy_fixture", side_effect=KeyboardInterrupt
        ):
            report = self.run_report()

        self.assertEqual(report["exit_code"], 2)
        self.assertEqual(report["status"], "not_verified")
        self.assertTrue(report["interrupted"])
        self.assertIn("native verification was interrupted", report["errors"])

    def test_tool_directory_is_removed_after_the_run(self):
        from ui_verification.adapter_base import PlatformAdapter

        # A stand-in adapter: the base class owns the tool directory and its cleanup.
        adapter = PlatformAdapter()
        probe = adapter.tool_cache / "macos_probe"
        probe.write_text("compiled")
        self.assertTrue(probe.is_file())

        adapter.cleanup_tools()
        self.assertFalse(adapter.tool_cache.exists(), "tool directory must be removed")

        # Cleanup is idempotent: a second call on a missing directory is a no-op.
        adapter.cleanup_tools()
