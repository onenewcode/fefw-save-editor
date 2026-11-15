"""Native driver capability and window-discovery failure regressions."""

from .common import *  # noqa: F403
from .process_harnesses import NativeHarness
from .test_harnesses import TestOracle, covered_plan


class NativeDriverTests(unittest.TestCase):  # noqa: F405
    def test_unsupported_platform_and_missing_tools_are_not_verified(self):
        driver = verify.NativeX11Driver(verify.Commands())  # noqa: F405
        with mock.patch.object(sys, "platform", "win32"):  # noqa: F405
            with self.assertRaises(verify.NotVerified):  # noqa: F405
                driver.preflight()
        with mock.patch.object(sys, "platform", "linux"), mock.patch.dict(  # noqa: F405
            os.environ, {"DISPLAY": ":123"}  # noqa: F405
        ), mock.patch.object(verify.shutil, "which", return_value=None):  # noqa: F405
            with self.assertRaisesRegex(
                verify.NotVerified, "xdotool, import, tesseract"  # noqa: F405
            ):
                driver.preflight()

    def test_activation_of_another_window_prevents_input(self):
        commands = mock.Mock(spec=verify.Commands)  # noqa: F405
        commands.run.side_effect = ["", "999"]
        driver = verify.NativeX11Driver(commands)  # noqa: F405
        driver.window_id = "100"
        window = {"width": 1280, "height": 840}
        with mock.patch.object(driver, "inspect_window", return_value=window):  # noqa: F405
            with self.assertRaisesRegex(
                verify.VerificationError, "did not become active"  # noqa: F405
            ):
                driver.action({"kind": "click", "x": 0.5, "y": 0.5})
        self.assertEqual(commands.run.call_count, 2)

    def test_existing_capture_is_never_reused(self):
        with tempfile.TemporaryDirectory() as directory:  # noqa: F405
            path = Path(directory) / "stale.png"  # noqa: F405
            path.write_bytes(b"stale")
            commands = mock.Mock(spec=verify.Commands)  # noqa: F405
            driver = verify.NativeX11Driver(commands)  # noqa: F405
            with mock.patch.object(driver, "inspect_window", return_value={}):  # noqa: F405
                with self.assertRaisesRegex(
                    verify.VerificationError,  # noqa: F405
                    "reuse an existing screenshot",
                ):
                    driver.capture(path)
            commands.run.assert_not_called()
            self.assertEqual(path.read_bytes(), b"stale")

    def test_ocr_combines_layouts_and_falls_back_for_text_targets(self):
        commands = mock.Mock(spec=verify.Commands)  # noqa: F405
        driver = verify.NativeX11Driver(commands)  # noqa: F405
        path = Path("capture.png")  # noqa: F405
        driver._invoke = mock.Mock(  # noqa: SLF001
            side_effect=["sparse\n", "Open Folder\n", "sparse tsv", "page tsv"]
        )

        self.assertEqual(
            driver.read_text(path, "eng"),
            "sparse\n\nOpen Folder\n",
        )
        with mock.patch(  # noqa: F405
            "ui_verification.native_ocr.locate_text_matches",
            side_effect=[
                verify.VerificationError("not in sparse layout"),  # noqa: F405
                {"chosen": {"bounds": [10, 20, 30, 10]}},
            ],
        ):
            located = driver.locate_text(
                path, "eng", "Open Folder", "contains", 0
            )
        self.assertEqual(located["psm"], "3")
        calls = driver._invoke.call_args_list
        self.assertEqual(calls[-2].args[1][-3:], ["--psm", "11", "tsv"])
        self.assertEqual(calls[-1].args[1][-3:], ["--psm", "3", "tsv"])


@unittest.skipUnless(  # noqa: F405
    verify.HAS_SAFE_DIR_FD,  # noqa: F405
    "requires descriptor-relative nofollow support",
)
class NativeWindowFailureTests(TemporaryTree):  # noqa: F405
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
                verify.write_json(  # noqa: F405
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
                options = verify.Options(  # noqa: F405
                    fixture_dir=self.source,
                    app_bin=Path(sys.executable),  # noqa: F405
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
                        output = (
                            "Unrelated"
                            if failure == "wrong_title"
                            else "FEFW Save Editor"
                        )
                    elif operation == "getwindowgeometry":
                        output = "X=0\nY=0\nWIDTH=1280\n"
                    else:
                        self.fail(f"unexpected native command: {arguments}")
                    return subprocess.CompletedProcess(  # noqa: F405
                        arguments, code, output, errors
                    )

                with mock.patch.object(  # noqa: F405
                    subprocess, "run", side_effect=command  # noqa: F405
                ), redirect_stdout(io.StringIO()):  # noqa: F405
                    report = verify.run_verification(  # noqa: F405
                        options,
                        driver_factory=driver_factory,
                        oracle_factory=lambda directory: TestOracle(),  # noqa: F405
                    )
                self.assertEqual((report["status"], report["exit_code"]), ("failed", 1))
                self.assertEqual(
                    report["scenarios"][0]["status"],
                    "failed",
                    report,
                )
                self.assertTrue(instances[0].owned_process.terminated)
                self.assertIsNone(instances[0].log)
                self.assertTrue(Path(report["artifacts"]["report"]).is_file())  # noqa: F405
