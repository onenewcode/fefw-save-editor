"""Filesystem and SQLite assertions for native scenario plans."""

from __future__ import annotations

import fnmatch
import hashlib
import os
from pathlib import Path, PurePosixPath
import sqlite3
import stat

from .fixture import fixture_exclusion_reason
from .models import FilesystemRule, VerificationError


def _matches_glob(relative: Path, pattern: str) -> bool:
    """Match a relative POSIX path with `**` spanning zero or more components."""
    path_parts = relative.as_posix().split("/")
    pattern_parts = PurePosixPath(pattern).parts

    def rec(path_index: int, pattern_index: int) -> bool:
        if pattern_index == len(pattern_parts):
            return path_index == len(path_parts)
        current = pattern_parts[pattern_index]
        if current == "**":
            return rec(path_index, pattern_index + 1) or (
                path_index < len(path_parts)
                and rec(path_index + 1, pattern_index)
            )
        return (
            path_index < len(path_parts)
            and fnmatch.fnmatchcase(path_parts[path_index], current)
            and rec(path_index + 1, pattern_index + 1)
        )

    return rec(0, 0)


def workspace_file_snapshot(root: Path) -> dict[str, dict]:
    """Hash managed workspace files without inspecting excluded entries."""
    if not root.is_dir() or root.is_symlink():
        raise VerificationError(f"workspace root is unavailable or linked: {root}")
    files: dict[str, dict] = {}

    def walk(directory: Path, relative: Path) -> None:
        try:
            entries = sorted(os.scandir(directory), key=lambda entry: entry.name)
        except OSError as error:
            raise VerificationError(
                f"workspace directory could not be enumerated: {relative}: {error}"
            ) from error
        for entry in entries:
            child = relative / entry.name
            if fixture_exclusion_reason(relative, entry.name) is not None:
                continue
            try:
                info = entry.stat(follow_symlinks=False)
            except OSError as error:
                raise VerificationError(
                    f"workspace entry could not be inspected: {child}: {error}"
                ) from error
            if stat.S_ISLNK(info.st_mode):
                raise VerificationError(f"workspace link is not allowed: {child}")
            if stat.S_ISDIR(info.st_mode):
                walk(Path(entry.path), child)
            elif stat.S_ISREG(info.st_mode):
                with Path(entry.path).open("rb") as reader:
                    digest = hashlib.file_digest(reader, "sha256").hexdigest()
                files[child.as_posix()] = {
                    "bytes": info.st_size,
                    "sha256": digest,
                }
            else:
                raise VerificationError(
                    f"workspace entry is not a regular file or directory: {child}"
                )

    walk(root, Path())
    return files


def _safe_glob(root: Path, pattern: str) -> list[Path]:
    """Return regular matches while discarding excluded names before inspection."""
    if not root.is_dir() or root.is_symlink():
        raise VerificationError(f"glob root is unavailable or linked: {root}")
    matches: list[Path] = []

    def walk(directory: Path, relative: Path) -> None:
        try:
            entries = sorted(os.scandir(directory), key=lambda entry: entry.name)
        except OSError as error:
            raise VerificationError(
                f"filesystem assertion could not enumerate {relative}: {error}"
            ) from error
        for entry in entries:
            child = relative / entry.name
            if fixture_exclusion_reason(relative, entry.name) is not None:
                continue
            try:
                info = entry.stat(follow_symlinks=False)
            except OSError as error:
                raise VerificationError(
                    f"filesystem assertion could not inspect {child}: {error}"
                ) from error
            if stat.S_ISLNK(info.st_mode):
                raise VerificationError(
                    f"filesystem assertion encountered a link: {child}"
                )
            if stat.S_ISDIR(info.st_mode):
                walk(Path(entry.path), child)
            elif stat.S_ISREG(info.st_mode):
                if _matches_glob(child, pattern):
                    matches.append(Path(entry.path))
            else:
                raise VerificationError(
                    f"filesystem assertion encountered a special entry: {child}"
                )

    walk(root, Path())
    return sorted(matches)


def sqlite_row_counts(rule: FilesystemRule, root: Path) -> dict[str, int]:
    """Read configured table counts without creating or writing a database."""
    counts = {}
    for database in _safe_glob(root, rule.path):
        try:
            connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
            try:
                row = connection.execute(
                    f'SELECT COUNT(*) FROM "{rule.table}"'
                ).fetchone()
                counts[database.relative_to(root).as_posix()] = (
                    int(row[0]) if row else 0
                )
            finally:
                connection.close()
        except sqlite3.Error as error:
            raise VerificationError(
                f"SQLite assertion failed for {database}: {error}"
            ) from error
    return counts


def filesystem_rule_baseline(
    rule: FilesystemRule, *, roots: dict[str, Path]
) -> dict | None:
    """Capture what this rule compares against, immediately before the scenario runs.

    Both delta kinds need a per-scenario baseline. Using the run-initial fixture for file
    deltas let an earlier scenario's write satisfy a later scenario's threshold, so a pass
    could come from someone else's edit.
    """
    root = roots[rule.root]
    if rule.kind == "sqlite_row_delta_min":
        return sqlite_row_counts(rule, root)
    if rule.kind in {"history_versions_min", "history_version_delta_min"}:
        from .history_checks import history_baseline

        return history_baseline(rule, roots=roots, cli_bin=roots.get("cli_bin"))
    if rule.kind in {"changed_files_min_count", "unchanged_files_min_count"}:
        return workspace_file_snapshot(root)
    return None


def observe_filesystem_rule(
    rule: FilesystemRule,
    *,
    roots: dict[str, Path],
    fixture_manifest: dict,
    baseline: dict | None = None,
    cli_bin=None,
) -> dict:
    root = roots[rule.root]
    if rule.kind in {"changed_files_min_count", "unchanged_files_min_count"}:
        current = workspace_file_snapshot(root)
        # A scenario-local baseline is authoritative; the run-initial manifest is only a
        # fallback for a plan that skipped the pre-scenario capture.
        initial = {
            row["path"]: row["sha256"] for row in fixture_manifest["files"]
        }
        if baseline is not None:
            initial = {
                path: row["sha256"] for path, row in baseline.items()
            }
        scoped = {
            path: digest
            for path, digest in initial.items()
            if _matches_glob(Path(path), rule.path)
        }
        changed = sum(
            current[path]["sha256"] != digest
            for path, digest in scoped.items()
            if path in current
        )
        unchanged = sum(
            current[path]["sha256"] == digest
            for path, digest in scoped.items()
            if path in current
        )
        added = sorted(
            path
            for path in current.keys() - initial.keys()
            if _matches_glob(Path(path), rule.path)
        )
        removed = sorted(
            path
            for path in initial.keys() - current.keys()
            if _matches_glob(Path(path), rule.path)
        )
        observed_count = (
            changed
            if rule.kind == "changed_files_min_count"
            else unchanged
        )
        passed = observed_count >= (rule.min_count or 0)
        observation = {
            "kind": rule.kind,
            "root": rule.root,
            "path": rule.path,
            "required_minimum": rule.min_count,
            "observed_count": observed_count,
            "changed_existing": changed,
            "unchanged_existing": unchanged,
            "added": added,
            "removed": removed,
        }
    else:
        matches = _safe_glob(root, rule.path)
        observation = {
            "kind": rule.kind,
            "root": rule.root,
            "path": rule.path,
            "matches": [path.relative_to(root).as_posix() for path in matches],
            "observed_count": len(matches),
        }
        if rule.kind == "glob_min_count":
            passed = len(matches) >= (rule.min_count or 0)
            observation["required_minimum"] = rule.min_count
        elif rule.kind == "glob_max_count":
            passed = len(matches) <= (rule.max_count or 0)
            observation["required_maximum"] = rule.max_count
        elif rule.kind == "path_exists":
            passed = bool(matches)
        elif rule.kind == "path_absent":
            passed = not matches
        elif rule.kind in {"sqlite_min_rows", "sqlite_row_delta_min"}:
            counts = sqlite_row_counts(rule, root)
            passed = bool(matches)
            databases = []
            for database in matches:
                relative = database.relative_to(root).as_posix()
                count = counts[relative]
                before = (baseline or {}).get(relative, 0)
                delta = max(0, count - before)
                databases.append(
                    {
                        "path": relative,
                        "table": rule.table,
                        "rows": count,
                        "baseline_rows": before,
                        "row_delta": delta,
                    }
                )
                observed = (
                    delta
                    if rule.kind == "sqlite_row_delta_min"
                    else count
                )
                passed = passed and observed >= (rule.min_count or 0)
            observation["databases"] = databases
            observation["required_minimum"] = rule.min_count
        elif rule.kind in {"history_versions_min", "history_version_delta_min"}:
            from .history_checks import observe_history_rule

            observation = observe_history_rule(
                rule,
                roots={**roots, "cli_bin": cli_bin},
                baseline=baseline,
            )
        else:  # pragma: no cover - parser and this branch share one closed set.
            raise AssertionError(f"unhandled filesystem rule: {rule.kind}")
    observation["passed"] = observation.get("passed", passed)
    return observation
