"""Retrying OCR assertions embedded in a native action sequence."""

from __future__ import annotations

from pathlib import Path
import time

from .models import Scenario, VerificationError
from .text_analysis import normalize_text, text_contains


def execute_text_assertion_action(
    scenario: Scenario,
    action: dict,
    index: int,
    driver,
    directory: Path,
    result: dict,
    entry: dict,
) -> None:
    """Observe visible text until an expectation passes or times out."""
    deadline = time.monotonic() + action.get("timeout", 2.0)
    attempts = 0
    observed_text = ""
    action_screenshot = None
    while True:
        attempts += 1
        action_screenshot = (
            directory
            / f"{scenario.id}.action-{index:02}.attempt-{attempts:02}.png"
        )
        result["window"] = driver.capture(action_screenshot)
        observed_text = driver.read_text(
            action_screenshot, scenario.ocr_language
        )
        if action["kind"] == "forbid_text":
            matched = not text_contains(observed_text, action["value"])
        else:
            matched = text_contains(observed_text, action["value"])
        if matched or time.monotonic() >= deadline:
            break
        time.sleep(min(0.2, max(0.0, deadline - time.monotonic())))
    entry["text_assertion"] = {
        "kind": action["kind"],
        "expected": action["value"],
        "passed": matched,
        "attempts": attempts,
        "screenshot": str(action_screenshot),
        "observed": normalize_text(observed_text)[:1200],
    }
    if not matched:
        raise VerificationError(
            f"{action['kind']} failed for {action['value']!r} "
            f"after {attempts} observation(s)"
        )
