#!/usr/bin/env python3
"""Compatibility CLI for the structured ``ui_verification`` package.

The package separates scenario planning, safe fixtures, filesystem assertions,
text analysis, platform drivers, observation, orchestration, and reporting.
"""

from __future__ import annotations

import shutil
import sqlite3

from ui_verification import (
    Commands,
    EdgeRule,
    FilesystemRule,
    ForbiddenFunction,
    NotVerified,
    Options,
    RegionRule,
    Scenario,
    VerificationError,
    absolute,
    click_text,
    copy_fixture,
    default_ocr_language,
    default_scenarios,
    file_identity,
    filesystem_rule_baseline,
    fixture_exclusion_reason,
    group_ocr_visual_lines,
    isolated_environment,
    isolated_environments,
    load_forbidden_catalog,
    load_function_catalog,
    load_oracle,
    load_scenarios,
    normalize_text,
    observe_filesystem_rule,
    observe_scenario,
    ocr_token_count,
    run_verification,
    script_report,
    script_report_with_exceptions,
    session_environment_key,
    text_contains,
    text_matches,
    traditional_only_han_report,
    workspace_file_snapshot,
    write_json,
    write_workspace_file,
)
from ui_verification.cli import run_cli
from ui_verification.driver import NativeDriver, NativeX11Driver
from ui_verification.filesystem import _matches_glob
from ui_verification.models import (
    HAS_SAFE_DIR_FD,
    NATIVE_RENDER_READY_SECONDS,
    REQUIRED_VISUAL_CHECKS,
    SCRIPT_RANGES,
    SUPPORTED_LANGUAGES,
    SUPPORTED_THEMES,
    TRADITIONAL_ONLY_HAN,
)
from ui_verification.scenario_validation import (
    _finite_number,
    _parse_edge_rule,
    _parse_filesystem_rule,
    _parse_region,
    _script_names,
    _text_fragments,
)


def main(argv: list[str] | None = None) -> int:
    """Run the compatibility CLI with the current verifier entry point."""
    return run_cli(argv, run_verification)


if __name__ == "__main__":
    raise SystemExit(main())
