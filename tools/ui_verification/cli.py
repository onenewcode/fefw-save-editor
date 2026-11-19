"""Command-line interface for native UI verification."""

from __future__ import annotations

import argparse
from pathlib import Path
import sys
from typing import Callable

from .models import (
    Options,
    SUPPORTED_LANGUAGES,
    SUPPORTED_THEMES,
    VerificationError,
)


def run_cli(
    argv: list[str] | None, run_verification: Callable[[Options], dict]
) -> int:
    """Run the native verifier and convert checked failures to exit code 1."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--fixture-dir",
        type=Path,
        required=True,
        help="explicitly prepared disposable fixture; never an implicit user save path",
    )
    parser.add_argument("--app-bin", type=Path, default=Options.app_bin)
    parser.add_argument(
        "--cli-bin",
        type=Path,
        default=Options.cli_bin,
        help="fefw-editor CLI binary used for production history.redb assertions",
    )
    parser.add_argument("--output-dir", type=Path, default=Options.output_dir)
    parser.add_argument(
        "--scenario-plan",
        type=Path,
        help="JSON scenarios with checked actions and required OCR text markers",
    )
    parser.add_argument("--window-title", default=Options.window_title)
    parser.add_argument("--timeout", type=float, default=Options.timeout)
    parser.add_argument("--settle", type=float, default=Options.settle)
    parser.add_argument("--ocr-language", default=Options.ocr_language)
    parser.add_argument(
        "--xdotool-path",
        type=Path,
        help="explicit xdotool executable; defaults to PATH lookup",
    )
    parser.add_argument(
        "--import-path",
        type=Path,
        help="explicit ImageMagick import executable; defaults to PATH lookup",
    )
    parser.add_argument(
        "--screencapture-path",
        type=Path,
        help="explicit macOS screencapture executable; defaults to PATH lookup",
    )
    parser.add_argument(
        "--swiftc-path",
        type=Path,
        help="explicit Swift compiler used to build the macOS probe; defaults to PATH lookup",
    )
    parser.add_argument(
        "--powershell-path",
        type=Path,
        help="explicit Windows PowerShell executable; defaults to PATH lookup",
    )
    parser.add_argument(
        "--tesseract-path",
        type=Path,
        help="explicit Tesseract executable; defaults to PATH lookup",
    )
    parser.add_argument(
        "--tesseract-data",
        type=Path,
        help="explicit TESSDATA_PREFIX directory",
    )
    parser.add_argument(
        "--native-library-path",
        type=Path,
        help="explicit native tool library directory, prepended to LD_LIBRARY_PATH",
    )
    parser.add_argument(
        "--language",
        choices=sorted(SUPPORTED_LANGUAGES),
        default=Options.language,
        help="isolated UI and catalog locale",
    )
    parser.add_argument(
        "--theme",
        choices=sorted(SUPPORTED_THEMES),
        default=Options.theme,
        help="isolated appearance mode",
    )
    options = Options(**vars(parser.parse_args(argv)))
    try:
        return run_verification(options)["exit_code"]
    except (VerificationError, OSError) as error:
        print(f"[FAILED] {error}", file=sys.stderr)
        return 1

