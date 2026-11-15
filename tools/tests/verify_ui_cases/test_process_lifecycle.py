"""Owned-process exit and cleanup regressions."""

from .common import *  # noqa: F403
from .process_harnesses import NativeObservationHarness
from .test_harnesses import covered_plan


@unittest.skipUnless(  # noqa: F405
    verify.HAS_SAFE_DIR_FD,  # noqa: F405
    "requires descriptor-relative nofollow support",
)
class NativeProcessExitTests(TemporaryTree):  # noqa: F405
    def run_report(self, *, exit_stage=None, exit_code=-11, configure_process=None):
        plan = self.root / "plan.json"
        verify.write_json(  # noqa: F405
            plan,
            covered_plan(
                [
                    {"id": "scene", "session": "loaded", "expect_text": ["Scene"]}
                ]
            ),
        )
        options = verify.Options(  # noqa: F405
            fixture_dir=self.source,
            app_bin=Path(sys.executable),  # noqa: F405
            output_dir=self.root / "reports",
            scenario_plan=plan,
            settle=0,
        )

        def factory(commands):
            driver = NativeObservationHarness(commands)
            driver.exit_stage = exit_stage
            driver.exit_code = exit_code
            if configure_process is not None:
                original_launch = driver.launch

                def launch(*args):
                    original_launch(*args)
                    configure_process(driver.process)

                driver.launch = launch
            self.driver = driver
            return driver

        with redirect_stdout(io.StringIO()):  # noqa: F405
            # Use the real per-image oracle over an explicitly synthetic checkerboard.
            return verify.run_verification(options, driver_factory=factory)  # noqa: F405

    def test_crash_during_ocr_fails_the_last_scene(self):
        report = self.run_report(exit_stage="after_ocr")
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual(report["scenarios"][0]["status"], "failed")
        self.assertTrue(report["scenarios"][0]["visual_heuristics"]["rational"])
        self.assertEqual(report["commands"][-1]["action"], "unexpected_process_exit")
        self.assertEqual(report["commands"][-1]["returncode"], -11)
        self.assertIsNone(self.driver.log)

    def test_exit_after_last_observation_fails_the_overall_run(self):
        for exit_code in (-11, 0, 7):
            with self.subTest(exit_code=exit_code):
                report = self.run_report(
                    exit_stage="after_validation", exit_code=exit_code
                )
                self.assertEqual(report["scenarios"][0]["status"], "passed")
                self.assertEqual((report["status"], report["exit_code"]), ("failed", 1))
                self.assertTrue(report["errors"])
                self.assertEqual(
                    report["commands"][-1]["action"], "unexpected_process_exit"
                )
                self.assertEqual(report["commands"][-1]["returncode"], exit_code)

    def test_normal_runner_cleanup_records_actual_termination(self):
        report = self.run_report()
        self.assertEqual(report["exit_code"], 0)
        cleanup = report["commands"][-1]
        self.assertEqual(cleanup["action"], "runner_process_cleanup")
        self.assertTrue(cleanup["terminate_requested"])
        self.assertFalse(cleanup["kill_requested"])
        self.assertEqual(cleanup["returncode"], -15)

    def test_abnormal_exit_during_runner_cleanup_is_a_failure(self):
        def configure(process):
            def wait(timeout):
                process.returncode = -11
                return -11

            process.wait = wait

        report = self.run_report(configure_process=configure)
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual(report["commands"][-1]["returncode"], -11)
        self.assertIn("exited abnormally", report["errors"][0])

    def test_forced_kill_is_recorded_and_does_not_pass(self):
        def configure(process):
            calls = 0

            def wait(timeout):
                nonlocal calls
                calls += 1
                if calls == 1:
                    raise subprocess.TimeoutExpired("test-double", timeout)  # noqa: F405
                return process.returncode

            def kill():
                process.returncode = -9

            process.wait = wait
            process.kill = kill

        report = self.run_report(configure_process=configure)
        self.assertEqual(report["exit_code"], 1)
        cleanup = report["commands"][-1]
        self.assertTrue(cleanup["kill_requested"])
        self.assertEqual(cleanup["terminate_timeout_seconds"], 5)
        self.assertEqual(cleanup["returncode"], -9)
        self.assertIn("forced kill", report["errors"][0])
