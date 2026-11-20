"""Structured native UI verification package."""

from .driver import Commands
from .filesystem import workspace_file_snapshot
from .fixture import copy_fixture, write_workspace_file
from .models import NotVerified, Options, VerificationError
from .observation import load_oracle
from .runner import isolated_environments, run_verification, session_environment_key
from .runner_reporting import write_json
from .scenario_plan import default_scenarios, load_scenarios
from .scenario_validation import load_forbidden_catalog, load_function_catalog
from .text_analysis import script_report_with_exceptions, traditional_only_han_report

__all__ = [
    "Commands",
    "NotVerified",
    "Options",
    "VerificationError",
    "copy_fixture",
    "default_scenarios",
    "isolated_environments",
    "load_forbidden_catalog",
    "load_function_catalog",
    "load_oracle",
    "load_scenarios",
    "run_verification",
    "script_report_with_exceptions",
    "session_environment_key",
    "traditional_only_han_report",
    "workspace_file_snapshot",
    "write_json",
    "write_workspace_file",
]
