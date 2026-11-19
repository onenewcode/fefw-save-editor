"""Workspace byte, history database, and scoped filesystem regressions."""

from .common import *  # noqa: F403
from .orchestration_base import OrchestrationBase
from .test_harnesses import TestDriver, TestOracle, covered_plan


class OrchestrationFilesystemTests(OrchestrationBase):
    def test_filesystem_checks_verify_save_bytes_and_history_database(self):
        def mutate(action):
            app_dir = Path(self.driver.launches[-1]["FEFW_APP_DIR"])
            config = json.loads((app_dir / "config.json").read_text())
            workspace = Path(config["last_game_folder"])
            (workspace / "Auto").write_bytes(b"changed by native test double")
            database = app_dir / "history/demo/catalog.sqlite3"
            database.parent.mkdir(parents=True)
            connection = verify.sqlite3.connect(database)
            try:
                connection.execute(
                    "CREATE TABLE version_records (version_id TEXT PRIMARY KEY)"
                )
                connection.execute(
                    "INSERT INTO version_records VALUES ('v1')"
                )
                connection.commit()
            finally:
                connection.close()

        self.configure_driver = lambda driver: setattr(driver, "action_hook", mutate)
        report = self.run_report(
            [
                {
                    "id": "persisted",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [{"kind": "click_text", "value": "Scene One"}],
                    "filesystem_checks": [
                        {
                            "name": "save_changed",
                            "root": "workspace",
                            "kind": "changed_files_min_count",
                            "min_count": 1,
                        },
                        {
                            "name": "no_backups",
                            "root": "workspace",
                            "kind": "glob_max_count",
                            "path": "**/*.bak",
                            "max_count": 0,
                        },
                        {
                            "name": "history_written",
                            "root": "app",
                            "kind": "sqlite_min_rows",
                            "path": "history/**/*.sqlite3",
                            "min_count": 1,
                            "table": "version_records",
                        },
                    ],
                }
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        observations = {
            row["name"]: row
            for row in report["scenarios"][0]["filesystem_observations"]
        }
        self.assertEqual(observations["save_changed"]["changed_existing"], 1)
        self.assertEqual(
            observations["history_written"]["databases"][0]["rows"], 1
        )

    def test_sqlite_delta_uses_the_count_before_scenario_actions(self):
        app_dir = None

        def mutate(action):
            database = Path(app_dir) / "history/delta/catalog.sqlite3"
            database.parent.mkdir(parents=True)
            connection = verify.sqlite3.connect(database)
            try:
                connection.execute(
                    "CREATE TABLE version_records (version_id TEXT PRIMARY KEY)"
                )
                connection.execute(
                    "INSERT INTO version_records VALUES ('v1')"
                )
                connection.commit()
            finally:
                connection.close()

        def configure(driver):
            nonlocal app_dir
            original_launch = driver.launch

            def launch(binary, environment, log_path):
                nonlocal app_dir
                app_dir = environment["FEFW_APP_DIR"]
                original_launch(binary, environment, log_path)

            driver.launch = launch
            driver.action_hook = mutate

        self.configure_driver = configure
        report = self.run_report(
            [
                {
                    "id": "history_growth",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [{"kind": "click_text", "value": "Scene One"}],
                    "filesystem_checks": [
                        {
                            "name": "new_version",
                            "root": "app",
                            "kind": "sqlite_row_delta_min",
                            "path": "history/**/*.sqlite3",
                            "min_count": 1,
                            "table": "version_records",
                        }
                    ],
                }
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        database = report["scenarios"][0]["filesystem_observations"][0][
            "databases"
        ][0]
        self.assertEqual(database["baseline_rows"], 0)
        self.assertEqual(database["row_delta"], 1)

    def test_changed_files_count_is_scoped_to_the_declared_path(self):
        def mutate(action):
            app_dir = Path(self.driver.launches[-1]["FEFW_APP_DIR"])
            workspace = Path(json.loads((app_dir / "config.json").read_text())["last_game_folder"])
            (workspace / "Auto").write_bytes(b"changed")
            (workspace / "Other").write_bytes(b"new")

        self.configure_driver = lambda driver: setattr(driver, "action_hook", mutate)
        report = self.run_report(
            [
                {
                    "id": "scoped",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [{"kind": "click_text", "value": "Scene One"}],
                    "filesystem_checks": [
                        {
                            "name": "auto_changed",
                            "root": "workspace",
                            "kind": "changed_files_min_count",
                            "path": "Auto",
                            "min_count": 1,
                        },
                        {
                            "name": "other_changed",
                            "root": "workspace",
                            "kind": "changed_files_min_count",
                            "path": "Other",
                            "min_count": 0,
                        },
                    ],
                }
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        observations = {
            row["name"]: row
            for row in report["scenarios"][0]["filesystem_observations"]
        }
        self.assertEqual(observations["auto_changed"]["added"], [])
        self.assertEqual(observations["other_changed"]["added"], ["Other"])


class OrchestrationScenarioBaselineTests(OrchestrationBase):
    """A persistence delta must come from the scenario that declares it."""

    def test_an_earlier_scenario_write_cannot_satisfy_a_later_one(self):
        def mutate(action):
            app_dir = Path(self.driver.launches[-1]["FEFW_APP_DIR"])
            workspace = Path(
                json.loads((app_dir / "config.json").read_text())["last_game_folder"]
            )
            (workspace / "Auto").write_bytes(b"written by the first scenario")

        self.configure_driver = lambda driver: setattr(driver, "action_hook", mutate)
        report = self.run_report(
            [
                {
                    "id": "writer",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [{"kind": "click_text", "value": "Scene One"}],
                },
                {
                    "id": "non_writer",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [{"kind": "click_text", "value": "Scene One"}],
                    "filesystem_checks": [
                        {
                            "name": "later_changed",
                            "root": "workspace",
                            "kind": "changed_files_min_count",
                            "path": "Auto",
                            "min_count": 1,
                        }
                    ],
                },
            ]
        )
        observations = {
            row["name"]: row
            for row in report["scenarios"][1]["filesystem_observations"]
        }
        observation = observations["later_changed"]
        # The fixture was already modified before this scenario ran: the baseline must be the
        # state at its start, so the change belongs to the earlier scenario, not this one.
        self.assertEqual(
            observation["changed_existing"],
            0,
            "a previous scenario's write must not count as this scenario's change",
        )
        self.assertNotEqual(
            report["exit_code"], 0, "the unmet delta must fail the run"
        )


class TestCoverageAttribution(TemporaryTree):
    """A declared function only counts when its scenario actually asserted something."""

    @staticmethod
    def apply(coverage, statuses, assertions):
        # The helper is private; import it from its defining module instead of the facade.
        from ui_verification.runner_reporting import _apply_coverage_status

        _apply_coverage_status(coverage, statuses, assertions)

    def coverage(self):
        return {
            "required_count": 2,
            "functions": [
                {"id": "unit.edit", "scenarios": ["scene"], "status": "not_verified"},
                {"id": "history.restore", "scenarios": ["nav"], "status": "not_verified"},
            ],
        }

    def test_navigation_only_scenario_does_not_claim_coverage(self):
        coverage = self.coverage()
        self.apply(
            coverage,
            {"scene": "passed", "nav": "passed"},
            {
                "scene": [
                    {"kind": "expect_text", "passed": True},
                    {"kind": "filesystem", "passed": True},
                ],
                "nav": [{"kind": "expect_text", "passed": True}],
            },
        )
        statuses = {row["id"]: row["status"] for row in coverage["functions"]}
        self.assertEqual(statuses["unit.edit"], "passed")
        self.assertEqual(statuses["history.restore"], "not_verified")
        self.assertEqual(coverage["passed_count"], 1)
        self.assertFalse(coverage["complete"])

    def test_scenario_without_assertions_does_not_claim_coverage(self):
        coverage = self.coverage()
        self.apply(
            coverage, {"scene": "passed", "nav": "passed"}, {"scene": [], "nav": []}
        )
        self.assertEqual(coverage["passed_count"], 0)

    def test_failed_owner_still_fails_the_function(self):
        coverage = self.coverage()
        self.apply(
            coverage,
            {"scene": "failed", "nav": "failed"},
            {"scene": [{"kind": "expect_text", "passed": True}], "nav": []},
        )
        statuses = {row["id"]: row["status"] for row in coverage["functions"]}
        self.assertEqual(statuses["unit.edit"], "failed")
        self.assertEqual(statuses["history.restore"], "failed")
