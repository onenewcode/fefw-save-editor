"""Visual, OCR, script, region, and persistence assertions."""

from __future__ import annotations

from pathlib import Path

from .filesystem import observe_filesystem_rule
from .history_checks import observe_history_rule
from .models import (
    ForbiddenFunction,
    NotVerified,
    REQUIRED_VISUAL_CHECKS,
    SCRIPT_RANGES,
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
        raise NotVerified(
            "no observable text assertions were supplied for this scenario"
        )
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
    requested_scripts = tuple(
        dict.fromkeys((*scenario.require_scripts, *scenario.forbid_scripts))
    )
    script_analysis_text = normalize_text(text)
    applied_exceptions = []
    for region_name, exception, allowed_count in scoped_script_exceptions:
        normalized_exception = normalize_text(exception)
        removed = min(
            allowed_count,
            script_analysis_text.count(normalized_exception),
        )
        if removed:
            script_analysis_text = script_analysis_text.replace(
                normalized_exception, "", removed
            )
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
                raise VerificationError(
                    "history assertions require the production CLI binary"
                )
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
        result["filesystem_observations"].append(
            {"name": rule.name, **observation}
        )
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
        raise VerificationError(
            f"{len(failures)} scene assertion(s) failed: "
            f"{', '.join(failures)}"
        )
