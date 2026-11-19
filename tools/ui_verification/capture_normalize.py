"""Retina capture normalization with explicit pixel provenance."""

from __future__ import annotations

from pathlib import Path

from .models import VerificationError


def normalize_retina_capture(path: Path, window: dict) -> None:
    """Scale a Retina capture to the window's point size, rejecting wrong shapes.

    Only a uniform integer scale (1×, 2×, 3× …) of the window's point size is accepted:
    stretching an arbitrary capture would let a frame from a different surface pass the
    size check while depicting the wrong thing. The raw size and detected scale are stored
    on `window` so pixel provenance is recorded apart from the action that produced it.
    """
    from PIL import Image

    expected = (int(window["width"]), int(window["height"]))
    with Image.open(path) as image:
        raw = image.size
        if raw == expected:
            window["capture_raw_size"] = list(raw)
            window["capture_scale"] = 1.0
            return
        if expected[0] == 0 or expected[1] == 0:
            raise VerificationError(
                f"window reports a zero size {expected}; cannot normalize a capture"
            )
        scale_x = raw[0] / expected[0]
        scale_y = raw[1] / expected[1]
        scale = round(scale_x)
        if scale < 1 or abs(scale_x - scale_y) > 0.02 or abs(scale_x - scale) > 0.02:
            raise VerificationError(
                f"macOS capture {raw} is not a uniform integer scale of the window "
                f"{expected} (scale_x={scale_x:.3f}, scale_y={scale_y:.3f}); "
                "refusing to stretch a differently shaped frame"
            )
        resized = image.convert("RGB").resize(expected, Image.Resampling.LANCZOS)
    resized.save(path)
    window["capture_raw_size"] = list(raw)
    window["capture_scale"] = float(scale)
