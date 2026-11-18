"""Platform tool discovery and reproducibility metadata for native drivers."""

from __future__ import annotations

import hashlib
import os
from pathlib import Path
import shutil
import sys
from typing import Callable

from .fixture import absolute
from .models import NotVerified

Invoke = Callable[..., str]


def resolve_tool_command(
    tool_paths: dict[str, Path | None],
    name: str,
) -> str:
    """Return the configured or discovered executable for a native tool."""
    configured = tool_paths.get(name)
    if configured is not None:
        return str(configured)
    return shutil.which(name) or name


def base_environment(
    *,
    native_library_path: Path | None,
    tesseract_data: Path | None,
) -> dict[str, str]:
    """Clone the process environment and apply native-tool overrides."""
    environment = os.environ.copy()
    if native_library_path is not None:
        library_path = str(native_library_path)
        inherited = environment.get("LD_LIBRARY_PATH")
        environment["LD_LIBRARY_PATH"] = (
            f"{library_path}:{inherited}" if inherited else library_path
        )
    if tesseract_data is not None:
        environment["TESSDATA_PREFIX"] = str(tesseract_data)
    return environment


def preflight_tools(
    *,
    tool_paths: dict[str, Path | None],
    ocr_languages: set[str],
    native_library_path: Path | None,
    tesseract_data: Path | None,
    invoke: Invoke,
) -> dict[str, dict]:
    """Validate native tools and return their auditable versions and hashes."""
    if not sys.platform.startswith("linux") or not os.environ.get("DISPLAY"):
        raise NotVerified(
            "native verification currently requires Linux with an X11 DISPLAY"
        )

    commands = {}
    missing = []
    for name in ("xdotool", "import", "tesseract"):
        configured = tool_paths.get(name)
        resolved = str(configured) if configured is not None else shutil.which(name)
        if resolved is None:
            missing.append(name)
        else:
            commands[name] = resolved
    if missing:
        raise NotVerified(
            "native verification dependencies are missing: "
            f"{', '.join(missing)}"
        )

    report: dict[str, dict] = {}
    for name, command in commands.items():
        path = Path(command).resolve()
        if not path.is_file() or not os.access(path, os.X_OK):
            raise NotVerified(
                f"native verification dependency is not executable: {path}"
            )
        with path.open("rb") as reader:
            digest = hashlib.file_digest(reader, "sha256").hexdigest()
        report[name] = {"path": str(path), "sha256": digest}

    report["xdotool"]["version"] = invoke(
        "xdotool", ["--version"]
    ).strip()
    report["import"]["version"] = invoke(
        "import", ["-version"]
    ).strip()
    report["tesseract"]["version"] = invoke(
        "tesseract", ["--version"]
    ).strip()
    language_output = invoke("tesseract", ["--list-langs"]).strip()
    available_languages = {
        line.strip()
        for line in language_output.splitlines()
        if line.strip()
        and not line.casefold().startswith("list of available")
    }
    report["tesseract"]["languages"] = sorted(available_languages)
    requested_languages = {
        item
        for expression in ocr_languages
        for item in expression.split("+")
    }
    unavailable = requested_languages - available_languages
    if unavailable:
        raise NotVerified(
            "Tesseract language packs are unavailable: "
            f"{', '.join(sorted(unavailable))}"
        )
    report["environment"] = {
        "display": os.environ.get("DISPLAY"),
        "tesseract_data": str(tesseract_data) if tesseract_data else None,
        "native_library_path": (
            str(native_library_path) if native_library_path else None
        ),
    }
    return report


def record_tool(
    name: str,
    command: str,
    *,
    invoke: Invoke,
    version_arguments: list[str] | None,
) -> dict:
    """Record a resolved native tool's path, hash, and reported version."""
    path = Path(command).resolve()
    if not path.is_file() or not os.access(path, os.X_OK):
        raise NotVerified(f"native verification dependency is not executable: {path}")
    with path.open("rb") as reader:
        digest = hashlib.file_digest(reader, "sha256").hexdigest()
    return {
        "path": str(path),
        "sha256": digest,
        "version": (
            invoke(name, version_arguments).strip()
            if version_arguments is not None
            else "system"
        ),
    }


def require_ocr_languages(
    tesseract_command: str,
    ocr_languages: set[str],
    *,
    invoke: Invoke,
) -> list[str]:
    """Fail closed when a requested Tesseract language pack is unavailable."""
    output = invoke("tesseract", ["--list-langs"]).strip()
    available = {
        line.strip()
        for line in output.splitlines()
        if line.strip() and not line.casefold().startswith("list of available")
    }
    requested = {
        item for expression in ocr_languages for item in expression.split("+")
    }
    unavailable = requested - available
    if unavailable:
        raise NotVerified(
            "Tesseract language packs are unavailable: "
            f"{', '.join(sorted(unavailable))}"
        )
    return sorted(available)
