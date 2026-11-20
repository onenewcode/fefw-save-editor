"""Built-in native scenarios and OCR defaults."""

from dataclasses import replace

from .models import Scenario, click_text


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
