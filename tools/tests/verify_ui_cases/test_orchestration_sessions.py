"""Isolation, restart, resize, and artifact-retention regressions."""

from .common import *  # noqa: F403
from .orchestration_base import OrchestrationBase
from .test_harnesses import TestDriver, TestOracle, covered_plan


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
