"""Native driver capability, window discovery, and owned-process lifecycle regressions."""

import io
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

import ui_verification as verify
from ui_verification.driver import NativeX11Driver
from ui_verification.models import HAS_SAFE_DIR_FD

from .common import TemporaryTree
from .harnesses import TestOracle, covered_plan
from .process_harnesses import NativeHarness, NativeObservationHarness


class NativeDriverTests(unittest.TestCase):
    def test_unsupported_platform_and_missing_tools_are_not_verified(self):
        driver = NativeX11Driver(verify.Commands())
        with mock.patch.object(sys, "platform", "win32"):
            with self.assertRaises(verify.NotVerified):
                driver.preflight()
        with (
            mock.patch.object(sys, "platform", "linux"),
            mock.patch.dict(os.environ, {"DISPLAY": ":123"}),
            mock.patch.object(shutil, "which", return_value=None),
        ):
            with self.assertRaisesRegex(verify.NotVerified, "xdotool, import, tesseract"):
                driver.preflight()

    def test_activation_of_another_window_prevents_input(self):
        commands = mock.Mock(spec=verify.Commands)
        commands.run.side_effect = ["", "999"]
        driver = NativeX11Driver(commands)
        driver.window_id = "100"
        window = {"width": 1280, "height": 840}
        with mock.patch.object(driver, "inspect_window", return_value=window):
            with self.assertRaisesRegex(verify.VerificationError, "did not become active"):
                driver.action({"kind": "click", "x": 0.5, "y": 0.5})
        self.assertEqual(commands.run.call_count, 2)

    def test_existing_capture_is_never_reused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "stale.png"
            path.write_bytes(b"stale")
            commands = mock.Mock(spec=verify.Commands)
            driver = NativeX11Driver(commands)
            with mock.patch.object(driver, "inspect_window", return_value={}):
                with self.assertRaisesRegex(
                    verify.VerificationError,
                    "reuse an existing screenshot",
                ):
                    driver.capture(path)
            commands.run.assert_not_called()
            self.assertEqual(path.read_bytes(), b"stale")

    def test_ocr_combines_layouts_and_falls_back_for_text_targets(self):
        commands = mock.Mock(spec=verify.Commands)
        driver = NativeX11Driver(commands)
        path = Path("capture.png")
        driver._invoke = mock.Mock(  # noqa: SLF001
            side_effect=["sparse\n", "Open Folder\n", "sparse tsv", "page tsv"]
        )

        self.assertEqual(
            driver.read_text(path, "eng"),
            "sparse\n\nOpen Folder\n",
        )
        with mock.patch(
            "ui_verification.native_ocr.locate_text_matches",
            side_effect=[
                verify.VerificationError("not in sparse layout"),
                {"chosen": {"bounds": [10, 20, 30, 10]}},
            ],
        ):
            located = driver.locate_text(path, "eng", "Open Folder", "contains", 0)
        self.assertEqual(located["psm"], "3")
        calls = driver._invoke.call_args_list
        self.assertEqual(calls[-2].args[1][-3:], ["--psm", "11", "tsv"])
        self.assertEqual(calls[-1].args[1][-3:], ["--psm", "3", "tsv"])


@unittest.skipUnless(
    HAS_SAFE_DIR_FD,
    "requires descriptor-relative nofollow support",
)
class NativeWindowFailureTests(TemporaryTree):
    def test_window_errors_produce_failed_report_and_owned_process_cleanup(self):
        for failure in (
            "no_match",
            "ambiguous",
            "wrong_pid",
            "wrong_title",
            "bad_geometry",
            "command_failed",
        ):
            with self.subTest(failure=failure):
                plan = self.root / "plan.json"
                verify.write_json(
                    plan,
                    covered_plan(
                        [
                            {
                                "id": "scene",
                                "session": "loaded",
                                "expect_text": ["Scene"],
                            }
                        ]
                    ),
                )
                options = verify.Options(
                    fixture_dir=self.source,
                    app_bin=Path(sys.executable),
                    output_dir=self.root / "reports",
                    scenario_plan=plan,
                    settle=0,
                    timeout=0.001,
                )
                instances = []

                def driver_factory(commands):
                    driver = NativeHarness(commands)
                    instances.append(driver)
                    return driver

                def command(arguments, **kwargs):
                    operation = arguments[1]
                    code, output, errors = 0, "", ""
                    if operation == "search":
                        self.assertIn("--all", arguments)
                        if failure == "no_match":
                            code = 1
                        elif failure == "ambiguous":
                            output = "100\n200\n"
                        elif failure == "command_failed":
                            code, errors = 2, "display error"
                        else:
                            output = "100\n"
                    elif operation == "getwindowpid":
                        output = "7" if failure == "wrong_pid" else "54321"
                    elif operation == "getwindowname":
                        output = "Unrelated" if failure == "wrong_title" else "FEFW Save Editor"
                    elif operation == "getwindowgeometry":
                        output = "X=0\nY=0\nWIDTH=1280\n"
                    else:
                        self.fail(f"unexpected native command: {arguments}")
                    return subprocess.CompletedProcess(arguments, code, output, errors)

                with (
                    mock.patch.object(subprocess, "run", side_effect=command),
                    redirect_stdout(io.StringIO()),
                ):
                    report = verify.run_verification(
                        options,
                        driver_factory=driver_factory,
                        oracle_factory=lambda: TestOracle(),
                    )
                self.assertEqual((report["status"], report["exit_code"]), ("failed", 1))
                self.assertEqual(
                    report["scenarios"][0]["status"],
                    "failed",
                    report,
                )
                self.assertTrue(instances[0].owned_process.terminated)
                self.assertIsNone(instances[0].log)
                self.assertTrue(Path(report["artifacts"]["report"]).is_file())


@unittest.skipUnless(
    HAS_SAFE_DIR_FD,
    "requires descriptor-relative nofollow support",
)
class NativeProcessExitTests(TemporaryTree):
    def run_report(self, *, exit_stage=None, exit_code=-11, configure_process=None):
        plan = self.root / "plan.json"
        verify.write_json(
            plan,
            covered_plan([{"id": "scene", "session": "loaded", "expect_text": ["Scene"]}]),
        )
        options = verify.Options(
            fixture_dir=self.source,
            app_bin=Path(sys.executable),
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

        with redirect_stdout(io.StringIO()):
            # Use the real per-image oracle over an explicitly synthetic checkerboard.
            return verify.run_verification(options, driver_factory=factory)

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
                report = self.run_report(exit_stage="after_validation", exit_code=exit_code)
                self.assertEqual(report["scenarios"][0]["status"], "passed")
                self.assertEqual((report["status"], report["exit_code"]), ("failed", 1))
                self.assertTrue(report["errors"])
                self.assertEqual(report["commands"][-1]["action"], "unexpected_process_exit")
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
                    raise subprocess.TimeoutExpired("test-double", timeout)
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
