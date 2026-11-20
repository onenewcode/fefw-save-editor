"""Configuration parsing, filesystem safety, OCR geometry, and CLI runtime regressions."""

import hashlib
import io
import json
import os
import subprocess
import sys
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

import ui_verification as verify
from ui_verification.driver import NativeX11Driver
from ui_verification.filesystem import _matches_glob
from ui_verification.scenario_validation import _parse_filesystem_rule
from verify_ui import main

from .common import TemporaryTree


class ConfigurationFilesystemAndOcrTests(TemporaryTree):
    def test_filesystem_rule_parser_rejects_unsafe_or_incomplete_checks(self):
        invalid = [
            {
                "name": "escape",
                "root": "workspace",
                "kind": "path_exists",
                "path": "../outside",
            },
            {
                "name": "missing_min",
                "root": "workspace",
                "kind": "changed_files_min_count",
            },
            {
                "name": "bad_sql",
                "root": "app",
                "kind": "sqlite_min_rows",
                "path": "history/**/*.sqlite3",
                "min_count": 1,
                "table": "version_records; DROP TABLE x",
            },
            {
                "name": "bad_delta",
                "root": "app",
                "kind": "sqlite_row_delta_min",
                "path": "history/**/*.sqlite3",
                "table": "version_records",
            },
        ]
        for check in invalid:
            with self.subTest(check=check):
                with self.assertRaises(verify.VerificationError):
                    _parse_filesystem_rule(check, "scenario")

    def test_workspace_snapshot_ignores_broken_links(self):
        workspace = self.root / "workspace"
        workspace.mkdir()
        (workspace / "Auto").write_bytes(b"managed")
        (workspace / "Global").symlink_to(workspace / "missing")
        (workspace / "Archive").mkdir()
        (workspace / "Archive/secret").write_bytes(b"managed")
        snapshot = verify.workspace_file_snapshot(workspace)
        self.assertEqual(set(snapshot), {"Archive/secret", "Auto"})
        self.assertEqual(snapshot["Auto"]["sha256"], hashlib.sha256(b"managed").hexdigest())

    def test_dynamic_workspace_file_is_created_without_following_links(self):
        workspace = self.root / "workspace"
        workspace.mkdir()
        written = verify.write_workspace_file(workspace, "RuntimeAdded", "managed")
        self.assertEqual(written["path"], "RuntimeAdded")
        self.assertEqual((workspace / "RuntimeAdded").read_text(), "managed")
        with self.assertRaises(verify.VerificationError):
            verify.write_workspace_file(workspace, "Global", "excluded")

    def test_click_text_geometry_selects_the_query_words_not_whole_line(self):
        tsv = "\n".join(
            (
                "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext",
                "5\t1\t1\t1\t1\t1\t10\t20\t40\t18\t95\tStudio",
                "5\t1\t1\t1\t1\t2\t60\t20\t42\t18\t94\tFiles",
                "5\t1\t1\t1\t1\t3\t116\t20\t70\t18\t93\tChanges",
            )
        )
        commands = mock.Mock(spec=verify.Commands)
        driver = NativeX11Driver(commands)
        with mock.patch.object(driver, "_invoke", return_value=tsv):
            located = driver.locate_text(
                self.root / "synthetic.png",
                "eng",
                "Files",
                "contains",
                0,
            )
        self.assertEqual(located["chosen"]["bounds"], [60, 20, 42, 18])
        self.assertEqual(located["chosen"]["line_bounds"], [10, 20, 176, 18])

    def test_click_text_exact_selects_multiword_control_and_prefix_selects_phrase(
        self,
    ):
        rows = [
            "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\t"
            "left\ttop\twidth\theight\tconf\ttext",
        ]
        for line_num, text in enumerate(("Max All", "Max All 99"), start=1):
            for word_num, word in enumerate(text.split(), start=1):
                left = 10 + (word_num - 1) * 60
                rows.append(f"5\t1\t1\t1\t{line_num}\t{word_num}\t{left}\t20\t50\t18\t95\t{word}")
        commands = mock.Mock(spec=verify.Commands)
        driver = NativeX11Driver(commands)
        with mock.patch.object(driver, "_invoke", return_value="\n".join(rows)):
            exact = driver.locate_text(self.root / "synthetic.png", "eng", "Max All", "exact", 0)
            prefix = driver.locate_text(self.root / "synthetic.png", "eng", "Max All", "prefix", 0)
        self.assertEqual(exact["chosen"]["bounds"], [10, 20, 110, 18])
        self.assertEqual(prefix["chosen"]["bounds"], [10, 20, 110, 18])

    def test_click_text_groups_ocr_fragments_that_share_a_visual_row(self):
        tsv = "\n".join(
            (
                "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\t"
                "left\ttop\twidth\theight\tconf\ttext",
                "5\t1\t7\t1\t1\t1\t23\t157\t60\t17\t96\tConvoy",
                "5\t1\t7\t1\t2\t1\t89\t157\t63\t17\t96\tStorage",
            )
        )
        commands = mock.Mock(spec=verify.Commands)
        driver = NativeX11Driver(commands)
        with mock.patch.object(driver, "_invoke", return_value=tsv):
            located = driver.locate_text(
                self.root / "synthetic.png",
                "eng",
                "Convoy Storage",
                "exact",
                0,
            )
        self.assertEqual(located["chosen"]["bounds"], [23, 157, 129, 17])

    def test_write_json_replaces_atomically_and_cleans_up_on_failure(self):
        target = self.root / "report.json"
        verify.write_json(target, {"ok": True})
        self.assertEqual(json.loads(target.read_text(encoding="utf-8")), {"ok": True})

        original = target.read_text(encoding="utf-8")
        with mock.patch(
            "ui_verification.runner_reporting.os.fsync", side_effect=OSError("disk full")
        ):
            with self.assertRaises(OSError):
                verify.write_json(target, {"ok": False})
        # The previous complete report survives a failed write and no temp file leaks.
        self.assertEqual(target.read_text(encoding="utf-8"), original)
        self.assertEqual(
            [p.name for p in target.parent.iterdir() if p.name.endswith(".tmp")],
            [],
        )

    def test_native_tool_paths_are_hashed_and_ocr_packs_are_required(self):
        executables = {}
        for name in ("xdotool", "import", "tesseract"):
            path = self.root / name
            path.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            path.chmod(0o755)
            executables[name] = path
        driver = NativeX11Driver(verify.Commands())
        driver.configure_tools(
            verify.Options(
                fixture_dir=self.source,
                xdotool_path=executables["xdotool"],
                import_path=executables["import"],
                tesseract_path=executables["tesseract"],
                ocr_language="eng",
            )
        )
        driver.configure_ocr_languages({"eng", "chi_sim+eng"})

        def invoke(name, arguments, **kwargs):
            if name == "tesseract" and arguments == ["--list-langs"]:
                return "List of available languages in fixture:\neng\nchi_sim\n"
            return f"{name} version fixture"

        with (
            mock.patch.object(sys, "platform", "linux"),
            mock.patch.dict(os.environ, {"DISPLAY": ":99"}),
            mock.patch.object(driver, "_invoke", side_effect=invoke),
        ):
            driver.preflight()
        self.assertEqual(
            driver.tool_report["xdotool"]["path"],
            str(executables["xdotool"].resolve()),
        )
        self.assertEqual(
            driver.tool_report["tesseract"]["languages"],
            ["chi_sim", "eng"],
        )

        driver.configure_ocr_languages({"jpn+eng"})
        with (
            mock.patch.object(sys, "platform", "linux"),
            mock.patch.dict(os.environ, {"DISPLAY": ":99"}),
            mock.patch.object(driver, "_invoke", side_effect=invoke),
        ):
            with self.assertRaisesRegex(verify.NotVerified, "jpn"):
                driver.preflight()


class ConfigurationRuntimeTests(TemporaryTree):
    def test_glob_matching_uses_component_aware_double_star(self):
        self.assertTrue(_matches_glob(Path("Auto"), "**/*"))
        self.assertTrue(_matches_glob(Path("history/catalog.sqlite3"), "history/**/*.sqlite3"))
        self.assertTrue(_matches_glob(Path("history/demo/catalog.sqlite3"), "history/**/*.sqlite3"))
        self.assertTrue(_matches_glob(Path("Auto"), "Auto"))
        self.assertFalse(_matches_glob(Path("sub/Auto"), "Auto"))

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
            self.assertEqual(config["theme_mode"], "dark")
            self.assertNotIn("last_save_file", config)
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
            with self.assertRaisesRegex(verify.VerificationError, "cannot open display"):
                commands.run(["xdotool"], accepted=(0, 1))

    def test_cli_requires_fixture_before_any_runner_call(self):
        with (
            mock.patch("verify_ui.run_verification") as runner,
            redirect_stderr(io.StringIO()) as errors,
        ):
            with self.assertRaises(SystemExit) as raised:
                main([])
        self.assertEqual(raised.exception.code, 2)
        self.assertIn("--fixture-dir", errors.getvalue())
        runner.assert_not_called()

    def test_cli_help_does_not_run_the_app(self):
        with (
            mock.patch("verify_ui.run_verification") as runner,
            redirect_stdout(io.StringIO()) as output,
        ):
            with self.assertRaises(SystemExit) as raised:
                main(["--help"])
        self.assertEqual(raised.exception.code, 0)
        self.assertIn("--scenario-plan", output.getvalue())
        runner.assert_not_called()
