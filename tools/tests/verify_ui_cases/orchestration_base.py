"""Shared scenario-plan setup for orchestration regressions."""

import io
import json
import sys
from contextlib import redirect_stdout
from pathlib import Path

import ui_verification as verify

from .common import TemporaryTree
from .harnesses import TestDriver, TestOracle, covered_plan


class OrchestrationBase(TemporaryTree):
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
            rows = [{"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]}]
        verify.write_json(self.plan, covered_plan(rows))

        def factory(commands):
            self.driver = TestDriver(commands)
            self.configure_driver(self.driver)
            return self.driver

        with redirect_stdout(io.StringIO()):
            report = verify.run_verification(
                self.options,
                driver_factory=factory,
                oracle_factory=lambda: self.oracle,
            )
        stored = json.loads(Path(report["artifacts"]["report"]).read_text())
        self.assertEqual(stored, report)
        return report
