"""OCR-anchored pointer and keyboard-focus actions."""

from __future__ import annotations

from pathlib import Path
import time

from .models import Options, Scenario, VerificationError


def execute_text_pointer_action(
    scenario: Scenario,
    action: dict,
    index: int,
    driver,
    directory: Path,
    options: Options,
    result: dict,
    entry: dict,
) -> None:
    """Resolve a current visible text target and click or hover it."""
    from PIL import Image

    target_path = directory / f"{scenario.id}.action-{index:02}.png"
    result["window"] = driver.capture(target_path)
    with Image.open(target_path) as image:
        if image.size != (
            result["window"]["width"],
            result["window"]["height"],
        ):
            raise VerificationError(
                "text-target capture dimensions do not match the native window"
            )
    location = driver.locate_text(
        target_path,
        scenario.ocr_language,
        action["value"],
        action.get("match", "exact"),
        action.get("occurrence", 0),
    )
    left, top, width, height = location["chosen"]["bounds"]
    x = left + width / 2 + action.get("offset_x", 0)
    y = top + height / 2 + action.get("offset_y", 0)
    if not (
        0 <= x < result["window"]["width"]
        and 0 <= y < result["window"]["height"]
    ):
        raise VerificationError(
            "resolved click_text target is outside the native window"
        )
    resolved = {
        "kind": "click" if action["kind"] == "click_text" else "move",
        "x": x / result["window"]["width"],
        "y": y / result["window"]["height"],
    }
    entry.update(
        target_capture=str(target_path),
        located_text=location,
        resolved_action=resolved,
    )
    if action["kind"] == "hover_text":
        neutral = directory / f"{scenario.id}.action-{index:02}.neutral.png"
        hovered = directory / f"{scenario.id}.action-{index:02}.hovered.png"
        driver.action({"kind": "move", "x": 0.999, "y": 0.001})
        time.sleep(options.settle)
        result["window"] = driver.capture(neutral)
        driver.action(resolved)
        time.sleep(options.settle)
        result["window"] = driver.capture(hovered)
        changed_pixels = changed_pixels_between(neutral, hovered)
        minimum = action.get("min_changed_pixels", 1)
        entry["hover_assertion"] = {
            "passed": changed_pixels >= minimum,
            "changed_pixels": changed_pixels,
            "minimum": minimum,
            "before": str(neutral),
            "after": str(hovered),
        }
        if changed_pixels < minimum:
            raise VerificationError(
                f"hover_text changed {changed_pixels} pixels, "
                f"below the required {minimum}"
            )
    else:
        driver.action(resolved)


def execute_focus_action(
    scenario: Scenario,
    action: dict,
    index: int,
    driver,
    directory: Path,
    options: Options,
    result: dict,
    entry: dict,
) -> None:
    """Press a focus key and verify that the rendered window changed."""
    from PIL import Image

    neutral = directory / f"{scenario.id}.action-{index:02}.neutral.png"
    focused = directory / f"{scenario.id}.action-{index:02}.focused.png"
    driver.action({"kind": "move", "x": 0.999, "y": 0.001})
    time.sleep(options.settle)
    result["window"] = driver.capture(neutral)
    driver.action({"kind": "key", "value": action["value"]})
    time.sleep(options.settle)
    result["window"] = driver.capture(focused)
    changed_pixels = changed_pixels_between(neutral, focused)
    minimum = action.get("min_changed_pixels", 1)
    entry["focus_assertion"] = {
        "passed": changed_pixels >= minimum,
        "changed_pixels": changed_pixels,
        "minimum": minimum,
        "before": str(neutral),
        "after": str(focused),
        "key": action["value"],
    }
    if changed_pixels < minimum:
        raise VerificationError(
            f"focus_key changed {changed_pixels} pixels, "
            f"below the required {minimum}"
        )


def changed_pixels_between(before: Path, after: Path) -> int:
    """Count pixels that differ between two saved captures."""
    from PIL import Image, ImageChops

    with Image.open(before) as before_image, Image.open(
        after
    ) as after_image:
        return sum(
            ImageChops.difference(
                before_image.convert("RGB"),
                after_image.convert("RGB"),
            )
            .convert("L")
            .point(lambda value: 255 if value else 0)
            .histogram()[-1:]
        )
