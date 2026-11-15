"""Validation for native scenario action objects."""

from __future__ import annotations

import math
import re

from .models import VerificationError
from .scenario_validation import _finite_number


ACTION_KEYS = {
    "click": {"kind", "id", "x", "y"},
    "click_text": {
        "kind",
        "id",
        "value",
        "match",
        "occurrence",
        "offset_x",
        "offset_y",
    },
    "hover_text": {
        "kind",
        "id",
        "value",
        "match",
        "occurrence",
        "offset_x",
        "offset_y",
        "min_changed_pixels",
    },
    "focus_key": {"kind", "id", "value", "min_changed_pixels"},
    "expect_text": {"kind", "id", "value", "timeout"},
    "forbid_text": {"kind", "id", "value", "timeout"},
    "wait_text": {"kind", "id", "value", "timeout"},
    "key": {"kind", "id", "value"},
    "type": {"kind", "id", "value"},
    "scroll": {"kind", "id", "value"},
    "write_workspace_file": {"kind", "id", "path", "content"},
}


def validate_actions(name: str, actions) -> list[dict]:
    """Validate action shapes, values, IDs, and raw-coordinate policy."""
    if not isinstance(actions, list):
        raise VerificationError(f"{name}: actions must be a list")
    for action in actions:
        if not isinstance(action, dict):
            raise VerificationError(f"{name}: each action must be an object")
        _validate_action(name, action)
    action_ids = [action.get("id") for action in actions if action.get("id")]
    if len(action_ids) != len(set(action_ids)):
        raise VerificationError(f"{name}: action ids must be unique")
    return actions


def _validate_action(name: str, action: dict) -> None:
    kind = action.get("kind")
    if kind not in ACTION_KEYS:
        raise VerificationError(f"{name}: unsupported action {kind!r}")
    unknown = set(action) - ACTION_KEYS[kind]
    if unknown:
        raise VerificationError(
            f"{name}: {kind} contains unsupported action keys: "
            f"{', '.join(sorted(unknown))}"
        )
    _validate_action_id(name, action.get("id"))
    if kind == "click":
        _validate_raw_click(name, action)
    elif kind in {"click_text", "hover_text"}:
        _validate_text_target(name, kind, action)
    elif kind == "focus_key":
        _validate_key(name, action, key_name="focus_key")
        _validate_changed_pixels(name, "focus_key", action)
    elif kind in {"expect_text", "forbid_text", "wait_text"}:
        _validate_text_value(name, kind, action.get("value"))
        timeout = _finite_number(
            action.get("timeout", 2.0), context=f"{name}: {kind} timeout"
        )
        if not 0 <= timeout <= 30:
            raise VerificationError(
                f"{name}: {kind} timeout must be in 0..=30 seconds"
            )
    elif kind in {"key", "type"}:
        _validate_text_value(name, kind, action.get("value"))
        if kind == "key":
            _validate_key(name, action, key_name="key")
    elif kind == "scroll":
        _validate_scroll(name, action.get("value"))
    elif kind == "write_workspace_file":
        _validate_workspace_write(name, action)


def _validate_action_id(name: str, action_id) -> None:
    if action_id is not None and (
        not isinstance(action_id, str)
        or not re.fullmatch(r"[a-z][a-z0-9_-]*", action_id)
    ):
        raise VerificationError(f"{name}: action id must be a lowercase identifier")


def _validate_raw_click(name: str, action: dict) -> None:
    """Reject raw screen ratios; text targets are resolved from fresh pixels."""
    values = (action.get("x"), action.get("y"))
    if any(
        isinstance(value, bool)
        or not isinstance(value, (float, int))
        or not math.isfinite(value)
        or not 0 <= value <= 1
        for value in values
    ):
        raise VerificationError(
            f"{name}: click coordinates must be finite ratios from 0 to 1"
        )
    raise VerificationError(
        f"{name}: raw click coordinates are not portable; target visible text "
        "with click_text or cover the behavior in a Rust Headless workflow"
    )


def _validate_text_target(name: str, kind: str, action: dict) -> None:
    _validate_text_value(name, kind, action.get("value"))
    if action.get("match", "exact") not in {"exact", "prefix", "contains"}:
        raise VerificationError(
            f"{name}: {kind} match must be exact, prefix, or contains"
        )
    occurrence = action.get("occurrence", 0)
    if (
        isinstance(occurrence, bool)
        or not isinstance(occurrence, int)
        or not 0 <= occurrence <= 999
    ):
        raise VerificationError(
            f"{name}: {kind} occurrence must be in 0..=999"
        )
    for key in ("offset_x", "offset_y"):
        if key in action:
            offset = _finite_number(action[key], context=f"{name}: {kind} {key}")
            if not -5000 <= offset <= 5000:
                raise VerificationError(
                    f"{name}: {kind} {key} must be in -5000..=5000"
                )
    if kind == "hover_text":
        _validate_changed_pixels(name, kind, action)


def _validate_text_value(name: str, kind: str, value) -> None:
    if not isinstance(value, str) or not value or "\0" in value:
        raise VerificationError(f"{name}: {kind} needs a nonempty 'value'")
    if kind in {"expect_text", "forbid_text", "wait_text", "click_text", "hover_text"}:
        if not value.strip():
            raise VerificationError(f"{name}: {kind} needs a nonempty 'value'")


def _validate_key(name: str, action: dict, *, key_name: str) -> None:
    if not re.fullmatch(r"[A-Za-z0-9_+]+", action["value"]):
        raise VerificationError(
            f"{name}: {key_name} must contain one xdotool key combination"
        )


def _validate_changed_pixels(name: str, kind: str, action: dict) -> None:
    minimum = action.get("min_changed_pixels", 1)
    if (
        isinstance(minimum, bool)
        or not isinstance(minimum, int)
        or not 1 <= minimum <= 10_000_000
    ):
        raise VerificationError(
            f"{name}: {kind} min_changed_pixels must be in 1..=10000000"
        )


def _validate_scroll(name: str, value) -> None:
    if (
        isinstance(value, bool)
        or not isinstance(value, int)
        or not -20 <= value <= 20
        or value == 0
    ):
        raise VerificationError(
            f"{name}: scroll value must be a nonzero integer in -20..=20"
        )


def _validate_workspace_write(name: str, action: dict) -> None:
    path = action.get("path")
    content = action.get("content")
    if (
        not isinstance(path, str)
        or not re.fullmatch(r"[^/\\\0]+", path)
        or path in {".", "..", "Global"}
        or path.casefold().endswith(".bak")
    ):
        raise VerificationError(
            f"{name}: write_workspace_file path must be one safe managed filename"
        )
    if not isinstance(content, str) or "\0" in content:
        raise VerificationError(
            f"{name}: write_workspace_file content must be text without NUL"
        )
