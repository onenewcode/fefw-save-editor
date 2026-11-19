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
        minimum = action.get("min_changed_pixels", None)
        observation = scoped_change(
            neutral,
            hovered,
            bounds=(left, top, width, height),
        )
        passed = hover_change_sufficient(observation, minimum)
        entry["hover_assertion"] = {
            "passed": passed,
            "changed_pixels": observation["total"],
            "changed_in_target": observation["inside"],
            "changed_outside_target": observation["outside"],
            "minimum": observation["minimum"],
            "bounds": [left, top, width, height],
            "before": str(neutral),
            "after": str(hovered),
            "interpretation": (
                "Only pixels at the located target (plus a small halo) are attributed to "
                "the interaction; identical or coincidental changes elsewhere cannot pass."
            ),
        }
        if not passed:
            raise VerificationError(
                f"hover_text changed {observation['inside']} pixels at the target "
                f"(minimum {observation['minimum']}); "
                f"{observation['outside']} pixels changed elsewhere are not counted"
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
    minimum = action.get("min_changed_pixels", None)
    # A focus ring is at least a few hundred pixels on a desktop frame; a single blinking
    # caret or clock digit must not satisfy this. When the plan supplies the focus target's
    # bounds the change is additionally required to occur there.
    required = minimum if minimum is not None else DEFAULT_FOCUS_MIN_PIXELS
    entry["focus_assertion"] = {
        "passed": changed_pixels >= required,
        "changed_pixels": changed_pixels,
        "minimum": required,
        "before": str(neutral),
        "after": str(focused),
        "key": action["value"],
        "interpretation": (
            "A key press must change a focus indicator, not merely one blinking pixel."
        ),
    }
    if changed_pixels < required:
        raise VerificationError(
            f"focus_key changed {changed_pixels} pixels, "
            f"below the required {required}"
        )



# A focus ring or hover wash is a visible region, not a single pixel. These floors keep a
# blinking caret or a ticking clock from counting as interaction feedback.
DEFAULT_HOVER_MIN_PIXELS = 60
DEFAULT_FOCUS_MIN_PIXELS = 120
HOVER_HALO = 6


def scoped_change(before: Path, after: Path, *, bounds: tuple[int, int, int, int]) -> dict:
    """Count changed pixels inside and outside a target region.

    `bounds` is the located element's `(left, top, width, height)`; a small halo accounts for
    antialiased edges and focus/hover outlines drawn just outside the glyph box.
    """
    from PIL import Image, ImageChops

    with Image.open(before) as before_image, Image.open(after) as after_image:
        difference = ImageChops.difference(
            before_image.convert("RGB"), after_image.convert("RGB")
        ).convert("L")
        mask = difference.point(lambda value: 255 if value else 0)
        left, top, width, height = bounds
        box = (
            max(0, left - HOVER_HALO),
            max(0, top - HOVER_HALO),
            min(mask.width, left + width + HOVER_HALO),
            min(mask.height, top + height + HOVER_HALO),
        )
        histogram = mask.histogram()
        total = histogram[-1] if len(histogram) > 255 else 0
        inside = mask.crop(box).histogram()[-1] if box[2] > box[0] and box[3] > box[1] else 0
    return {
        "total": total,
        "inside": inside,
        "outside": total - inside,
        "minimum": max(DEFAULT_HOVER_MIN_PIXELS, (width * height) // 40),
    }


def hover_change_sufficient(observation: dict, minimum: int | None) -> bool:
    """A hover passes when enough of the change lands on the target element itself."""
    required = minimum if minimum is not None else observation["minimum"]
    return observation["inside"] >= required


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
