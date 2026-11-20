"""Orchestrate one scenario through actions, captures, and assertions."""

from __future__ import annotations

from pathlib import Path

from .filesystem import (
    filesystem_rule_baseline,
)
from .history_checks import history_baseline
from .models import (
    ForbiddenFunction,
    NotVerified,
    Options,
    Scenario,
    VerificationError,
)
from .scenario_actions import (
    apply_window_size,
    capture_scene,
    execute_scenario_actions,
)
from .scenario_assertions import (
    evaluate_filesystem_rules,
    evaluate_script_contracts,
    evaluate_visual_oracle,
    evaluate_window_text,
    raise_for_failed_assertions,
)
from .scenario_regions import evaluate_regions_and_edges


def load_oracle():
    from .visual_oracle import VisualOracle

    return VisualOracle()


def observe_scenario(
    scenario: Scenario,
    driver,
    oracle,
    directory: Path,
    options: Options,
    result: dict,
    *,
    workspace_roots: dict[str, Path],
    fixture_manifest: dict,
    forbidden_functions: dict[str, ForbiddenFunction],
) -> None:
    # Captured before this scenario's actions: every delta rule is scenario-local, so a
    # previous scenario's write cannot satisfy this one.
    filesystem_baselines = {}
    for rule in scenario.filesystem_rules:
        if rule.kind == "history_version_delta_min":
            baseline = history_baseline(
                rule, roots=workspace_roots, cli_bin=options.cli_bin
            )
        else:
            baseline = filesystem_rule_baseline(rule, roots=workspace_roots)
        if baseline is not None:
            filesystem_baselines[rule.name] = baseline

    apply_window_size(scenario, driver, options, result)
    execute_scenario_actions(
        scenario,
        driver,
        directory,
        options,
        result,
        workspace_roots=workspace_roots,
    )
    screenshot = capture_scene(scenario, driver, directory, result)

    result["assertions"] = []
    evaluate_visual_oracle(scenario, oracle, screenshot, result)
    text = evaluate_window_text(
        scenario,
        driver,
        screenshot,
        directory,
        result,
        forbidden_functions,
    )
    scoped_script_exceptions = evaluate_regions_and_edges(
        scenario,
        driver,
        screenshot,
        directory,
        result,
    )
    evaluate_script_contracts(
        scenario,
        text,
        scoped_script_exceptions,
        result,
    )
    evaluate_filesystem_rules(
        scenario,
        result,
        workspace_roots=workspace_roots,
        fixture_manifest=fixture_manifest,
        baselines=filesystem_baselines,
        cli_bin=options.cli_bin,
    )

    result["window_after"] = driver.finish_observation()
    for key in ("id", "pid", "width", "height"):
        if result["window_after"].get(key) != result["window"].get(key):
            raise VerificationError(
                "window identity or dimensions changed during observation"
            )
    raise_for_failed_assertions(result)
    result["status"] = "passed"
