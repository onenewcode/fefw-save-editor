"""Functional reports require evidence beyond visible navigation."""

from .common import *  # noqa: F403
from .orchestration_base import OrchestrationBase


class FunctionalCoverageTests(OrchestrationBase):
    @staticmethod
    def apply(coverage, statuses, assertions, *, absent_means_unverified=False):
        from ui_verification.runner_reporting import _apply_coverage_status

        _apply_coverage_status(
            coverage,
            statuses,
            assertions,
            absent_means_unverified=absent_means_unverified,
        )

    @staticmethod
    def coverage():
        return {
            "required_count": 2,
            "functions": [
                {"id": "unit.edit", "scenarios": ["scene"], "status": "not_verified"},
                {
                    "id": "history.restore",
                    "scenarios": ["nav"],
                    "status": "not_verified",
                },
            ],
        }

    def test_navigation_and_visual_checks_do_not_claim_functional_coverage(self):
        report = self.run_report(
            [
                {
                    "id": "navigation_only",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "covers": ["unit.edit"],
                }
            ]
        )

        self.assertEqual(report["exit_code"], 0)
        self.assertEqual(report["scenarios"][0]["status"], "passed")
        self.assertEqual(
            report["function_coverage"]["functions"][0]["status"], "not_verified"
        )

        visibility_only = self.coverage()
        self.apply(
            visibility_only,
            {"scene": "passed", "nav": "passed"},
            {
                "scene": [
                    {"kind": "expect_text", "passed": True},
                    {"kind": "visual_oracle_check", "passed": True},
                ],
                "nav": [{"kind": "expect_text", "passed": True}],
            },
        )
        self.assertEqual(visibility_only["passed_count"], 0)

    def test_filesystem_effect_proves_coverage_but_navigation_does_not(self):
        coverage = self.coverage()
        self.apply(
            coverage,
            {"scene": "passed", "nav": "passed"},
            {
                "scene": [
                    {"kind": "expect_text", "passed": True},
                    {"kind": "filesystem_check", "passed": True},
                ],
                "nav": [{"kind": "expect_text", "passed": True}],
            },
        )

        statuses = {row["id"]: row["status"] for row in coverage["functions"]}
        self.assertEqual(
            statuses, {"unit.edit": "passed", "history.restore": "not_verified"}
        )
        self.assertEqual(coverage["passed_count"], 1)
        self.assertFalse(coverage["complete"])

    def test_failed_owner_fails_functional_coverage(self):
        coverage = self.coverage()
        self.apply(
            coverage,
            {"scene": "failed", "nav": "failed"},
            {"scene": [{"kind": "filesystem_check", "passed": True}], "nav": []},
        )

        statuses = {row["id"]: row["status"] for row in coverage["functions"]}
        self.assertEqual(
            statuses, {"unit.edit": "failed", "history.restore": "failed"}
        )

    def test_forbidden_label_assertion_proves_absence_coverage(self):
        coverage = {
            "required_count": 1,
            "functions": [
                {
                    "id": "removed.action",
                    "scenarios": ["scene"],
                    "status": "not_verified",
                }
            ],
        }
        self.apply(
            coverage,
            {"scene": "passed"},
            {"scene": [{"kind": "forbid_function_label", "passed": True}]},
            absent_means_unverified=True,
        )

        self.assertEqual(coverage["functions"][0]["status"], "passed")
        self.assertTrue(coverage["complete"])
