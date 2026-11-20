"""Scenario, rule, and catalog validation."""

from __future__ import annotations

import json
import math
import re
from pathlib import Path

from .models import (
    SCRIPT_RANGES,
    SUPPORTED_LANGUAGES,
    EdgeRule,
    FilesystemRule,
    ForbiddenFunction,
    RegionRule,
    Scenario,
    VerificationError,
)


def _text_fragments(row: dict, key: str, context: str) -> tuple[str, ...]:
    value = row.get(key, [])
    if not isinstance(value, list) or any(
        not isinstance(text, str) or not text.strip() for text in value
    ):
        raise VerificationError(f"{context}: {key} must be a list of nonempty strings")
    return tuple(value)


def _script_names(row: dict, key: str, context: str) -> tuple[str, ...]:
    values = _text_fragments(row, key, context)
    normalized = tuple(value.casefold() for value in values)
    unknown = set(normalized) - SCRIPT_RANGES.keys()
    if unknown:
        raise VerificationError(
            f"{context}: unsupported scripts in {key}: {', '.join(sorted(unknown))}"
        )
    return normalized


def _finite_number(value: object, *, context: str) -> float:
    if isinstance(value, bool) or not isinstance(value, (float, int)) or not math.isfinite(value):
        raise VerificationError(f"{context} must be a finite number")
    return float(value)


def _parse_region(row: object, context: str) -> RegionRule:
    if not isinstance(row, dict):
        raise VerificationError(f"{context}: each region must be an object")
    allowed = {
        "name",
        "bounds",
        "expect_text",
        "forbid_text",
        "require_scripts",
        "forbid_scripts",
        "script_exceptions",
        "min_edge_density",
        "min_ocr_tokens",
    }
    unknown = set(row) - allowed
    if unknown:
        raise VerificationError(f"{context}: unsupported region keys: {', '.join(sorted(unknown))}")
    name = row.get("name")
    if not isinstance(name, str) or not re.fullmatch(r"[a-z][a-z0-9_-]*", name):
        raise VerificationError(f"{context}: region name must be a lowercase identifier")
    bounds = row.get("bounds")
    if not isinstance(bounds, list) or len(bounds) != 4:
        raise VerificationError(f"{context}.{name}: bounds must have four ratios")
    parsed_bounds = tuple(
        _finite_number(value, context=f"{context}.{name}.bounds") for value in bounds
    )
    x, y, width, height = parsed_bounds
    if x < 0 or y < 0 or width <= 0 or height <= 0 or x + width > 1.000001 or y + height > 1.000001:
        raise VerificationError(f"{context}.{name}: bounds must stay inside the normalized window")
    min_edge = row.get("min_edge_density")
    if min_edge is not None:
        min_edge = _finite_number(min_edge, context=f"{context}.{name}.min_edge_density")
        if min_edge < 0:
            raise VerificationError(f"{context}.{name}: min_edge_density cannot be negative")
    min_tokens = row.get("min_ocr_tokens")
    if min_tokens is not None and (
        isinstance(min_tokens, bool) or not isinstance(min_tokens, int) or min_tokens < 0
    ):
        raise VerificationError(f"{context}.{name}: min_ocr_tokens must be a nonnegative integer")
    return RegionRule(
        name=name,
        bounds=parsed_bounds,
        expect_text=_text_fragments(row, "expect_text", f"{context}.{name}"),
        forbid_text=_text_fragments(row, "forbid_text", f"{context}.{name}"),
        require_scripts=_script_names(row, "require_scripts", f"{context}.{name}"),
        forbid_scripts=_script_names(row, "forbid_scripts", f"{context}.{name}"),
        script_exceptions=_text_fragments(row, "script_exceptions", f"{context}.{name}"),
        min_edge_density=min_edge,
        min_ocr_tokens=min_tokens,
    )


def _parse_edge_rule(row: object, context: str) -> EdgeRule:
    if not isinstance(row, dict):
        raise VerificationError(f"{context}: each edge check must be an object")
    unknown = set(row) - {"side", "band_px", "max_stddev"}
    if unknown:
        raise VerificationError(
            f"{context}: unsupported edge-check keys: {', '.join(sorted(unknown))}"
        )
    side = row.get("side")
    if side not in {"left", "right", "top", "bottom"}:
        raise VerificationError(f"{context}: edge side must be left/right/top/bottom")
    band_px = row.get("band_px", 3)
    if isinstance(band_px, bool) or not isinstance(band_px, int) or not 1 <= band_px <= 64:
        raise VerificationError(f"{context}: band_px must be in 1..=64")
    max_stddev = _finite_number(row.get("max_stddev", 8.0), context=f"{context}.max_stddev")
    if not 0 <= max_stddev <= 255:
        raise VerificationError(f"{context}: max_stddev must be in 0..=255")
    return EdgeRule(side=side, band_px=band_px, max_stddev=max_stddev)


def _parse_filesystem_rule(row: object, context: str) -> FilesystemRule:
    if not isinstance(row, dict):
        raise VerificationError(f"{context}: each filesystem check must be an object")
    allowed = {"name", "root", "kind", "path", "min_count", "max_count", "table"}
    unknown = set(row) - allowed
    if unknown:
        raise VerificationError(
            f"{context}: unsupported filesystem-check keys: {', '.join(sorted(unknown))}"
        )
    name = row.get("name")
    if not isinstance(name, str) or not re.fullmatch(r"[a-z][a-z0-9_-]*", name):
        raise VerificationError(f"{context}: filesystem-check name must be a lowercase identifier")
    root = row.get("root")
    if root not in {"workspace", "app", "backup"}:
        raise VerificationError(f"{context}.{name}: root must be workspace, app, or backup")
    kind = row.get("kind")
    kinds = {
        "changed_files_min_count",
        "unchanged_files_min_count",
        "glob_min_count",
        "glob_max_count",
        "path_exists",
        "path_absent",
        "sqlite_min_rows",
        "sqlite_row_delta_min",
        "history_versions_min",
        "history_version_delta_min",
    }
    if kind not in kinds:
        raise VerificationError(f"{context}.{name}: kind must be one of {', '.join(sorted(kinds))}")
    path = row.get("path", "**/*")
    if (
        not isinstance(path, str)
        or not path
        or "\0" in path
        or Path(path).is_absolute()
        or ".." in Path(path).parts
    ):
        raise VerificationError(f"{context}.{name}: path must be a nonempty relative glob")

    def count(key: str) -> int | None:
        value = row.get(key)
        if value is None:
            return None
        if isinstance(value, bool) or not isinstance(value, int) or value < 0:
            raise VerificationError(f"{context}.{name}: {key} must be a nonnegative integer")
        return value

    min_count = count("min_count")
    max_count = count("max_count")
    if min_count is not None and max_count is not None and min_count > max_count:
        raise VerificationError(f"{context}.{name}: min_count cannot exceed max_count")
    if (
        kind
        in {
            "changed_files_min_count",
            "unchanged_files_min_count",
            "glob_min_count",
            "sqlite_min_rows",
            "sqlite_row_delta_min",
            "history_versions_min",
            "history_version_delta_min",
        }
        and min_count is None
    ):
        raise VerificationError(f"{context}.{name}: {kind} requires min_count")
    if kind == "glob_max_count" and max_count is None:
        raise VerificationError(f"{context}.{name}: glob_max_count requires max_count")
    table = row.get("table")
    if kind in {"history_versions_min", "history_version_delta_min"}:
        if not path.endswith("history.redb"):
            raise VerificationError(f"{context}.{name}: {kind} path must select history.redb files")
    elif kind in {"sqlite_min_rows", "sqlite_row_delta_min"}:
        if not isinstance(table, str) or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", table):
            raise VerificationError(f"{context}.{name}: {kind} requires a simple table name")
        if not path.endswith(".sqlite") and not path.endswith(".sqlite3"):
            raise VerificationError(f"{context}.{name}: {kind} path must select SQLite files")
    elif table is not None:
        raise VerificationError(f"{context}.{name}: table is only valid for SQLite checks")
    return FilesystemRule(
        name=name,
        root=root,
        kind=kind,
        path=path,
        min_count=min_count,
        max_count=max_count,
        table=table,
    )


def load_function_catalog(path: Path | None, scenarios: list[Scenario]) -> dict[str, str]:
    if path is None:
        return {}
    payload = json.loads(path.read_text(encoding="utf-8"))
    catalog = payload.get("required_functions", {})
    if (
        not isinstance(catalog, dict)
        or not catalog
        or any(
            not re.fullmatch(r"[a-z][a-z0-9_.-]*", key)
            or not isinstance(description, str)
            or not description.strip()
            for key, description in catalog.items()
        )
    ):
        raise VerificationError(
            "required_functions must be a nonempty mapping of identifiers to nonempty descriptions"
        )
    covered = {function_id for scenario in scenarios for function_id in scenario.function_ids}
    unknown = covered - catalog.keys()
    missing = catalog.keys() - covered
    if unknown:
        raise VerificationError(
            f"scenario plan covers undeclared functions: {', '.join(sorted(unknown))}"
        )
    if missing:
        raise VerificationError(
            f"required UI functions lack scenarios: {', '.join(sorted(missing))}"
        )
    return dict(catalog)


def load_forbidden_catalog(
    path: Path | None, scenarios: list[Scenario]
) -> dict[str, ForbiddenFunction]:
    if path is None:
        return {}
    payload = json.loads(path.read_text(encoding="utf-8"))
    rows = payload.get("forbidden_functions", {})
    if not isinstance(rows, dict):
        raise VerificationError("forbidden_functions must be a mapping")
    if not rows:
        return {}
    catalog: dict[str, ForbiddenFunction] = {}
    for function_id, row in rows.items():
        if (
            not isinstance(function_id, str)
            or not re.fullmatch(r"[a-z][a-z0-9_.-]*", function_id)
            or not isinstance(row, dict)
        ):
            raise VerificationError("forbidden_functions entries must be named objects")
        unknown = set(row) - {"description", "labels"}
        if unknown:
            raise VerificationError(
                f"{function_id}: unsupported forbidden-function keys: {', '.join(sorted(unknown))}"
            )
        description = row.get("description")
        labels = row.get("labels")
        if not isinstance(description, str) or not description.strip():
            raise VerificationError(f"{function_id}: forbidden function needs a description")
        if not isinstance(labels, dict) or set(labels) != SUPPORTED_LANGUAGES:
            raise VerificationError(
                f"{function_id}: labels must define exactly "
                f"{', '.join(sorted(SUPPORTED_LANGUAGES))}"
            )
        parsed_labels = {}
        for language, values in labels.items():
            parsed_labels[language] = _text_fragments(
                {"labels": values}, "labels", f"{function_id}.{language}"
            )
        catalog[function_id] = ForbiddenFunction(
            description=description,
            labels=parsed_labels,
        )
    covered = {
        function_id for scenario in scenarios for function_id in scenario.forbidden_function_ids
    }
    unknown = covered - catalog.keys()
    missing = catalog.keys() - covered
    if unknown:
        raise VerificationError(
            f"scenario plan forbids undeclared functions: {', '.join(sorted(unknown))}"
        )
    if missing:
        raise VerificationError(
            f"forbidden UI functions lack absence scenarios: {', '.join(sorted(missing))}"
        )
    return catalog
