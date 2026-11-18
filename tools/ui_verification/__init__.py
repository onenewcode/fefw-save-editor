"""Structured native UI verification package."""

from .commands import Commands
from .environment import (
    isolated_environment,
    isolated_environments,
    session_environment_key,
)
from .filesystem import (
    filesystem_rule_baseline,
    observe_filesystem_rule,
    workspace_file_snapshot,
)
from .fixture import (
    absolute,
    copy_fixture,
    file_identity,
    fixture_exclusion_reason,
    write_workspace_file,
)
from .models import (
    EdgeRule,
    FilesystemRule,
    ForbiddenFunction,
    NotVerified,
    Options,
    RegionRule,
    Scenario,
    VerificationError,
    click_text,
)
from .observation import load_oracle, observe_scenario
from .driver import create_adapter, create_driver, platform_backend
from .report import write_json
from .runner import run_verification
from .catalogs import (
    load_forbidden_catalog,
    load_function_catalog,
)
from .scenario_defaults import (
    default_ocr_language,
    default_scenarios,
)
from .scenario_plan import load_scenarios
from .text_analysis import (
    group_ocr_visual_lines,
    normalize_text,
    ocr_token_count,
    script_report,
    script_report_with_exceptions,
    text_contains,
    text_matches,
    traditional_only_han_report,
)

__all__ = [
    "Commands",
    "EdgeRule",
    "FilesystemRule",
    "ForbiddenFunction",
    "NotVerified",
    "Options",
    "RegionRule",
    "Scenario",
    "VerificationError",
    "absolute",
    "click_text",
    "create_adapter",
    "create_driver",
    "copy_fixture",
    "default_ocr_language",
    "default_scenarios",
    "file_identity",
    "filesystem_rule_baseline",
    "fixture_exclusion_reason",
    "group_ocr_visual_lines",
    "isolated_environment",
    "isolated_environments",
    "load_forbidden_catalog",
    "load_function_catalog",
    "load_oracle",
    "load_scenarios",
    "normalize_text",
    "observe_filesystem_rule",
    "observe_scenario",
    "platform_backend",
    "ocr_token_count",
    "run_verification",
    "script_report",
    "script_report_with_exceptions",
    "session_environment_key",
    "text_contains",
    "text_matches",
    "traditional_only_han_report",
    "workspace_file_snapshot",
    "write_json",
    "write_workspace_file",
]
