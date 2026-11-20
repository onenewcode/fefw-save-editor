"""Report assembly, atomic report writing, and interruption bookkeeping."""

from __future__ import annotations

import json
import os
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

from .models import ForbiddenFunction, Scenario
from .scenario_plan import default_scenarios


def new_report(
    commands,
    run_dir: Path,
    workspace: Path,
    snapshots_dir: Path,
    report_path: Path,
) -> dict:
    """Create the immutable shape of a verification report before observation."""
    return {
        "schema_version": 3,
        "scope": "selected native navigation observations",
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "not_verified",
        "backend": "not_initialized",
        "scenarios": [],
        "errors": [],
        "commands": commands.trace,
        "function_coverage": {
            "required_count": 0,
            "covered_count": 0,
            "passed_count": 0,
            "complete": False,
            "functions": [],
        },
        "artifacts": {
            "run_directory": str(run_dir),
            "report": str(report_path),
            "snapshots": str(snapshots_dir),
            "workspace": str(workspace),
            "process_logs": [],
        },
        "not_verified": [
            "Domain edits, persistence and recovery outcomes beyond explicit scene assertions.",
            "Native IME, keyboard-only completion, screen readers and main-window LeaveIntent.",
            "AAA contrast, minimum-size and large-text layouts, light/dark and reduced-motion matrices.",
            "Native workflows outside the selected scenarios and assertions.",
        ],
    }


def scenario_records(scenarios: list[Scenario]) -> list[dict]:
    """Serialize the selected scenario plan before any native action runs."""
    return [
        {
            "id": scenario.id,
            "session": scenario.session,
            "language": scenario.language,
            "theme": scenario.theme,
            "ocr_language": scenario.ocr_language,
            "expected_text": list(scenario.expect_text),
            "forbidden_text": list(scenario.forbid_text),
            "required_scripts": list(scenario.require_scripts),
            "forbidden_scripts": list(scenario.forbid_scripts),
            "regions": [
                {
                    "name": region.name,
                    "bounds": list(region.bounds),
                    "expect_text": list(region.expect_text),
                    "forbid_text": list(region.forbid_text),
                    "require_scripts": list(region.require_scripts),
                    "forbid_scripts": list(region.forbid_scripts),
                    "script_exceptions": list(region.script_exceptions),
                    "min_edge_density": region.min_edge_density,
                    "min_ocr_tokens": region.min_ocr_tokens,
                }
                for region in scenario.regions
            ],
            "edge_checks": [
                {
                    "side": edge.side,
                    "band_px": edge.band_px,
                    "max_stddev": edge.max_stddev,
                }
                for edge in scenario.edge_rules
            ],
            "filesystem_checks": [
                {
                    "name": rule.name,
                    "root": rule.root,
                    "kind": rule.kind,
                    "path": rule.path,
                    "min_count": rule.min_count,
                    "max_count": rule.max_count,
                    "table": rule.table,
                }
                for rule in scenario.filesystem_rules
            ],
            "window_size": list(scenario.window_size) if scenario.window_size is not None else None,
            "fresh_launch": scenario.fresh_launch,
            "planned_actions": list(scenario.actions),
            "forbidden_function_ids": list(scenario.forbidden_function_ids),
            "status": "not_verified",
            "actions": [],
            "reason": "not run",
        }
        for scenario in scenarios
    ]


def function_coverage(catalog: dict[str, str], scenarios: list[Scenario]) -> dict:
    """Build required-function records with their selected scenario owners."""
    return {
        "required_count": len(catalog),
        "covered_count": len(catalog),
        "functions": [
            {
                "id": function_id,
                "description": description,
                "scenarios": [
                    scenario.id for scenario in scenarios if function_id in scenario.function_ids
                ],
                "status": "not_verified",
            }
            for function_id, description in sorted(catalog.items())
        ],
    }


def forbidden_coverage(catalog: dict[str, ForbiddenFunction], scenarios: list[Scenario]) -> dict:
    """Build retired-function absence records with localized labels."""
    return {
        "required_count": len(catalog),
        "checked_count": len(catalog),
        "functions": [
            {
                "id": function_id,
                "description": function.description,
                "labels": {language: list(labels) for language, labels in function.labels.items()},
                "scenarios": [
                    scenario.id
                    for scenario in scenarios
                    if function_id in scenario.forbidden_function_ids
                ],
                "status": "not_verified",
            }
            for function_id, function in sorted(catalog.items())
        ],
    }


def unselected_scenarios(scenarios: list[Scenario], path: Path | None) -> list[dict]:
    """Record built-in scenarios omitted by a custom scenario plan."""
    if path is None:
        return []
    selected = {scenario.id for scenario in scenarios}
    return [
        {
            "id": scenario.id,
            "status": "not_verified",
            "reason": "not selected by this plan",
        }
        for scenario in default_scenarios()
        if scenario.id not in selected
    ]


def finalize_report(report: dict) -> None:
    """Aggregate scenario outcomes into function and overall run statuses."""
    states = [scenario["status"] for scenario in report["scenarios"]]
    if report.get("interrupted"):
        # Interrupted runs are never "passed": the work that would have proven the task did
        # not happen, so the aggregate must say so instead of inheriting partial passes.
        report.update(status="not_verified", exit_code=2)
    elif report["errors"] or "failed" in states:
        report.update(status="failed", exit_code=1)
    elif states and all(state == "passed" for state in states):
        report.update(status="passed", exit_code=0)
    else:
        report.update(status="not_verified", exit_code=2)

    groups: dict[str, list[str]] = {}
    for scenario in report["scenarios"]:
        if digest := scenario.get("pixel_sha256"):
            groups.setdefault(digest, []).append(scenario["id"])
    report["identical_frame_groups"] = [names for names in groups.values() if len(names) > 1]

    scenario_status = {scenario["id"]: scenario["status"] for scenario in report["scenarios"]}
    scenario_assertions = {
        scenario["id"]: scenario.get("assertions", []) for scenario in report["scenarios"]
    }
    _apply_coverage_status(report["function_coverage"], scenario_status, scenario_assertions)
    if forbidden := report.get("forbidden_function_coverage"):
        _apply_coverage_status(
            forbidden,
            scenario_status,
            scenario_assertions,
            absent_means_unverified=True,
        )
    report["frame_hash_interpretation"] = (
        "Diagnostic only; neither matching nor distinct pixels prove a task outcome."
    )
    report["finished_at"] = datetime.now(timezone.utc).isoformat()


def _proves_task(assertions: list[dict] | None, kind: str) -> bool:
    """True only when a passing assertion matches the coverage evidence kind."""
    if not assertions:
        return False
    return any(
        assertion.get("passed") is True and assertion.get("kind") == kind
        for assertion in assertions
    )


def _apply_coverage_status(
    coverage: dict,
    scenario_status: dict[str, str],
    scenario_assertions: dict[str, list[dict]] | None = None,
    *,
    absent_means_unverified: bool = False,
) -> None:
    """Attribute a function to its owners only when they actually asserted something.

    A scenario that merely navigated and observed text does not prove the declared task
    (for example `history.restore`); counting it as coverage overstated results. A function
    passes only when every owning scenario passed *and* recorded at least one passing
    assertion; otherwise it stays unverified, or fails when an owner failed.
    """
    # Absence checks prove removal; positive coverage needs an observed persisted effect.
    evidence_kind = "forbid_function_label" if absent_means_unverified else "filesystem_check"
    for function in coverage["functions"]:
        statuses = [scenario_status[name] for name in function["scenarios"]]
        asserted = [
            _proves_task(
                scenario_assertions.get(name) if scenario_assertions else None,
                evidence_kind,
            )
            for name in function["scenarios"]
        ]
        if "failed" in statuses:
            function["status"] = "failed"
        elif not statuses:
            function["status"] = (
                "not_verified" if not absent_means_unverified else function["status"]
            )
        elif not all(asserted):
            function["status"] = "not_verified"
        elif all(status == "passed" for status in statuses):
            function["status"] = "passed"
        elif not absent_means_unverified:
            function["status"] = "not_verified"
    coverage["passed_count"] = sum(
        function["status"] == "passed" for function in coverage["functions"]
    )
    expected = coverage.get("required_count", 0)
    coverage["complete"] = expected > 0 and expected == coverage["passed_count"]


def print_summary(report: dict, report_path: Path) -> None:
    """Print the completed run's status without overstating its evidence."""
    print(
        f"[{report['status'].upper()}] Selected scenarios; report: {report_path}",
        file=sys.stdout,
        flush=True,
    )


def write_json(path: Path, value: object) -> None:
    """Write JSON via a same-directory temporary file and atomic replace.

    A hard termination or crash mid-write must never leave a truncated final report;
    readers always see either the previous complete file or the new complete file.
    """
    text = json.dumps(value, indent=2) + "\n"
    descriptor, tmp_name = tempfile.mkstemp(prefix=f".{path.name}.", suffix=".tmp", dir=path.parent)
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp_path, path)
    except BaseException:
        try:
            tmp_path.unlink()
        except OSError:
            pass
        raise


def record_interruption(report: dict, active_environment: str | None = None) -> None:
    """Mark a hard interrupt in the report instead of letting it bypass the summary.

    `KeyboardInterrupt` is not an `Exception`, so without this branch it skipped the
    aggregate and the shell saw a signal while the written report could still claim a
    status of its own. Scenarios that never completed are downgraded to not_verified.
    """
    report["interrupted"] = True
    report["errors"].append("native verification was interrupted")
    if active_environment is not None:
        report["interrupted_environment"] = active_environment
    for result in report["scenarios"]:
        if result.get("status") == "not_verified" and "reason" not in result:
            result.update(status="not_verified", reason="interrupted before completion")
