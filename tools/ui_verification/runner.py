"""Verification run orchestration and per-session environment isolation."""

from __future__ import annotations

import hashlib
import json
import math
import os
import tempfile
from pathlib import Path

from .driver import Commands, create_driver
from .filesystem import workspace_file_snapshot
from .fixture import absolute, canonical_root, copy_fixture
from .models import (
    SUPPORTED_LANGUAGES,
    SUPPORTED_THEMES,
    NotVerified,
    Options,
    VerificationError,
)
from .observation import load_oracle, observe_scenario
from .runner_reporting import (
    finalize_report,
    forbidden_coverage,
    function_coverage,
    new_report,
    print_summary,
    record_interruption,
    scenario_records,
    unselected_scenarios,
    write_json,
)
from .scenario_plan import load_scenarios
from .scenario_validation import load_forbidden_catalog, load_function_catalog


def run_verification(options: Options, *, driver_factory=None, oracle_factory=load_oracle) -> dict:
    output_dir = options.output_dir.expanduser().resolve()
    # Resolve the fixture root once so the copy step and the post-run source-integrity
    # recheck operate on the same canonical tree; otherwise a symlinked fixture root
    # passes copying but fails the final recheck with "source fixture integrity could
    # not be verified".
    source = canonical_root(absolute(options.fixture_dir))
    if output_dir.is_relative_to(source):
        raise VerificationError("output directory must not be inside the fixture source")
    output_dir.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="native-verify-", dir=output_dir)).resolve()
    workspace = run_dir / "workspace"
    snapshots_dir = run_dir / "snapshots"
    snapshots_dir.mkdir()
    report_path = run_dir / "report.json"
    commands = Commands()
    driver = None
    active_environment = None
    report = new_report(commands, run_dir, workspace, snapshots_dir, report_path)
    try:
        driver = (driver_factory or create_driver)(commands)
        report["backend"] = driver.backend
        if hasattr(driver, "configure_tools"):
            driver.configure_tools(options)
        scenarios = load_scenarios(
            options.scenario_plan,
            default_language=options.language,
            default_theme=options.theme,
            default_ocr_language=options.ocr_language,
        )
        if hasattr(driver, "configure_ocr_languages"):
            driver.configure_ocr_languages({scenario.ocr_language for scenario in scenarios})
        function_catalog = load_function_catalog(options.scenario_plan, scenarios)
        forbidden_catalog = load_forbidden_catalog(options.scenario_plan, scenarios)
        report["scenario_plan"] = (
            str(absolute(options.scenario_plan)) if options.scenario_plan else "built_in_navigation"
        )
        report["scenarios"] = scenario_records(scenarios)
        report["function_coverage"] = function_coverage(function_catalog, scenarios)
        report["forbidden_function_coverage"] = forbidden_coverage(forbidden_catalog, scenarios)
        report["unselected_scenarios"] = unselected_scenarios(scenarios, options.scenario_plan)
        _validate_options(options)
        report["fixture"] = copy_fixture(source, workspace)
        write_json(run_dir / "fixture.json", report["fixture"])
        report["artifacts"]["fixture_manifest"] = str(run_dir / "fixture.json")
        environments = _isolated_environments_for(run_dir, workspace, scenarios)
        _record_environments(report, environments)
        report["requested_configuration"] = {
            "default_language": options.language,
            "default_theme": options.theme,
            "backend": driver.backend,
            "scenario_configurations": sorted(
                {(scenario.language, scenario.theme) for scenario in scenarios}
            ),
        }
        binary = _record_binary(report, options)
        driver.preflight()
        if hasattr(driver, "tool_report"):
            report["native_tools"] = driver.tool_report
        oracle = oracle_factory()
        for scenario, result in zip(scenarios, report["scenarios"]):
            print(f"[*] Observing {scenario.id}", flush=True)
            try:
                environment_key = session_environment_key(
                    scenario.session, scenario.language, scenario.theme
                )
                if environment_key != active_environment or scenario.fresh_launch:
                    driver.stop()
                    process_log = run_dir / f"{environment_key}-{scenario.id}.process.log"
                    report["artifacts"]["process_logs"].append(str(process_log))
                    driver.launch(binary, environments[environment_key], process_log)
                    window = driver.find_window(options.window_title, options.timeout)
                    if not window:
                        raise VerificationError(
                            "native window discovery returned no matching window"
                        )
                    if hasattr(driver, "wait_until_ready"):
                        window = driver.wait_until_ready(options.settle)
                    result["actions"].append(
                        {
                            "action": {"kind": "launch_and_find_window"},
                            "status": "completed",
                            "configuration": {
                                "session": scenario.session,
                                "language": scenario.language,
                                "theme": scenario.theme,
                            },
                            "window": window,
                        }
                    )
                    active_environment = environment_key
                active_environment_values = environments[environment_key]
                observe_scenario(
                    scenario,
                    driver,
                    oracle,
                    snapshots_dir,
                    options,
                    result,
                    workspace_roots={
                        "workspace": workspace,
                        "app": Path(active_environment_values["FEFW_APP_DIR"]),
                        "backup": Path(active_environment_values["FEFW_BACKUP_DIR"]),
                    },
                    fixture_manifest=report["fixture"],
                    forbidden_functions=forbidden_catalog,
                )
                result.pop("reason", None)
            except NotVerified as error:
                result.update(status="not_verified", reason=str(error))
                break
            except Exception as error:
                result.update(status="failed", reason=str(error))
                break
    except NotVerified as error:
        report["unavailable_reason"] = str(error)
    except Exception as error:
        report["errors"].append(str(error))
    except KeyboardInterrupt:
        # Record it and let `finally` write the report; the exit code then matches it.
        record_interruption(report, active_environment)
    finally:
        try:
            if driver is not None:
                driver.stop()
        except Exception as error:
            report["errors"].append(f"application cleanup observation failed: {error}")
        try:
            if driver is not None and hasattr(driver, "cleanup_tools"):
                driver.cleanup_tools()
        except Exception as error:
            report["errors"].append(f"native tool cleanup failed: {error}")
        _record_source_integrity(report, source)
        finalize_report(report)
        write_json(report_path, report)
    print_summary(report, report_path)
    return json.loads(report_path.read_text(encoding="utf-8"))


def _validate_options(options: Options) -> None:
    if (
        not math.isfinite(options.timeout)
        or not 0 < options.timeout <= 60
        or not math.isfinite(options.settle)
        or not 0 <= options.settle <= 10
    ):
        raise VerificationError("timeout must be in (0, 60] and settle in [0, 10] seconds")
    if (
        not options.window_title.strip()
        or "\0" in options.window_title
        or not options.ocr_language.strip()
        or "\0" in options.ocr_language
    ):
        raise VerificationError("window title and OCR language must be nonempty and contain no NUL")
    if options.language not in SUPPORTED_LANGUAGES:
        raise VerificationError(f"language must be one of {', '.join(sorted(SUPPORTED_LANGUAGES))}")
    if options.theme not in SUPPORTED_THEMES:
        raise VerificationError(f"theme must be one of {', '.join(sorted(SUPPORTED_THEMES))}")


def _isolated_environments_for(
    run_dir: Path, workspace: Path, scenarios
) -> dict[str, dict[str, str]]:
    configurations = {
        (
            scenario.session,
            scenario.language,
            scenario.theme,
            session_environment_key(scenario.session, scenario.language, scenario.theme),
        )
        for scenario in scenarios
    }
    return {
        key: isolated_environment(run_dir, workspace, session, language, theme)
        for session, language, theme, key in configurations
    }


def _record_environments(report: dict, environments: dict[str, dict[str, str]]) -> None:
    report["environment"] = {
        key: {
            name: environment[name] for name in ("FEFW_APP_DIR", "FEFW_BACKUP_DIR", "GDK_BACKEND")
        }
        for key, environment in environments.items()
    }
    report["artifacts"]["sessions"] = {
        key: {
            "app_directory": environment["FEFW_APP_DIR"],
            "config": str(Path(environment["FEFW_APP_DIR"]) / "config.json"),
            "backup_directory": environment["FEFW_BACKUP_DIR"],
        }
        for key, environment in environments.items()
    }


def _record_binary(report: dict, options: Options) -> Path:
    binary = absolute(options.app_bin)
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise VerificationError(f"application binary is missing or not executable: {binary}")
    with binary.open("rb") as reader:
        report["binary"] = {
            "path": str(binary),
            "sha256": hashlib.file_digest(reader, "sha256").hexdigest(),
        }
    return binary


def _record_source_integrity(report: dict, source: Path) -> None:
    if not report.get("fixture"):
        return
    initial = {row["path"]: row["sha256"] for row in report["fixture"]["files"]}
    try:
        final = {path: row["sha256"] for path, row in workspace_file_snapshot(source).items()}
        removed = sorted(initial.keys() - final.keys())
        added = sorted(final.keys() - initial.keys())
        changed = sorted(
            path for path in initial.keys() & final.keys() if initial[path] != final[path]
        )
        report["source_integrity"] = {
            "passed": not (removed or added or changed),
            "unchanged_file_count": sum(
                1 for path in initial.keys() & final.keys() if initial[path] == final[path]
            ),
            "added": added,
            "removed": removed,
            "changed": changed,
        }
        if removed or added or changed:
            report["errors"].append("the source fixture changed during native verification")
    except Exception as error:
        report["errors"].append(f"source fixture integrity could not be verified: {error}")


def session_environment_key(session: str, language: str, theme: str) -> str:
    return f"{session}-{language.casefold()}-{theme.casefold()}"


def isolated_environment(
    run_dir: Path,
    workspace: Path,
    session: str,
    language: str = "en-US",
    theme: str = "Dark",
) -> dict[str, str]:
    key = session_environment_key(session, language, theme)
    app_dir = run_dir / f"app-{key}"
    backup_dir = app_dir / "backups"
    backup_dir.mkdir(parents=True)
    # Keep the welcome session's requested folder inside this private run,
    # with no loadable fixture or inherited last-session configuration.
    folder = workspace if session == "loaded" else run_dir / "welcome-folder-does-not-exist"
    write_json(
        app_dir / "config.json",
        {
            "last_game_folder": str(folder),
            "current_language": language,
            "theme_mode": theme.casefold(),
        },
    )
    environment = os.environ.copy()
    environment.update(
        GTK_IM_MODULE="gtk-im-context-simple",
        FEFW_APP_DIR=str(app_dir),
        FEFW_BACKUP_DIR=str(backup_dir),
        GDK_BACKEND="x11",
        QT_IM_MODULE="simple",
        XMODIFIERS="@im=none",
    )
    return environment


def isolated_environments(
    run_dir: Path, workspace: Path, language: str = "en-US", theme: str = "Dark"
) -> dict[str, dict[str, str]]:
    return {
        session: isolated_environment(run_dir, workspace, session, language, theme)
        for session in ("welcome", "loaded")
    }
