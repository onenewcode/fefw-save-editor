"""Built-in native scenarios and OCR defaults."""

from .models import Scenario, click_text


def default_ocr_language(language: str) -> str:
    return {
        "en-US": "eng",
        "zh-CN": "chi_sim+eng",
        "ja-JP": "jpn+eng",
    }[language]


def default_scenarios() -> list[Scenario]:
    """Read-only navigation stimuli; each heading must actually be observed."""
    return [
        Scenario("welcome", "welcome", ("No Save File Loaded", "Open Folder")),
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
            ("Pending Changes", "Discard All"),
            actions=(click_text("Changes", match="contains"),),
        ),
        Scenario(
            "history_catalog",
            "loaded",
            ("Version History Catalog",),
            actions=(click_text("History", match="contains"),),
        ),
        Scenario(
            "recovery",
            "loaded",
            ("Crash Recovery", "Transactions Are Consistent"),
            actions=(click_text("Recovery", match="contains"),),
        ),
        Scenario(
            "convoy",
            "loaded",
            ("Convoy Storage Warehouse",),
            actions=(
                click_text("Studio", match="contains"),
                click_text("Convoy Storage", match="contains"),
            ),
        ),
        Scenario(
            "economy",
            "loaded",
            ("Treasury", "Rules", "Progression"),
            actions=(
                click_text("Studio", match="contains"),
                click_text("Treasury & Rules", match="contains"),
            ),
        ),
        Scenario(
            "supports",
            "loaded",
            ("Social Relationship Matrix",),
            actions=(
                click_text("Studio", match="contains"),
                click_text("Support Matrix", match="contains"),
            ),
        ),
        Scenario(
            "flags",
            "loaded",
            ("Game Flag Registry",),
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
