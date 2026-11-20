"""Run lifecycle, session isolation, and interrupt regressions for the verifier pipeline."""

import json
import sys
from dataclasses import replace
from pathlib import Path
from unittest import mock

import ui_verification as verify
from ui_verification.adapter_base import PlatformAdapter
from ui_verification.runner_reporting import finalize_report, record_interruption

from .orchestration_base import OrchestrationBase


class OrchestrationLifecycleTests(OrchestrationBase):
    def test_symlinked_fixture_root_passes_source_integrity(self):
        link = self.root / "fixture-link"
        link.symlink_to(self.source, target_is_directory=True)
        self.options = verify.Options(
            fixture_dir=link,
            app_bin=Path(sys.executable),
            output_dir=self.root / "reports_link",
            scenario_plan=self.plan,
            settle=0,
            timeout=0.001,
        )
        report = self.run_report()
        self.assertTrue(report["source_integrity"]["passed"])
        self.assertNotIn(
            "source fixture integrity could not be verified",
            " ".join(report["errors"]),
        )

    def test_explicit_asserted_scene_passes_but_leaves_unselected_scope_unverified(
        self,
    ):
        report = self.run_report()
        self.assertEqual((report["status"], report["exit_code"]), ("passed", 0))
        self.assertEqual(report["backend"], "test-double")
        self.assertTrue(report["scenarios"][0]["assertions"][0]["passed"])
        self.assertTrue(report["not_verified"])
        self.assertEqual(len(report["unselected_scenarios"]), len(verify.default_scenarios()))
        self.assertTrue(
            all(row["status"] == "not_verified" for row in report["unselected_scenarios"])
        )
        self.assertGreaterEqual(self.driver.stops, 2)

    def test_action_failure_stops_observation_and_preserves_attempt(self):
        self.configure_driver = lambda driver: setattr(
            driver, "action_error", verify.VerificationError("input failed")
        )
        report = self.run_report(
            [
                {
                    "id": "scene_one",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [{"kind": "click_text", "value": "Scene One"}],
                },
                {"id": "scene_two", "session": "loaded", "expect_text": ["Scene Two"]},
            ]
        )
        self.assertEqual((report["status"], report["exit_code"]), ("failed", 1))
        self.assertEqual(report["scenarios"][0]["actions"][-1]["status"], "failed")
        self.assertEqual(report["scenarios"][1]["status"], "not_verified")
        self.assertEqual(self.driver.captures, 1)
        self.assertGreaterEqual(self.driver.stops, 2)

    def test_false_window_lookup_cannot_pass(self):
        self.configure_driver = lambda driver: setattr(driver, "window", None)
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertIn("no matching window", report["scenarios"][0]["reason"])
        self.assertEqual(self.driver.captures, 0)
        self.assertGreaterEqual(self.driver.stops, 2)

    def test_missing_capture_cannot_pass_even_when_driver_returns_success(self):
        self.configure_driver = lambda driver: setattr(driver, "missing_capture", True)
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertIn("regular screenshot", report["scenarios"][0]["reason"])
        self.assertFalse(self.oracle.paths)

    def test_capture_must_match_observed_window_dimensions(self):
        self.configure_driver = lambda driver: setattr(driver, "capture_size", (640, 480))
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertIn("do not match", report["scenarios"][0]["reason"])
        self.assertFalse(self.oracle.paths)

    def test_window_replacement_after_ocr_does_not_pass(self):
        def configure(driver):
            driver.finish_observation = lambda: {**driver.window, "id": "200"}

        self.configure_driver = configure
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertIn("window identity", report["scenarios"][0]["reason"])

    def test_missing_backend_capability_is_unverified_without_launch(self):
        self.configure_driver = lambda driver: setattr(
            driver, "preflight_error", verify.NotVerified("X11 unavailable")
        )
        report = self.run_report()
        self.assertEqual((report["status"], report["exit_code"]), ("not_verified", 2))
        self.assertEqual(report["unavailable_reason"], "X11 unavailable")
        self.assertFalse(self.driver.launches)

    def test_fixture_preparation_failure_never_launches_and_keeps_report(self):
        (self.source / "Link").symlink_to(self.root / "nonexistent")
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertFalse(self.driver.launches)
        self.assertIn("link is not allowed", report["errors"][0])
        self.assertTrue(Path(report["artifacts"]["workspace"]).is_dir())

    def test_missing_binary_is_a_failure_without_launch(self):
        self.options = replace(self.options, app_bin=self.root / "missing-binary")
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertFalse(self.driver.launches)
        self.assertIn("not executable", report["errors"][0])

    def test_output_inside_fixture_fails_before_allocating_run(self):
        self.options = replace(self.options, output_dir=self.source / "reports")
        with self.assertRaisesRegex(verify.VerificationError, "inside the fixture source"):
            self.run_report()
        self.assertFalse((self.source / "reports").exists())


class OrchestrationSessionTests(OrchestrationBase):
    def test_scenario_language_and_theme_create_isolated_restarts(self):
        report = self.run_report(
            [
                {
                    "id": "english_dark",
                    "session": "loaded",
                    "language": "en-US",
                    "theme": "Dark",
                    "expect_text": ["Scene One"],
                },
                {
                    "id": "chinese_light",
                    "session": "loaded",
                    "language": "zh-CN",
                    "theme": "Light",
                    "expect_text": ["Scene One"],
                },
                {
                    "id": "japanese_dark",
                    "session": "loaded",
                    "language": "ja-JP",
                    "theme": "Dark",
                    "expect_text": ["Scene One"],
                },
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        self.assertEqual(len(self.driver.launches), 3)
        configs = []
        for environment in self.driver.launches:
            app_dir = Path(environment["FEFW_APP_DIR"])
            configs.append(json.loads((app_dir / "config.json").read_text()))
        self.assertEqual(
            [(config["current_language"], config["theme_mode"]) for config in configs],
            [("en-US", "dark"), ("zh-CN", "light"), ("ja-JP", "dark")],
        )
        self.assertEqual(
            [row["ocr_language"] for row in report["scenarios"]],
            ["eng", "chi_sim+eng", "jpn+eng"],
        )

    def test_resize_failure_stops_the_scene(self):
        def resize(width, height):
            raise verify.VerificationError("window manager rejected resize")

        self.configure_driver = lambda driver: setattr(driver, "resize", resize)
        report = self.run_report(
            [
                {
                    "id": "resized",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "window_size": [1000, 720],
                }
            ]
        )
        self.assertEqual(report["exit_code"], 1)
        self.assertIn("rejected resize", report["scenarios"][0]["reason"])

    def test_welcome_and_loaded_sessions_have_separate_configs(self):
        report = self.run_report(
            [
                {"id": "welcome", "session": "welcome", "expect_text": ["Scene One"]},
                {"id": "loaded", "session": "loaded", "expect_text": ["Scene One"]},
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        self.assertEqual(len(self.driver.launches), 2)
        self.assertNotEqual(
            self.driver.launches[0]["FEFW_APP_DIR"],
            self.driver.launches[1]["FEFW_APP_DIR"],
        )
        paths = report["artifacts"]
        for session, language, theme in (
            ("welcome", "en-US", "Dark"),
            ("loaded", "en-US", "Dark"),
        ):
            key = verify.session_environment_key(session, language, theme)
            self.assertTrue(Path(paths["sessions"][key]["config"]).is_file())

    def test_artifact_paths_are_absolute_and_retained_on_failure(self):
        self.configure_driver = lambda driver: setattr(
            driver, "texts", ["unrelated window contents"]
        )
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        artifacts = report["artifacts"]
        paths = [
            artifacts[key]
            for key in (
                "run_directory",
                "report",
                "snapshots",
                "workspace",
                "fixture_manifest",
            )
        ]
        paths += artifacts["process_logs"]
        paths += [report["scenarios"][0][key] for key in ("screenshot", "ocr_text")]
        for path in paths:
            self.assertTrue(Path(path).is_absolute(), path)
            self.assertTrue(Path(path).exists(), path)
        self.assertTrue(report["commands"])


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
        return _report("passed", "passed"), finalize_report

    def test_interrupt_is_recorded_and_never_passes(self):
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
        report, finalize = self.report()
        report["scenarios"][0].update(status="passed")
        report["scenarios"][1].update(status="not_verified", reason="window vanished")
        record_interruption(report)
        finalize(report)

        self.assertEqual(report["scenarios"][0]["status"], "passed")
        self.assertEqual(report["scenarios"][1]["reason"], "window vanished")
        self.assertNotIn("interrupted_environment", report)

    def test_interrupt_during_fixture_preparation_is_reported(self):
        with mock.patch("ui_verification.runner.copy_fixture", side_effect=KeyboardInterrupt):
            report = self.run_report()

        self.assertEqual(report["exit_code"], 2)
        self.assertEqual(report["status"], "not_verified")
        self.assertTrue(report["interrupted"])
        self.assertIn("native verification was interrupted", report["errors"])

    def test_tool_directory_is_removed_after_the_run(self):
        # A stand-in adapter: the base class owns the tool directory and its cleanup.
        adapter = PlatformAdapter()
        probe = adapter.tool_cache / "macos_probe"
        probe.write_text("compiled")
        self.assertTrue(probe.is_file())

        adapter.cleanup_tools()
        self.assertFalse(adapter.tool_cache.exists(), "tool directory must be removed")

        # Cleanup is idempotent: a second call on a missing directory is a no-op.
        adapter.cleanup_tools()
