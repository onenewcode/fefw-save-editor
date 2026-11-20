"""Window and pointer actions shared by every scenario step."""

from __future__ import annotations

import hashlib
import stat
import time
from pathlib import Path

from PIL import Image

from .fixture import write_workspace_file
from .models import Options, Scenario, VerificationError
from .scenario_pointer_actions import execute_focus_action, execute_text_pointer_action
from .text_analysis import normalize_text, text_contains


def apply_window_size(
    scenario: Scenario,
    driver,
    options: Options,
    result: dict,
) -> None:
    """Apply an optional scenario-specific native window size."""
    if scenario.window_size is None:
        return
    current = driver.inspect_window(driver.window_id)
    requested = scenario.window_size
    if (current["width"], current["height"]) == requested:
        return
    entry = {
        "action": {
            "kind": "resize_window",
            "width": requested[0],
            "height": requested[1],
        },
        "status": "failed",
        "window_before": current,
    }
    result["actions"].append(entry)
    entry["window"] = driver.resize(*requested)
    entry["status"] = "completed"
    time.sleep(options.settle)


def execute_scenario_actions(
    scenario: Scenario,
    driver,
    directory: Path,
    options: Options,
    result: dict,
    *,
    workspace_roots: dict[str, Path],
) -> None:
    """Run scenario actions in order while retaining a diagnostic trace."""
    for index, action in enumerate(scenario.actions):
        entry = {"action": action, "status": "failed"}
        result["actions"].append(entry)
        if action["kind"] in {"click_text", "hover_text"}:
            execute_text_pointer_action(
                scenario,
                action,
                index,
                driver,
                directory,
                options,
                result,
                entry,
            )
        elif action["kind"] == "focus_key":
            execute_focus_action(
                scenario,
                action,
                index,
                driver,
                directory,
                options,
                result,
                entry,
            )
        elif action["kind"] in {"expect_text", "forbid_text", "wait_text"}:
            execute_text_assertion_action(
                scenario,
                action,
                index,
                driver,
                directory,
                result,
                entry,
            )
        elif action["kind"] == "write_workspace_file":
            entry["written_file"] = write_workspace_file(
                workspace_roots["workspace"],
                action["path"],
                action["content"],
            )
        else:
            resolved = dict(action)
            if action["kind"] == "type":
                resolved["value"] = action["value"].replace(
                    "{workspace}", str(workspace_roots["workspace"])
                )
            driver.action(resolved)
        entry["status"] = "completed"
        time.sleep(options.settle)
    time.sleep(options.settle)


def capture_scene(scenario: Scenario, driver, directory: Path, result: dict) -> Path:
    """Capture and hash the final native frame for one scenario."""

    screenshot = directory / f"{scenario.id}.png"
    result["screenshot"] = str(screenshot)
    result["window"] = driver.capture(screenshot)
    if not screenshot.exists() or not stat.S_ISREG(screenshot.lstat().st_mode):
        raise VerificationError("capture did not produce a new regular screenshot file")
    with Image.open(screenshot) as image:
        image.load()
        expected_size = (
            result["window"]["width"],
            result["window"]["height"],
        )
        if image.size != expected_size:
            raise VerificationError(
                f"capture dimensions {image.size} do not match native window {expected_size}"
            )
        result["pixel_sha256"] = hashlib.sha256(image.convert("RGB").tobytes()).hexdigest()
    # Pixel provenance is recorded apart from the action that produced the frame: window
    # identity, foreground process, geometry and (where the adapter reports it) the raw
    # capture size and scale factor. Identical bytes alone never prove a task outcome.
    window = result["window"]
    result["pixel_provenance"] = {
        "screenshot": str(screenshot),
        "window_id": window.get("id"),
        "window_pid": window.get("pid"),
        "window_title": window.get("title"),
        "geometry": {
            "width": window.get("width"),
            "height": window.get("height"),
        },
        "capture_raw_size": window.get("capture_raw_size"),
        "capture_scale": window.get("capture_scale"),
        "pixel_sha256": result["pixel_sha256"],
        "note": (
            "Provenance only; matching pixels do not by themselves prove that an interaction "
            "caused the frame or that the task succeeded."
        ),
    }
    return screenshot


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
        action_screenshot = directory / f"{scenario.id}.action-{index:02}.attempt-{attempts:02}.png"
        result["window"] = driver.capture(action_screenshot)
        observed_text = driver.read_text(action_screenshot, scenario.ocr_language)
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
            f"{action['kind']} failed for {action['value']!r} after {attempts} observation(s)"
        )
