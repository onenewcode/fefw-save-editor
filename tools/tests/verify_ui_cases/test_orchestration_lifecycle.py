"""Scenario lifecycle, native failures, and backend availability regressions."""

from .common import *  # noqa: F403
from .orchestration_base import OrchestrationBase
from .test_harnesses import TestDriver, TestOracle, covered_plan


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
        self.assertEqual(
            len(report["unselected_scenarios"]), len(verify.default_scenarios())
        )
        self.assertTrue(
            all(
                row["status"] == "not_verified"
                for row in report["unselected_scenarios"]
            )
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
        self.configure_driver = lambda driver: setattr(
            driver, "capture_size", (640, 480)
        )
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
        with self.assertRaisesRegex(
            verify.VerificationError, "inside the fixture source"
        ):
            self.run_report()
        self.assertFalse((self.source / "reports").exists())
