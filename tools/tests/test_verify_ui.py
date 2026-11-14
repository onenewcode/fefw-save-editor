"""Synthetic fixture and test-double regressions; these never launch fefw-ui."""

from contextlib import redirect_stderr, redirect_stdout
from dataclasses import replace
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from PIL import Image, ImageDraw

TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
import verify_ui as verify  # noqa: E402


class TemporaryTree(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="verify-ui-regression-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "fixture"
        self.source.mkdir()
        (self.source / "Auto").write_bytes(b"synthetic fixture bytes, not a game save")


@unittest.skipUnless(
    verify.HAS_SAFE_DIR_FD, "requires descriptor-relative nofollow support"
)
class FixtureTests(TemporaryTree):
    def test_root_global_is_never_inspected_for_any_entry_type(self):
        for entry_type in ("file", "directory", "symlink", "broken_symlink"):
            with self.subTest(entry_type=entry_type):
                source = self.root / entry_type
                source.mkdir()
                (source / "Auto").write_bytes(b"managed fixture")
                protected = source / "Global"
                if entry_type == "file":
                    protected.write_bytes(b"excluded bytes")
                elif entry_type == "directory":
                    protected.mkdir()
                    (protected / "protected").write_bytes(b"excluded bytes")
                else:
                    target = self.root / f"{entry_type}-target"
                    if entry_type == "symlink":
                        target.mkdir()
                        (target / "protected").write_bytes(b"excluded bytes")
                    protected.symlink_to(target, target_is_directory=True)

                original_open, original_stat, original_listdir = (
                    os.open,
                    os.stat,
                    os.listdir,
                )
                descriptor_paths = {}
                inspected = []

                def checked_path(path, directory=None):
                    if isinstance(path, int):
                        result = descriptor_paths.get(path)
                    elif directory is not None:
                        result = descriptor_paths[directory] / path
                    else:
                        result = Path(path)
                    if result is not None:
                        self.assertFalse(result.is_relative_to(protected), str(result))
                        inspected.append(result)
                    return result

                def guarded_open(path, flags, mode=0o777, *, dir_fd=None):
                    resolved = checked_path(path, dir_fd)
                    descriptor = original_open(path, flags, mode, dir_fd=dir_fd)
                    descriptor_paths[descriptor] = resolved
                    return descriptor

                def guarded_stat(path, *, dir_fd=None, follow_symlinks=True):
                    checked_path(path, dir_fd)
                    return original_stat(
                        path, dir_fd=dir_fd, follow_symlinks=follow_symlinks
                    )

                def guarded_listdir(path):
                    checked_path(path)
                    return original_listdir(path)

                destination = self.root / f"copy-{entry_type}"
                with mock.patch.object(
                    os, "open", side_effect=guarded_open
                ), mock.patch.object(
                    os, "stat", side_effect=guarded_stat
                ), mock.patch.object(
                    os, "listdir", side_effect=guarded_listdir
                ):
                    manifest = verify.copy_fixture(source, destination)

                self.assertTrue(inspected)
                self.assertEqual(
                    (destination / "Auto").read_bytes(), b"managed fixture"
                )
                self.assertFalse((destination / "Global").exists())
                self.assertEqual(
                    [entry["path"] for entry in manifest["files"]], ["Auto"]
                )
                self.assertEqual(manifest["excluded"][0]["path"], "Global")

    def test_exclusion_is_exact_and_only_at_fixture_root(self):
        (self.source / "global").write_bytes(b"lowercase")
        (self.source / "Global.bak").write_bytes(b"suffix")
        (self.source / "sub").mkdir()
        (self.source / "sub/Global").write_bytes(b"nested")
        manifest = verify.copy_fixture(self.source, self.root / "copy")
        self.assertEqual(
            {entry["path"] for entry in manifest["files"]},
            {"Auto", "global", "Global.bak", "sub/Global"},
        )
        for entry in manifest["files"]:
            content = (self.source / entry["path"]).read_bytes()
            self.assertEqual(entry["sha256"], hashlib.sha256(content).hexdigest())
            self.assertEqual(entry["bytes"], len(content))

    def test_other_file_and_directory_links_are_rejected(self):
        for directory in (False, True):
            with self.subTest(directory=directory):
                target = self.root / f"outside-{directory}"
                if directory:
                    target.mkdir()
                    (target / "content").write_bytes(b"outside fixture")
                else:
                    target.write_bytes(b"outside fixture")
                link = self.source / "Link"
                link.symlink_to(target, target_is_directory=directory)
                with self.assertRaisesRegex(
                    verify.VerificationError, "link is not allowed"
                ):
                    verify.copy_fixture(self.source, self.root / f"copy-{directory}")
                link.unlink()

    def test_source_or_ancestor_link_is_rejected(self):
        ancestor = self.root / "linked-parent"
        ancestor.symlink_to(self.root, target_is_directory=True)
        direct = self.root / "linked-fixture"
        direct.symlink_to(self.source, target_is_directory=True)
        for index, source in enumerate((direct, ancestor / "fixture")):
            with self.subTest(source=source):
                with self.assertRaises(verify.VerificationError):
                    verify.copy_fixture(source, self.root / f"copy-{index}")

    def test_swapped_file_link_is_rejected_before_read(self):
        outside = self.root / "outside"
        outside.write_bytes(b"must not be copied")
        original_stat = os.stat
        original_open = os.open
        attempted_flags = []
        swapped = False

        def swap_after_stat(path, *, dir_fd=None, follow_symlinks=True):
            nonlocal swapped
            result = original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)
            if path == "Auto" and dir_fd is not None and not swapped:
                swapped = True
                (self.source / "Auto").unlink()
                (self.source / "Auto").symlink_to(outside)
            return result

        def inspect_open(path, flags, mode=0o777, *, dir_fd=None):
            if path == "Auto":
                attempted_flags.append(flags)
            return original_open(path, flags, mode, dir_fd=dir_fd)

        with mock.patch.object(
            os, "stat", side_effect=swap_after_stat
        ), mock.patch.object(os, "open", side_effect=inspect_open):
            with self.assertRaises(verify.VerificationError):
                verify.copy_fixture(self.source, self.root / "copy")
        self.assertTrue(swapped)
        self.assertEqual(len(attempted_flags), 1)
        self.assertTrue(attempted_flags[0] & os.O_NOFOLLOW)
        self.assertFalse((self.root / "copy/Auto").exists())
        self.assertEqual(outside.read_bytes(), b"must not be copied")

    def test_swapped_directory_link_is_rejected(self):
        directory = self.source / "nested"
        directory.mkdir()
        (directory / "content").write_bytes(b"inside fixture")
        outside = self.root / "outside"
        outside.mkdir()
        (outside / "secret").write_bytes(b"outside fixture")
        original_stat = os.stat
        swapped = False

        def swap_after_stat(path, *, dir_fd=None, follow_symlinks=True):
            nonlocal swapped
            result = original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)
            if path == "nested" and dir_fd is not None and not swapped:
                swapped = True
                directory.rename(self.root / "old-nested")
                directory.symlink_to(outside, target_is_directory=True)
            return result

        with mock.patch.object(os, "stat", side_effect=swap_after_stat):
            with self.assertRaises(verify.VerificationError):
                verify.copy_fixture(self.source, self.root / "copy")
        self.assertTrue(swapped)
        self.assertFalse((self.root / "copy/nested/secret").exists())

    def test_file_replaced_with_directory_does_not_leak_descriptor(self):
        original_stat, original_open = os.stat, os.open
        entry_descriptor = None
        swapped = False

        def swap_after_stat(path, *, dir_fd=None, follow_symlinks=True):
            nonlocal swapped
            result = original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)
            if path == "Auto" and dir_fd is not None and not swapped:
                swapped = True
                (self.source / "Auto").unlink()
                (self.source / "Auto").mkdir()
            return result

        def track_open(path, flags, mode=0o777, *, dir_fd=None):
            nonlocal entry_descriptor
            descriptor = original_open(path, flags, mode, dir_fd=dir_fd)
            if path == "Auto":
                entry_descriptor = descriptor
            return descriptor

        try:
            with mock.patch.object(
                os, "stat", side_effect=swap_after_stat
            ), mock.patch.object(os, "open", side_effect=track_open):
                with self.assertRaises(verify.VerificationError):
                    verify.copy_fixture(self.source, self.root / "copy")
            self.assertIsNotNone(entry_descriptor)
            with self.assertRaises(OSError):
                os.fstat(entry_descriptor)
        finally:
            if entry_descriptor is not None:
                try:
                    os.close(entry_descriptor)
                except OSError:
                    pass

    def test_growing_file_is_rejected_without_copying_beyond_initial_size(self):
        original = (self.source / "Auto").read_bytes()
        original_fdopen = os.fdopen

        def grow_after_open(*args, **kwargs):
            reader = original_fdopen(*args, **kwargs)
            with (self.source / "Auto").open("ab") as writer:
                writer.write(b"new concurrent content")
            return reader

        with mock.patch.object(os, "fdopen", side_effect=grow_after_open):
            with self.assertRaisesRegex(
                verify.VerificationError, "changed during copying"
            ):
                verify.copy_fixture(self.source, self.root / "copy")
        self.assertEqual((self.root / "copy/Auto").read_bytes(), original)

    def test_special_entry_is_rejected_without_opening_it(self):
        os.mkfifo(self.source / "Pipe")
        original_open = os.open

        def guarded_open(path, flags, mode=0o777, *, dir_fd=None):
            self.assertNotEqual(path, "Pipe")
            return original_open(path, flags, mode, dir_fd=dir_fd)

        with mock.patch.object(os, "open", side_effect=guarded_open):
            with self.assertRaisesRegex(
                verify.VerificationError, "not a regular file or directory"
            ):
                verify.copy_fixture(self.source, self.root / "copy")

    def test_output_inside_source_is_rejected_without_creation(self):
        with self.assertRaisesRegex(
            verify.VerificationError, "inside the fixture source"
        ):
            verify.copy_fixture(self.source, self.source / "copy")
        self.assertFalse((self.source / "copy").exists())

    def test_existing_destination_is_preserved(self):
        destination = self.root / "copy"
        destination.mkdir()
        (destination / "keep").write_bytes(b"existing data")
        with self.assertRaises(verify.VerificationError):
            verify.copy_fixture(self.source, destination)
        self.assertEqual((destination / "keep").read_bytes(), b"existing data")
        self.assertFalse((destination / "Auto").exists())

    def test_global_only_fixture_does_not_count_as_managed_data(self):
        (self.source / "Auto").unlink()
        (self.source / "Global").write_bytes(b"excluded")
        with self.assertRaisesRegex(
            verify.VerificationError, "at least one regular managed file"
        ):
            verify.copy_fixture(self.source, self.root / "copy")


class ConfigurationAndCommandTests(TemporaryTree):
    def test_session_paths_are_isolated_and_json_preserves_path_characters(self):
        run_dir = self.root / 'run with "quote" and \\ slash'
        run_dir.mkdir()
        workspace = run_dir / "workspace"
        workspace.mkdir()
        with mock.patch.dict(
            os.environ,
            {
                "FEFW_APP_DIR": "/inherited/app",
                "FEFW_BACKUP_DIR": "/inherited/backup",
                "HOME": "/unchanged/home",
            },
        ):
            environments = verify.isolated_environments(run_dir, workspace)
        for session, environment in environments.items():
            self.assertEqual(environment["HOME"], "/unchanged/home")
            app_dir = Path(environment["FEFW_APP_DIR"])
            backup_dir = Path(environment["FEFW_BACKUP_DIR"])
            self.assertTrue(app_dir.is_relative_to(run_dir))
            self.assertTrue(backup_dir.is_relative_to(app_dir))
            self.assertTrue(backup_dir.is_dir())
            config = json.loads((app_dir / "config.json").read_text())
            folder = Path(config["last_game_folder"])
            self.assertEqual(config["current_language"], "en-US")
            self.assertEqual(config["theme_mode"], "Dark")
            self.assertIsNone(config["last_save_file"])
            if session == "loaded":
                self.assertEqual(folder, workspace)
            else:
                self.assertTrue(folder.is_relative_to(run_dir))
                self.assertFalse(folder.exists())
        self.assertNotEqual(
            environments["welcome"]["FEFW_APP_DIR"],
            environments["loaded"]["FEFW_APP_DIR"],
        )

    def test_real_nonzero_command_is_a_failure_with_full_trace(self):
        commands = verify.Commands()
        with self.assertRaisesRegex(verify.VerificationError, "command failed \\(7\\)"):
            commands.run(
                [
                    sys.executable,
                    "-c",
                    "import sys; print('attempted'); sys.stderr.write('failed'); sys.exit(7)",
                ]
            )
        self.assertEqual(commands.trace[0]["returncode"], 7)
        self.assertEqual(commands.trace[0]["stdout"], "attempted\n")
        self.assertEqual(commands.trace[0]["stderr"], "failed")

    def test_command_timeout_is_a_recorded_failure(self):
        commands = verify.Commands()
        timeout = subprocess.TimeoutExpired(["fake-command"], 0.1)
        with mock.patch.object(subprocess, "run", side_effect=timeout):
            with self.assertRaisesRegex(verify.VerificationError, "could not complete"):
                commands.run(["fake-command"], timeout=0.1)
        self.assertIn("error", commands.trace[0])

    def test_search_error_is_not_treated_as_an_empty_match(self):
        commands = verify.Commands()
        result = subprocess.CompletedProcess(["xdotool"], 1, "", "cannot open display")
        with mock.patch.object(subprocess, "run", return_value=result):
            with self.assertRaisesRegex(
                verify.VerificationError, "cannot open display"
            ):
                commands.run(["xdotool"], accepted=(0, 1))

    def test_cli_requires_fixture_before_any_runner_call(self):
        with mock.patch.object(verify, "run_verification") as runner, redirect_stderr(
            io.StringIO()
        ) as errors:
            with self.assertRaises(SystemExit) as raised:
                verify.main([])
        self.assertEqual(raised.exception.code, 2)
        self.assertIn("--fixture-dir", errors.getvalue())
        runner.assert_not_called()

    def test_cli_help_does_not_run_the_app(self):
        with mock.patch.object(verify, "run_verification") as runner, redirect_stdout(
            io.StringIO()
        ) as output:
            with self.assertRaises(SystemExit) as raised:
                verify.main(["--help"])
        self.assertEqual(raised.exception.code, 0)
        self.assertIn("--scenario-plan", output.getvalue())
        runner.assert_not_called()

    def test_invalid_scenario_actions_and_ids_are_rejected(self):
        invalid_rows = [
            {"id": "../escape", "session": "loaded"},
            {"id": "valid", "session": "elsewhere"},
            {
                "id": "valid",
                "session": "loaded",
                "actions": [{"kind": "shell", "value": "touch file"}],
            },
            {
                "id": "valid",
                "session": "loaded",
                "actions": [{"kind": "click", "x": float("nan"), "y": 0.5}],
            },
            {
                "id": "valid",
                "session": "loaded",
                "actions": [{"kind": "click", "x": True, "y": 0.5}],
            },
            {
                "id": "valid",
                "session": "loaded",
                "actions": [{"kind": "key", "value": "--window 1"}],
            },
        ]
        plan = self.root / "plan.json"
        for row in invalid_rows:
            with self.subTest(row=row):
                verify.write_json(plan, {"scenarios": [row]})
                with self.assertRaises(verify.VerificationError):
                    verify.load_scenarios(plan)


class TestDriver:
    """Deterministic screenshot double, never a production rendering claim."""

    backend = "test-double"

    def __init__(self, commands):
        self.commands = commands
        self.launches = []
        self.stops = 0
        self.captures = 0
        self.texts = ["Scene One"]
        self.colors = ["white"]
        self.capture_size = (1280, 840)
        self.missing_capture = False
        self.action_error = None
        self.preflight_error = None
        self.window = {
            "id": "100",
            "pid": 54321,
            "title": "FEFW Save Editor",
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 840,
        }

    def preflight(self):
        if self.preflight_error:
            raise self.preflight_error

    def launch(self, binary, environment, log_path):
        self.launches.append(environment)
        log_path.write_text("test-double output\n")
        self.commands.trace.append(
            {"action": "test_double_launch", "log": str(log_path)}
        )

    def find_window(self, title, timeout):
        return self.window

    def action(self, action):
        if self.action_error:
            raise self.action_error
        self.commands.trace.append({"action": action})

    def capture(self, path):
        index = self.captures
        self.captures += 1
        if not self.missing_capture:
            color = self.colors[min(index, len(self.colors) - 1)]
            Image.new("RGB", self.capture_size, color).save(path)
        return self.window

    def read_text(self, path, language):
        return self.texts[min(self.captures - 1, len(self.texts) - 1)]

    def finish_observation(self):
        return self.window

    def stop(self):
        self.stops += 1


class TestOracle:
    def __init__(self):
        self.paths = []
        self.result = {
            "rational": True,
            "checks": {
                "render_integrity": True,
                "geometry_aspect_ratio": True,
                "wcag_contrast": True,
                "theme_detected": True,
                "information_density": True,
            },
        }

    def audit_image(self, path):
        self.paths.append(path)
        return self.result


@unittest.skipUnless(
    verify.HAS_SAFE_DIR_FD, "requires descriptor-relative nofollow support"
)
class OrchestrationTests(TemporaryTree):
    def setUp(self):
        super().setUp()
        self.plan = self.root / "plan.json"
        self.options = verify.Options(
            fixture_dir=self.source,
            app_bin=Path(sys.executable),
            output_dir=self.root / "reports",
            scenario_plan=self.plan,
            settle=0,
            timeout=0.001,
        )
        self.driver = None
        self.oracle = TestOracle()
        self.configure_driver = lambda driver: None

    def run_report(self, rows=None):
        if rows is None:
            rows = [
                {"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]}
            ]
        verify.write_json(self.plan, {"scenarios": rows})

        def factory(commands):
            self.driver = TestDriver(commands)
            self.configure_driver(self.driver)
            return self.driver

        with redirect_stdout(io.StringIO()):
            report = verify.run_verification(
                self.options,
                driver_factory=factory,
                oracle_factory=lambda directory: self.oracle,
            )
        stored = json.loads(Path(report["artifacts"]["report"]).read_text())
        self.assertEqual(stored, report)
        return report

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
                    "actions": [{"kind": "click", "x": 0.5, "y": 0.5}],
                },
                {"id": "scene_two", "session": "loaded", "expect_text": ["Scene Two"]},
            ]
        )
        self.assertEqual((report["status"], report["exit_code"]), ("failed", 1))
        self.assertEqual(report["scenarios"][0]["actions"][-1]["status"], "failed")
        self.assertEqual(report["scenarios"][1]["status"], "not_verified")
        self.assertEqual(self.driver.captures, 0)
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

    def test_visual_failure_is_not_overridden_by_successful_text(self):
        for visual in (
            {"rational": False, "checks": {"render_integrity": True}},
            {"rational": True, "checks": {"render_integrity": False}},
            {"rational": True, "checks": {}},
            {"rational": True, "checks": {"theme_detected": True}},
            {"rational": True, "checks": {"render_integrity": "true"}},
        ):
            with self.subTest(visual=visual):
                self.oracle.result = visual
                report = self.run_report()
                self.assertEqual(report["exit_code"], 1)
                self.assertIn("visual heuristics", report["scenarios"][0]["reason"])

    def test_real_visual_oracle_rejects_blank_synthetic_frame(self):
        self.oracle = verify.load_oracle(self.root)
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertFalse(
            report["scenarios"][0]["visual_heuristics"]["checks"]["render_integrity"]
        )

    def test_identical_frames_do_not_satisfy_different_scene_markers(self):
        report = self.run_report(
            [
                {"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]},
                {"id": "scene_two", "session": "loaded", "expect_text": ["Scene Two"]},
            ]
        )
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual(
            [row["status"] for row in report["scenarios"]], ["passed", "failed"]
        )
        self.assertEqual(report["identical_frame_groups"], [["scene_one", "scene_two"]])
        self.assertFalse(report["scenarios"][1]["assertions"][0]["passed"])

    def test_distinct_frame_without_assertions_is_unverified(self):
        self.configure_driver = lambda driver: setattr(
            driver, "colors", ["white", "red"]
        )
        report = self.run_report(
            [
                {"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]},
                {"id": "scene_two", "session": "loaded", "expect_text": []},
            ]
        )
        self.assertEqual((report["status"], report["exit_code"]), ("not_verified", 2))
        self.assertNotEqual(
            report["scenarios"][0]["pixel_sha256"],
            report["scenarios"][1]["pixel_sha256"],
        )
        self.assertEqual(report["scenarios"][1]["status"], "not_verified")
        self.assertFalse(report["identical_frame_groups"])

    def test_identical_frame_is_diagnostic_when_both_explicit_markers_match(self):
        report = self.run_report(
            [
                {"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]},
                {
                    "id": "scene_one_again",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                },
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        self.assertEqual(
            report["identical_frame_groups"], [["scene_one", "scene_one_again"]]
        )
        self.assertIn("Diagnostic only", report["frame_hash_interpretation"])

    def test_missing_backend_capability_is_unverified_without_launch(self):
        self.configure_driver = lambda driver: setattr(
            driver, "preflight_error", verify.NotVerified("X11 unavailable")
        )
        report = self.run_report()
        self.assertEqual((report["status"], report["exit_code"]), ("not_verified", 2))
        self.assertEqual(report["unavailable_reason"], "X11 unavailable")
        self.assertFalse(self.driver.launches)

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
        for session in ("welcome", "loaded"):
            self.assertTrue(Path(paths["sessions"][session]["config"]).is_file())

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


class OwnedProcess:
    pid = 54321
    returncode = None
    terminated = False

    def poll(self):
        return self.returncode

    def terminate(self):
        self.terminated = True

    def wait(self, timeout):
        self.returncode = -15
        return self.returncode


class NativeHarness(verify.NativeX11Driver):
    """Exercise real native command validation with a process double only."""

    backend = "native-validation-test-double"

    def preflight(self):
        pass

    def launch(self, binary, environment, log_path):
        self.owned_process = OwnedProcess()
        self.process = self.owned_process
        self.log = log_path.open("xb")


class NativeObservationHarness(NativeHarness):
    """Keep production exit checks around synthetic visual and text observations."""

    def __init__(self, commands):
        super().__init__(commands)
        self.exit_stage = None
        self.exit_code = -11
        self.window = {
            "id": "100",
            "pid": 54321,
            "title": "FEFW Save Editor",
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 840,
        }

    def find_window(self, title, timeout):
        self.window_id = "100"
        return self.window

    def inspect_window(self, window_id):
        self.require_running()
        return self.window

    def capture(self, path):
        image = Image.new("RGB", (1280, 840), "white")
        drawing = ImageDraw.Draw(image)
        for y in range(0, 840, 40):
            for x in range(0, 1280, 80):
                if (x // 80 + y // 40) % 2:
                    drawing.rectangle((x, y, x + 79, y + 39), fill="black")
        image.save(path)
        return self.window

    def read_text(self, path, language):
        if self.exit_stage == "after_ocr":
            self.process.returncode = self.exit_code
        return "Scene"

    def finish_observation(self):
        window = super().finish_observation()
        if self.exit_stage == "after_validation":
            self.process.returncode = self.exit_code
        return window


@unittest.skipUnless(
    verify.HAS_SAFE_DIR_FD, "requires descriptor-relative nofollow support"
)
class NativeProcessExitTests(TemporaryTree):
    def run_report(self, *, exit_stage=None, exit_code=-11, configure_process=None):
        plan = self.root / "plan.json"
        verify.write_json(
            plan,
            {
                "scenarios": [
                    {"id": "scene", "session": "loaded", "expect_text": ["Scene"]}
                ]
            },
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


class NativeDriverTests(unittest.TestCase):
    def test_unsupported_platform_and_missing_tools_are_not_verified(self):
        driver = verify.NativeX11Driver(verify.Commands())
        with mock.patch.object(sys, "platform", "win32"):
            with self.assertRaises(verify.NotVerified):
                driver.preflight()
        with mock.patch.object(sys, "platform", "linux"), mock.patch.dict(
            os.environ, {"DISPLAY": ":123"}
        ), mock.patch.object(verify.shutil, "which", return_value=None):
            with self.assertRaisesRegex(
                verify.NotVerified, "xdotool, import, tesseract"
            ):
                driver.preflight()

    def test_activation_of_another_window_prevents_input(self):
        commands = mock.Mock(spec=verify.Commands)
        commands.run.side_effect = ["", "999"]
        driver = verify.NativeX11Driver(commands)
        driver.window_id = "100"
        window = {"width": 1280, "height": 840}
        with mock.patch.object(driver, "inspect_window", return_value=window):
            with self.assertRaisesRegex(
                verify.VerificationError, "did not become active"
            ):
                driver.action({"kind": "click", "x": 0.5, "y": 0.5})
        self.assertEqual(commands.run.call_count, 2)

    def test_existing_capture_is_never_reused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "stale.png"
            path.write_bytes(b"stale")
            commands = mock.Mock(spec=verify.Commands)
            driver = verify.NativeX11Driver(commands)
            with mock.patch.object(driver, "inspect_window", return_value={}):
                with self.assertRaisesRegex(
                    verify.VerificationError, "reuse an existing screenshot"
                ):
                    driver.capture(path)
            commands.run.assert_not_called()
            self.assertEqual(path.read_bytes(), b"stale")


@unittest.skipUnless(
    verify.HAS_SAFE_DIR_FD, "requires descriptor-relative nofollow support"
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
                    {
                        "scenarios": [
                            {
                                "id": "scene",
                                "session": "loaded",
                                "expect_text": ["Scene"],
                            }
                        ]
                    },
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
                        output = (
                            "Unrelated"
                            if failure == "wrong_title"
                            else "FEFW Save Editor"
                        )
                    elif operation == "getwindowgeometry":
                        output = "X=0\nY=0\nWIDTH=1280\n"
                    else:
                        self.fail(f"unexpected native command: {arguments}")
                    return subprocess.CompletedProcess(arguments, code, output, errors)

                with mock.patch.object(
                    subprocess, "run", side_effect=command
                ), redirect_stdout(io.StringIO()):
                    report = verify.run_verification(
                        options,
                        driver_factory=driver_factory,
                        oracle_factory=lambda directory: TestOracle(),
                    )
                self.assertEqual((report["status"], report["exit_code"]), ("failed", 1))
                self.assertEqual(report["scenarios"][0]["status"], "failed")
                self.assertTrue(instances[0].owned_process.terminated)
                self.assertIsNone(instances[0].log)
                self.assertTrue(Path(report["artifacts"]["report"]).is_file())


if __name__ == "__main__":
    unittest.main()
