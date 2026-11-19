"""Semantic history rules must read the production redb repository."""

from .common import *  # noqa: F403
from .orchestration_base import OrchestrationBase
from .test_harnesses import covered_plan


class HistoryRedbRuleTests(OrchestrationBase):
    def test_history_rule_uses_the_cli_reader_and_matches_the_plan(self):
        cli = self.root / "fefw-editor"
        cli.write_text("#!/bin/sh\nexit 0\n")
        cli.chmod(0o755)
        # The CLI response is produced by a stand-in script; the assertion path is what is
        # under test here. A real end-to-end check is covered by the CLI integration test.
        payload = (
            '{"workspace_id": 42, "versions": ['
            '{"source_kind": "InitialBaseline", "file_count": 1},'
            '{"source_kind": "Save", "file_count": 1}]}'
        )
        cli.write_text(f"#!/bin/sh\ncat <<'JSON'\n{payload}\nJSON\n")
        cli.chmod(0o755)

        app_dir = self.root / "app"
        history_dir = app_dir / "history" / "42"
        history_dir.mkdir(parents=True)
        (history_dir / "history.redb").write_bytes(b"redb")

        from ui_verification.history_checks import (
            history_baseline,
            observe_history_rule,
        )
        from ui_verification.scenario_validation import _parse_filesystem_rule as parse_filesystem_rule

        rule = parse_filesystem_rule(
            {
                "name": "history_grew",
                "root": "app",
                "kind": "history_versions_min",
                "path": "history/*/history.redb",
                "min_count": 2,
            },
            "scenario",
        )
        observation = observe_history_rule(
            rule,
            roots={"app": app_dir, "cli_bin": cli},
            cli_bin=cli,
        )
        self.assertTrue(observation["passed"])
        self.assertEqual(observation["observed_count"], 2)
        self.assertEqual(
            observation["databases"][0]["source_kinds"],
            ["InitialBaseline", "Save"],
        )
        self.assertIn("no SQLite replica", observation["interpretation"])

        delta = parse_filesystem_rule(
            {
                "name": "history_delta",
                "root": "app",
                "kind": "history_version_delta_min",
                "path": "history/*/history.redb",
                "min_count": 1,
            },
            "scenario",
        )
        baseline = history_baseline(delta, roots={"app": app_dir, "cli_bin": cli}, cli_bin=cli)
        self.assertEqual(baseline, {"history/42/history.redb": 2})

    def test_history_rule_rejects_sqlite_paths(self):
        from ui_verification.scenario_validation import _parse_filesystem_rule as parse_filesystem_rule

        with self.assertRaises(verify.VerificationError):
            parse_filesystem_rule(
                {
                    "name": "wrong_engine",
                    "root": "app",
                    "kind": "history_versions_min",
                    "path": "history/**/*.sqlite3",
                    "min_count": 1,
                },
                "scenario",
            )
