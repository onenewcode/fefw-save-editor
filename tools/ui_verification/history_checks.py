"""Semantic history assertions through the production CLI and `history.redb`.

The application stores versions in redb, never in SQLite. These helpers call the shipped
`fefw-editor history` command, which uses the same `HistoryRepository` reader as the app,
so a count can never come from a synthetic database replica.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

from .models import VerificationError


def read_history_versions(cli_bin: Path, history_dir: Path, workspace_id: int) -> list[dict]:
    """Return version records from the real repository, or fail loudly."""
    if not cli_bin.is_file():
        raise VerificationError(
            f"the production CLI binary is missing: {cli_bin}; "
            "build it with `cargo build -p fefw-cli`"
        )
    try:
        completed = subprocess.run(
            [
                str(cli_bin),
                "history",
                "--history-dir",
                str(history_dir),
                "--workspace-id",
                str(workspace_id),
            ],
            capture_output=True,
            text=True,
            timeout=15,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise VerificationError(f"history reader could not be invoked: {error}") from error
    if completed.returncode != 0:
        raise VerificationError(
            f"history reader failed for {history_dir}: "
            f"{completed.stderr.strip() or completed.stdout.strip()}"
        )
    try:
        payload = json.loads(completed.stdout)
        versions = payload["versions"]
    except (ValueError, KeyError, TypeError) as error:
        raise VerificationError(
            f"history reader returned an invalid payload for {history_dir}: {error}"
        ) from error
    if not isinstance(versions, list):
        raise VerificationError(f"history versions must be a list for {history_dir}")
    return versions


def history_baseline(rule, *, roots: dict[str, Path], cli_bin: Path) -> dict[str, int]:
    """Count committed versions immediately before a scenario runs."""
    if rule.kind != "history_version_delta_min":
        return None
    return {
        path.relative_to(roots[rule.root]).as_posix(): len(
            read_history_versions(cli_bin, path.parent, int(path.parent.name))
        )
        for path in _history_files(rule, roots)
    }


def observe_history_rule(rule, *, roots: dict[str, Path], cli_bin: Path, baseline=None) -> dict:
    """Observe a redb history rule using the production repository reader."""
    databases = []
    for path in _history_files(rule, roots):
        relative = path.relative_to(roots[rule.root]).as_posix()
        versions = read_history_versions(cli_bin, path.parent, int(path.parent.name))
        before = (baseline or {}).get(relative, 0)
        databases.append(
            {
                "path": relative,
                "workspace_id": path.parent.name,
                "versions": len(versions),
                "baseline_versions": before,
                "version_delta": max(0, len(versions) - before),
                "source_kinds": [row.get("source_kind") for row in versions],
            }
        )
    observed = sum(
        row["versions"] if rule.kind == "history_versions_min" else row["version_delta"]
        for row in databases
    )
    return {
        "kind": rule.kind,
        "root": rule.root,
        "path": rule.path,
        "databases": databases,
        "observed_count": observed,
        "required_minimum": rule.min_count,
        "passed": bool(databases) and observed >= (rule.min_count or 0),
        "interpretation": (
            "Versions were read from history.redb through the production "
            "HistoryRepository CLI reader; no SQLite replica is consulted."
        ),
    }


def _history_files(rule, roots: dict[str, Path]) -> list[Path]:
    # Local copy of the path walker: importing filesystem here would create a cycle.
    import fnmatch
    import os
    from pathlib import PurePosixPath

    def matches(relative: Path, pattern: str) -> bool:
        path_parts = relative.as_posix().split("/")
        pattern_parts = PurePosixPath(pattern).parts

        def rec(path_index: int, pattern_index: int) -> bool:
            if pattern_index == len(pattern_parts):
                return path_index == len(path_parts)
            current = pattern_parts[pattern_index]
            if current == "**":
                return rec(path_index, pattern_index + 1) or (
                    path_index < len(path_parts) and rec(path_index + 1, pattern_index)
                )
            return (
                path_index < len(path_parts)
                and fnmatch.fnmatchcase(path_parts[path_index], current)
                and rec(path_index + 1, pattern_index + 1)
            )

        return rec(0, 0)

    root = roots[rule.root]
    files: list[Path] = []

    def walk(directory: Path, relative: Path) -> None:
        for entry in sorted(os.scandir(directory), key=lambda item: item.name):
            child = relative / entry.name
            if entry.is_dir(follow_symlinks=False):
                walk(Path(entry.path), child)
            elif entry.is_file(follow_symlinks=False) and matches(child, rule.path):
                files.append(Path(entry.path))
            else:
                raise VerificationError(
                    f"history assertion encountered an unexpected entry: {child}"
                )

    walk(root, Path())
    files.sort()
    for path in files:
        if path.name != "history.redb" or not path.parent.name.isdigit():
            raise VerificationError(
                f"{rule.name}: history rule must match history.redb inside a "
                f"numeric workspace-id directory, found {path}"
            )
    return files
