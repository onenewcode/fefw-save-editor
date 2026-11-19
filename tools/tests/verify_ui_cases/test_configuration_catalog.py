"""Scenario validation, function coverage, and locale-script regressions."""

from .common import *  # noqa: F403


class ConfigurationCatalogTests(TemporaryTree):
    def test_builtin_plan_honours_cli_language_theme_and_ocr(self):
        scenarios = verify.load_scenarios(
            None,
            default_language="zh-CN",
            default_theme="Light",
            default_ocr_language="chi_sim+eng",
        )
        self.assertTrue(scenarios)
        for scenario in scenarios:
            self.assertEqual(scenario.language, "zh-CN")
            self.assertEqual(scenario.theme, "Light")
            self.assertEqual(scenario.ocr_language, "chi_sim+eng")
        # The compiled-in defaults are preserved when nothing is overridden.
        for scenario in verify.load_scenarios(None):
            self.assertEqual(scenario.language, "en-US")
            self.assertEqual(scenario.theme, "Dark")
            self.assertEqual(scenario.ocr_language, "eng")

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
            {
                "id": "valid",
                "session": "loaded",
                "actions": [{"kind": "scroll", "value": 0}],
            },
            {
                "id": "valid",
                "session": "loaded",
                "actions": [
                    {
                        "kind": "hover_text",
                        "value": "Save",
                        "min_changed_pixels": 0,
                    }
                ],
            },
            {
                "id": "valid",
                "session": "loaded",
                "fresh_launch": "yes",
            },
            {
                "id": "valid",
                "session": "loaded",
                "actions": [
                    {
                        "kind": "write_workspace_file",
                        "path": "../escape",
                        "content": "x",
                    }
                ],
            },
        ]
        plan = self.root / "plan.json"
        for row in invalid_rows:
            with self.subTest(row=row):
                verify.write_json(plan, {"scenarios": [row]})
                with self.assertRaises(verify.VerificationError):
                    verify.load_scenarios(plan)

    def test_function_catalog_requires_exact_scenario_coverage(self):
        plan = self.root / "plan.json"
        verify.write_json(
            plan,
            {
                "required_functions": {
                    "workspace.open": "Open one workspace.",
                    "unit.level.edit": "Edit a unit level.",
                },
                "scenarios": [
                    {
                        "id": "open",
                        "session": "loaded",
                        "expect_text": ["Workspace"],
                        "covers": ["workspace.open"],
                    }
                ],
            },
        )
        scenarios = verify.load_scenarios(plan)
        with self.assertRaisesRegex(
            verify.VerificationError, "unit.level.edit"
        ):
            verify.load_function_catalog(plan, scenarios)

        verify.write_json(
            plan,
            {
                "required_functions": {"workspace.open": "Open one workspace."},
                "scenarios": [
                    {
                        "id": "open",
                        "session": "loaded",
                        "expect_text": ["Workspace"],
                        "covers": ["workspace.unknown"],
                    }
                ],
            },
        )
        scenarios = verify.load_scenarios(plan)
        with self.assertRaisesRegex(
            verify.VerificationError, "workspace.unknown"
        ):
            verify.load_function_catalog(plan, scenarios)

    def test_custom_plan_requires_a_nonempty_function_catalog(self):
        plan = self.root / "plan.json"
        verify.write_json(
            plan,
            {
                "required_functions": {},
                "scenarios": [
                    {
                        "id": "open",
                        "session": "loaded",
                        "expect_text": ["Workspace"],
                    }
                ],
            },
        )
        scenarios = verify.load_scenarios(plan)
        with self.assertRaisesRegex(
            verify.VerificationError, "nonempty mapping"
        ):
            verify.load_function_catalog(plan, scenarios)

    def test_forbidden_catalog_requires_exact_absence_coverage(self):
        plan = self.root / "plan.json"
        verify.write_json(
            plan,
            {
                "required_functions": {"workspace.open": "Open a workspace."},
                "forbidden_functions": {
                    "application.undo": {
                        "description": "Application-level undo is retired.",
                        "labels": {
                            "en-US": ["Undo"],
                            "zh-CN": ["撤销"],
                            "ja-JP": ["元に戻す"],
                        },
                    }
                },
                "scenarios": [
                    {
                        "id": "toolbar",
                        "session": "loaded",
                        "expect_text": ["Workspace"],
                        "covers": ["workspace.open"],
                        "forbids": ["application.undo"],
                    }
                ],
            },
        )
        scenarios = verify.load_scenarios(plan)
        verify.load_function_catalog(plan, scenarios)
        forbidden = verify.load_forbidden_catalog(plan, scenarios)
        self.assertEqual(list(forbidden), ["application.undo"])
        self.assertEqual(forbidden["application.undo"].labels["zh-CN"], ("撤销",))

        verify.write_json(
            plan,
            {
                "required_functions": {"workspace.open": "Open a workspace."},
                "forbidden_functions": {
                    "application.redo": {
                        "description": "Application-level redo is retired.",
                        "labels": {
                            "en-US": ["Redo"],
                            "zh-CN": ["重做"],
                            "ja-JP": ["やり直し"],
                        },
                    }
                },
                "scenarios": [
                    {
                        "id": "toolbar",
                        "session": "loaded",
                        "expect_text": ["Workspace"],
                        "covers": ["workspace.open"],
                    }
                ],
            },
        )
        scenarios = verify.load_scenarios(plan)
        with self.assertRaisesRegex(
            verify.VerificationError, "application.redo"
        ):
            verify.load_forbidden_catalog(plan, scenarios)

    def test_forbidden_catalog_rejects_incomplete_localized_labels(self):
        plan = self.root / "plan.json"
        verify.write_json(
            plan,
            {
                "required_functions": {"workspace.open": "Open a workspace."},
                "forbidden_functions": {
                    "application.open_file": {
                        "description": "Open File is retired.",
                        "labels": {"en-US": ["Open File"]},
                    }
                },
                "scenarios": [
                    {
                        "id": "toolbar",
                        "session": "loaded",
                        "expect_text": ["Workspace"],
                        "covers": ["workspace.open"],
                        "forbids": ["application.open_file"],
                    }
                ],
            },
        )
        scenarios = verify.load_scenarios(plan)
        with self.assertRaisesRegex(
            verify.VerificationError, "must define exactly"
        ):
            verify.load_forbidden_catalog(plan, scenarios)

    def test_declared_translation_labels_are_excluded_from_script_analysis(self):
        text = "Settings 简体中文 日本語 Close"
        analysis, report = verify.script_report_with_exceptions(
            text,
            ("han", "hiragana", "katakana"),
            ("简体中文", "日本語"),
        )
        self.assertNotIn("简体中文", analysis)
        self.assertNotIn("日本語", analysis)
        self.assertEqual(report["han"]["count"], 0)
        self.assertEqual(report["hiragana"]["count"], 0)
        self.assertEqual(report["katakana"]["count"], 0)

        _, undeclared = verify.script_report_with_exceptions(
            "Settings 中文",
            ("han",),
            ("简体中文",),
        )
        self.assertGreater(undeclared["han"]["count"], 0)

    def test_traditional_only_han_report_finds_runtime_leaks(self):
        report = verify.traditional_only_han_report("設定 檔案 简体中文 中文界面")
        self.assertEqual(report["count"], 2)
        self.assertEqual(report["examples"], ["檔", "設"])
        self.assertEqual(
            verify.traditional_only_han_report("简体中文 中文界面"),
            {"count": 0, "examples": [], "counts": {}},
        )
