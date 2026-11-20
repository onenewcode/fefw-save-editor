"""Scenario assertions, including history repository checks."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

from .filesystem import _safe_glob, observe_filesystem_rule
from .models import (
    REQUIRED_VISUAL_CHECKS,
    SCRIPT_RANGES,
    ForbiddenFunction,
    NotVerified,
    Scenario,
    VerificationError,
)
from .text_analysis import (
    normalize_text,
    script_report,
    text_contains,
    traditional_only_han_report,
)


def record(
    result: dict,
    kind: str,
    *,
    passed: bool,
    expected: object,
    observed: object,
    scope: str = "window",
    details: object | None = None,
) -> None:
    """Append one normalized assertion record."""
    result["assertions"].append(
        {
            "kind": kind,
            "scope": scope,
            "passed": passed,
            "expected": expected,
            "observed": observed,
            "details": details,
        }
    )


def evaluate_visual_oracle(
    scenario: Scenario,
    oracle,
    screenshot: Path,
    result: dict,
) -> None:
    """Record window dimensions and every required visual oracle check."""
    if scenario.window_size is not None:
        requested = list(scenario.window_size)
        observed = [result["window"]["width"], result["window"]["height"]]
        record(
            result,
            "window_size",
            passed=observed == requested,
            expected=requested,
            observed=observed,
        )

    visual = oracle.audit_image(screenshot, expected_theme=scenario.theme)
    result["visual_heuristics"] = visual
    checks = visual.get("checks")
    if not isinstance(checks, dict):
        checks = {}
    for name in sorted(REQUIRED_VISUAL_CHECKS):
        observed = checks.get(name)
        record(
            result,
            "visual_oracle_check",
            passed=observed is True,
            expected=True,
            observed=observed,
            scope=name,
        )
    record(
        result,
        "visual_oracle_rationality",
        passed=visual.get("rational") is True,
        expected=True,
        observed=visual.get("rational"),
    )


def evaluate_window_text(
    scenario: Scenario,
    driver,
    screenshot: Path,
    directory: Path,
    result: dict,
    forbidden_functions: dict[str, ForbiddenFunction],
) -> str:
    """OCR the full frame and check text and retired-function contracts."""
    if not scenario.expect_text:
        raise NotVerified("no observable text assertions were supplied for this scenario")
    text = driver.read_text(screenshot, scenario.ocr_language)
    text_path = directory / f"{scenario.id}.ocr.txt"
    text_path.write_text(text, encoding="utf-8")
    result["ocr_text"] = str(text_path)
    observed = normalize_text(text)[:1200]
    for fragment in scenario.expect_text:
        record(
            result,
            "expect_text",
            passed=text_contains(text, fragment),
            expected=fragment,
            observed=observed,
        )
    for fragment in scenario.forbid_text:
        record(
            result,
            "forbid_text",
            passed=not text_contains(text, fragment),
            expected={"absent": fragment},
            observed=observed,
        )
    for function_id in scenario.forbidden_function_ids:
        function = forbidden_functions[function_id]
        for label in function.labels[scenario.language]:
            record(
                result,
                "forbid_function_label",
                passed=not text_contains(text, label),
                expected={"absent": label, "function": function_id},
                observed=observed,
            )
    return text


def evaluate_script_contracts(
    scenario: Scenario,
    text: str,
    scoped_script_exceptions: list[tuple[str, str, int]],
    result: dict,
) -> None:
    """Check script policy and Simplified Chinese traditional-character leaks."""
    requested_scripts = tuple(dict.fromkeys((*scenario.require_scripts, *scenario.forbid_scripts)))
    script_analysis_text = normalize_text(text)
    applied_exceptions = []
    for region_name, exception, allowed_count in scoped_script_exceptions:
        normalized_exception = normalize_text(exception)
        removed = min(
            allowed_count,
            script_analysis_text.count(normalized_exception),
        )
        if removed:
            script_analysis_text = script_analysis_text.replace(normalized_exception, "", removed)
        applied_exceptions.append(
            {
                "region": region_name,
                "text": exception,
                "observed_in_region": allowed_count,
                "removed_from_window": removed,
            }
        )
    scripts = script_report(script_analysis_text, tuple(SCRIPT_RANGES))
    result["window_script_exceptions"] = applied_exceptions
    result["script_analysis_text"] = script_analysis_text[:1200]
    if requested_scripts:
        for script in scenario.require_scripts:
            record(
                result,
                "require_script",
                passed=scripts[script]["count"] > 0,
                expected={"script": script, "minimum": 1},
                observed=scripts[script],
                scope=script,
            )
        for script in scenario.forbid_scripts:
            record(
                result,
                "forbid_script",
                passed=scripts[script]["count"] == 0,
                expected={"script": script, "maximum": 0},
                observed=scripts[script],
                scope=script,
            )
    result["script_analysis"] = scripts
    if scenario.language == "zh-CN":
        traditional_han = traditional_only_han_report(script_analysis_text)
        result["traditional_only_han"] = traditional_han
        record(
            result,
            "forbid_traditional_only_han",
            passed=traditional_han["count"] == 0,
            expected={"maximum": 0},
            observed=traditional_han,
        )


def evaluate_filesystem_rules(
    scenario: Scenario,
    result: dict,
    *,
    workspace_roots: dict[str, Path],
    fixture_manifest: dict,
    baselines: dict,
    cli_bin=None,
) -> None:
    """Record each scenario persistence rule against the isolated workspace."""
    result["filesystem_observations"] = []
    for rule in scenario.filesystem_rules:
        if rule.kind in {"history_versions_min", "history_version_delta_min"}:
            if cli_bin is None:
                raise VerificationError("history assertions require the production CLI binary")
            observation = observe_history_rule(
                rule,
                roots=workspace_roots,
                cli_bin=cli_bin,
                baseline=baselines.get(rule.name),
            )
        else:
            observation = observe_filesystem_rule(
                rule,
                roots=workspace_roots,
                fixture_manifest=fixture_manifest,
                baseline=baselines.get(rule.name),
            )
        result["filesystem_observations"].append({"name": rule.name, **observation})
        record(
            result,
            "filesystem_check",
            passed=observation["passed"],
            expected={
                "kind": rule.kind,
                "root": rule.root,
                "path": rule.path,
                "min_count": rule.min_count,
                "max_count": rule.max_count,
                "table": rule.table,
            },
            observed=observation,
            scope=rule.name,
        )


def raise_for_failed_assertions(result: dict) -> None:
    """Raise one aggregate failure after every applicable assertion runs."""
    failures = [
        f"{assertion['kind']}:{assertion['scope']}"
        for assertion in result["assertions"]
        if not assertion["passed"]
    ]
    if failures:
        raise VerificationError(f"{len(failures)} scene assertion(s) failed: {', '.join(failures)}")


def read_history_versions(cli_bin: Path, history_dir: Path, workspace_id: int) -> list[dict]:
    """Return version records from the real repository, or fail loudly."""
    if not cli_bin.is_file():
        raise VerificationError(
            f"the production CLI binary is missing: {cli_bin}; "
            "build it with `cargo build -p fefw-cli`"
        )
    try:
        completed = subprocess.run(
            [
                str(cli_bin),
                "history",
                "--history-dir",
                str(history_dir),
                "--workspace-id",
                str(workspace_id),
            ],
            capture_output=True,
            text=True,
            timeout=15,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise VerificationError(f"history reader could not be invoked: {error}") from error
    if completed.returncode != 0:
        raise VerificationError(
            f"history reader failed for {history_dir}: "
            f"{completed.stderr.strip() or completed.stdout.strip()}"
        )
    try:
        payload = json.loads(completed.stdout)
        versions = payload["versions"]
    except (ValueError, KeyError, TypeError) as error:
        raise VerificationError(
            f"history reader returned an invalid payload for {history_dir}: {error}"
        ) from error
    if not isinstance(versions, list):
        raise VerificationError(f"history versions must be a list for {history_dir}")
    return versions


def history_baseline(rule, *, roots: dict[str, Path], cli_bin: Path) -> dict[str, int] | None:
    """Count committed versions immediately before a scenario runs."""
    if rule.kind != "history_version_delta_min":
        return None
    return {
        path.relative_to(roots[rule.root]).as_posix(): len(
            read_history_versions(cli_bin, path.parent, int(path.parent.name))
        )
        for path in _history_files(rule, roots)
    }


def observe_history_rule(rule, *, roots: dict[str, Path], cli_bin: Path, baseline=None) -> dict:
    """Observe a redb history rule using the production repository reader."""
    databases = []
    for path in _history_files(rule, roots):
        relative = path.relative_to(roots[rule.root]).as_posix()
        versions = read_history_versions(cli_bin, path.parent, int(path.parent.name))
        before = (baseline or {}).get(relative, 0)
        databases.append(
            {
                "path": relative,
                "workspace_id": path.parent.name,
                "versions": len(versions),
                "baseline_versions": before,
                "version_delta": max(0, len(versions) - before),
                "source_kinds": [row.get("source_kind") for row in versions],
            }
        )
    observed = sum(
        row["versions"] if rule.kind == "history_versions_min" else row["version_delta"]
        for row in databases
    )
    return {
        "kind": rule.kind,
        "root": rule.root,
        "path": rule.path,
        "databases": databases,
        "observed_count": observed,
        "required_minimum": rule.min_count,
        "passed": bool(databases) and observed >= (rule.min_count or 0),
        "interpretation": (
            "Versions were read from history.redb through the production "
            "HistoryRepository CLI reader; no SQLite replica is consulted."
        ),
    }


def _history_files(rule, roots: dict[str, Path]) -> list[Path]:
    root = roots[rule.root]
    files = _safe_glob(root, rule.path)
    for path in files:
        if path.name != "history.redb" or not path.parent.name.isdigit():
            raise VerificationError(
                f"{rule.name}: history rule must match history.redb inside a "
                f"numeric workspace-id directory, found {path}"
            )
    return files
