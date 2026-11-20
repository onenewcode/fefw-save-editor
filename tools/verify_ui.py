#!/usr/bin/env python3
"""Command-line entry point for native UI verification."""

from __future__ import annotations

from ui_verification.cli import run_cli
from ui_verification.runner import run_verification


def main(argv: list[str] | None = None) -> int:
    """Run the verifier CLI."""
    return run_cli(argv, run_verification)


if __name__ == "__main__":
    raise SystemExit(main())
