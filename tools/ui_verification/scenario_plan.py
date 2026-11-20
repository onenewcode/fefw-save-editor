"""Scenario plan loading, validation entry points, and built-in defaults."""

from __future__ import annotations

import json
import re
from dataclasses import replace
from pathlib import Path

from .models import (
    SUPPORTED_LANGUAGES,
    SUPPORTED_THEMES,
    Scenario,
    VerificationError,
    click_text,
)
from .scenario_action_schema import validate_actions
from .scenario_validation import (
    _parse_edge_rule,
    _parse_filesystem_rule,
    _parse_region,
    _script_names,
    _text_fragments,
)


def load_scenarios(
    path: Path | None,
    *,
    default_language: str = "en-US",
    default_theme: str = "Dark",
    default_ocr_language: str = "eng",
) -> list[Scenario]:
    if path is None:
        return default_scenarios(
            language=default_language,
            theme=default_theme,
            ocr_language=default_ocr_language,
        )
    payload = json.loads(path.read_text(encoding="utf-8"))
    rows = payload.get("scenarios") if isinstance(payload, dict) else None
    if not isinstance(rows, list) or not rows:
        raise VerificationError("scenario plan must contain a nonempty 'scenarios' list")
    scenarios = []
    seen = set()
    for row in rows:
        if not isinstance(row, dict):
            raise VerificationError("each scenario must be an object")
        allowed = {
            "id",
            "session",
            "expect_text",
            "actions",
            "forbid_text",
            "require_scripts",
            "forbid_scripts",
            "regions",
            "edge_checks",
            "filesystem_checks",
            "window_size",
            "fresh_launch",
            "covers",
            "forbids",
            "language",
            "theme",
            "ocr_language",
        }
        unknown = set(row) - allowed
        if unknown:
            raise VerificationError(
                f"scenario contains unsupported keys: {', '.join(sorted(unknown))}"
            )
        name = row.get("id", "")
        if not isinstance(name, str) or not re.fullmatch(r"[a-z0-9_-]+", name) or name in seen:
            raise VerificationError(
                "scenario IDs must be unique lowercase names without path separators"
            )
        seen.add(name)
        if row.get("session") not in {"welcome", "loaded"}:
            raise VerificationError(f"{name}: session must be 'welcome' or 'loaded'")
        language = row.get("language", default_language)
        if language not in SUPPORTED_LANGUAGES:
            raise VerificationError(
                f"{name}: language must be one of {', '.join(sorted(SUPPORTED_LANGUAGES))}"
            )
        theme = row.get("theme", default_theme)
        if theme not in SUPPORTED_THEMES:
            raise VerificationError(
                f"{name}: theme must be one of {', '.join(sorted(SUPPORTED_THEMES))}"
            )
        ocr_language = row.get("ocr_language")
        if ocr_language is None:
            ocr_language = (
                default_ocr_language
                if language == default_language
                else {
                    "en-US": "eng",
                    "zh-CN": "chi_sim+eng",
                    "ja-JP": "jpn+eng",
                }[language]
            )
        if not isinstance(ocr_language, str) or not re.fullmatch(r"[A-Za-z0-9_+-]+", ocr_language):
            raise VerificationError(f"{name}: ocr_language must be a Tesseract language expression")
        expectations = _text_fragments(row, "expect_text", name)
        actions = validate_actions(name, row.get("actions", []))
        window_size = row.get("window_size")
        if window_size is not None:
            if (
                not isinstance(window_size, list)
                or len(window_size) != 2
                or any(
                    isinstance(value, bool)
                    or not isinstance(value, int)
                    or not 200 <= value <= 16384
                    for value in window_size
                )
            ):
                raise VerificationError(
                    f"{name}: window_size must be [width, height] in 200..=16384"
                )
            window_size = tuple(window_size)
        fresh_launch = row.get("fresh_launch", False)
        if not isinstance(fresh_launch, bool):
            raise VerificationError(f"{name}: fresh_launch must be a boolean")
        regions = row.get("regions", [])
        if not isinstance(regions, list):
            raise VerificationError(f"{name}: regions must be a list")
        parsed_regions = tuple(
            _parse_region(region, f"{name}.regions[{index}]")
            for index, region in enumerate(regions)
        )
        if len({region.name for region in parsed_regions}) != len(parsed_regions):
            raise VerificationError(f"{name}: region names must be unique")
        edge_rows = row.get("edge_checks", [])
        if not isinstance(edge_rows, list):
            raise VerificationError(f"{name}: edge_checks must be a list")
        parsed_edges = tuple(
            _parse_edge_rule(edge, f"{name}.edge_checks[{index}]")
            for index, edge in enumerate(edge_rows)
        )
        if len({edge.side for edge in parsed_edges}) != len(parsed_edges):
            raise VerificationError(f"{name}: edge sides must be unique")
        filesystem_rows = row.get("filesystem_checks", [])
        if not isinstance(filesystem_rows, list):
            raise VerificationError(f"{name}: filesystem_checks must be a list")
        parsed_filesystem_rules = tuple(
            _parse_filesystem_rule(check, f"{name}.filesystem_checks[{index}]")
            for index, check in enumerate(filesystem_rows)
        )
        if len({check.name for check in parsed_filesystem_rules}) != len(parsed_filesystem_rules):
            raise VerificationError(f"{name}: filesystem-check names must be unique")
        covers = _text_fragments(row, "covers", name)
        if any(not re.fullmatch(r"[a-z][a-z0-9_.-]*", item) for item in covers):
            raise VerificationError(f"{name}: covers entries must be identifiers")
        forbids = _text_fragments(row, "forbids", name)
        if any(not re.fullmatch(r"[a-z][a-z0-9_.-]*", item) for item in forbids):
            raise VerificationError(f"{name}: forbids entries must be identifiers")
        if len(covers) != len(set(covers)) or len(forbids) != len(set(forbids)):
            raise VerificationError(f"{name}: covers and forbids entries must be unique")
        scenarios.append(
            Scenario(
                id=name,
                session=row["session"],
                expect_text=expectations,
                language=language,
                theme=theme,
                ocr_language=ocr_language,
                actions=tuple(actions),
                forbid_text=_text_fragments(row, "forbid_text", name),
                require_scripts=_script_names(row, "require_scripts", name),
                forbid_scripts=_script_names(row, "forbid_scripts", name),
                regions=parsed_regions,
                edge_rules=parsed_edges,
                filesystem_rules=parsed_filesystem_rules,
                window_size=window_size,
                fresh_launch=fresh_launch,
                function_ids=covers,
                forbidden_function_ids=forbids,
            )
        )
    return scenarios


def default_ocr_language(language: str) -> str:
    return {
        "en-US": "eng",
        "zh-CN": "chi_sim+eng",
        "ja-JP": "jpn+eng",
    }[language]


def default_scenarios(
    *,
    language: str = "en-US",
    theme: str = "Dark",
    ocr_language: str = "eng",
) -> list[Scenario]:
    """Read-only navigation stimuli; each heading must actually be observed."""
    scenarios = [
        Scenario("welcome", "welcome", ("No Save File Loaded", "Open Game Folder")),
        Scenario("units_studio", "loaded", ("Characters", "Unit Studio")),
        Scenario(
            "files_registry",
            "loaded",
            ("Workspace Files Registry",),
            actions=(click_text("Files", match="contains"),),
        ),
        Scenario(
            "pending_changes",
            "loaded",
            ("Pending Changes", "No Pending Changes"),
            actions=(click_text("Changes", match="contains"),),
        ),
        Scenario(
            "history_catalog",
            "loaded",
            ("Version History Catalog",),
            actions=(click_text("History", match="contains"),),
        ),
        Scenario(
            "convoy",
            "loaded",
            ("Storage Warehouse Operations",),
            actions=(
                click_text("Studio", match="contains"),
                click_text("Convoy Storage", match="contains"),
            ),
        ),
        Scenario(
            "economy",
            "loaded",
            ("Treasury", "Game Currencies"),
            actions=(
                click_text("Studio", match="contains"),
                click_text("Treasury & Rules", match="contains"),
            ),
        ),
        Scenario(
            "supports",
            "loaded",
            ("Relationship Matrix Operations",),
            actions=(
                click_text("Studio", match="contains"),
                click_text("Support Matrix", match="contains"),
            ),
        ),
        Scenario(
            "flags",
            "loaded",
            ("Flag Registry Explorer",),
            actions=(
                click_text("Studio", match="contains"),
                click_text("Flag Registry", match="contains"),
            ),
        ),
        Scenario(
            "settings",
            "loaded",
            ("Settings", "Appearance"),
            actions=(click_text("Settings", match="contains"),),
        ),
    ]
    # Apply the requested CLI defaults so a built-in plan honours --language/--theme/
    # --ocr-language instead of always running the compiled-in en-US / Dark / eng.
    return [
        replace(scenario, language=language, theme=theme, ocr_language=ocr_language)
        for scenario in scenarios
    ]
