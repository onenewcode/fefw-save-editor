"""Function-coverage and forbidden-function catalogs."""

from __future__ import annotations

import json
import re
from pathlib import Path

from .models import (
    ForbiddenFunction,
    SUPPORTED_LANGUAGES,
    Scenario,
    VerificationError,
)
from .scenario_validation import _text_fragments


def load_function_catalog(path: Path | None, scenarios: list[Scenario]) -> dict[str, str]:
    if path is None:
        return {}
    payload = json.loads(path.read_text(encoding="utf-8"))
    catalog = payload.get("required_functions", {})
    if not isinstance(catalog, dict) or not catalog or any(
        not re.fullmatch(r"[a-z][a-z0-9_.-]*", key)
        or not isinstance(description, str)
        or not description.strip()
        for key, description in catalog.items()
    ):
        raise VerificationError(
            "required_functions must be a nonempty mapping of identifiers "
            "to nonempty descriptions"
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
                f"{function_id}: unsupported forbidden-function keys: "
                f"{', '.join(sorted(unknown))}"
            )
        description = row.get("description")
        labels = row.get("labels")
        if not isinstance(description, str) or not description.strip():
            raise VerificationError(
                f"{function_id}: forbidden function needs a description"
            )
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
        function_id
        for scenario in scenarios
        for function_id in scenario.forbidden_function_ids
    }
    unknown = covered - catalog.keys()
    missing = catalog.keys() - covered
    if unknown:
        raise VerificationError(
            "scenario plan forbids undeclared functions: "
            f"{', '.join(sorted(unknown))}"
        )
    if missing:
        raise VerificationError(
            "forbidden UI functions lack absence scenarios: "
            f"{', '.join(sorted(missing))}"
        )
    return catalog
