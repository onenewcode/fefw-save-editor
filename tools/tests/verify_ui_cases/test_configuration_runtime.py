"""Environment, command execution, and CLI regressions."""

from .common import *  # noqa: F403


class ConfigurationRuntimeTests(TemporaryTree):
    def test_glob_matching_uses_component_aware_double_star(self):
        from ui_verification.filesystem import _matches_glob

        self.assertTrue(_matches_glob(Path("Auto"), "**/*"))
        self.assertTrue(
            _matches_glob(
                Path("history/catalog.sqlite3"), "history/**/*.sqlite3"
            )
        )
        self.assertTrue(
            _matches_glob(
                Path("history/demo/catalog.sqlite3"), "history/**/*.sqlite3"
            )
        )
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
            with self.assertRaisesRegex(
                verify.VerificationError, "cannot open display"
            ):
                commands.run(["xdotool"], accepted=(0, 1))

    def test_cli_requires_fixture_before_any_runner_call(self):
        from verify_ui import main

        with mock.patch("verify_ui.run_verification") as runner, redirect_stderr(
            io.StringIO()
        ) as errors:
            with self.assertRaises(SystemExit) as raised:
                main([])
        self.assertEqual(raised.exception.code, 2)
        self.assertIn("--fixture-dir", errors.getvalue())
        runner.assert_not_called()

    def test_cli_help_does_not_run_the_app(self):
        from verify_ui import main

        with mock.patch("verify_ui.run_verification") as runner, redirect_stdout(
            io.StringIO()
        ) as output:
            with self.assertRaises(SystemExit) as raised:
                main(["--help"])
        self.assertEqual(raised.exception.code, 0)
        self.assertIn("--scenario-plan", output.getvalue())
        runner.assert_not_called()
