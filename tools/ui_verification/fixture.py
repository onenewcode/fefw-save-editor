"""Safe fixture copying and dynamic workspace file creation."""

from __future__ import annotations

from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import stat

from .models import HAS_SAFE_DIR_FD, NotVerified, VerificationError


def absolute(path: Path) -> Path:
    """Normalize spelling without resolving a fixture's symbolic links."""
    return Path(os.path.abspath(os.path.expanduser(path)))


def canonical_root(path: Path) -> Path:
    """Resolve a caller-supplied root once.

    Platform prefixes are symlinks (`/var` and `/tmp` on macOS); resolving the root keeps the
    no-follow walk below it meaningful. Every descendant is still opened with O_NOFOLLOW.
    """
    return Path(os.path.realpath(path))


@contextmanager
def open_directory_without_links(path: Path):
    if not HAS_SAFE_DIR_FD:
        raise NotVerified(
            "safe fixture preparation needs descriptor-relative O_NOFOLLOW support"
        )
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    descriptor = os.open(path.anchor, flags)
    try:
        for part in path.parts[1:]:
            child = os.open(part, flags, dir_fd=descriptor)
            os.close(descriptor)
            descriptor = child
        yield descriptor
    finally:
        os.close(descriptor)


def file_identity(info: os.stat_result) -> tuple:
    return (
        info.st_dev,
        info.st_ino,
        info.st_mode,
        info.st_size,
        info.st_mtime_ns,
        info.st_ctime_ns,
    )


def fixture_exclusion_reason(relative: Path, name: str) -> str | None:
    """Return a policy exclusion before inspecting a fixture entry."""
    if not relative.parts and name == "Global":
        return "omitted before entry inspection"
    return None


def copy_fixture(source: Path, destination: Path) -> dict:
    """Copy regular fixture entries without opening root Global or following links.

    Root Global is discarded by name before stat, open or recursion, regardless of its
    type. Other links/special entries fail the preparation. Partial output stays private
    for inspection.
    """
    source = canonical_root(absolute(source))
    destination = canonical_root(absolute(destination))
    if destination.is_relative_to(source):
        raise VerificationError(
            "fixture destination must not be inside the fixture source"
        )
    manifest = {
        "source": str(source),
        "copy": str(destination),
        "files": [],
        "excluded": [],
    }

    def copy_directory(descriptor: int, target: Path, relative: Path) -> None:
        names = sorted(os.listdir(descriptor))
        managed_names = []
        for name in names:
            exclusion_reason = fixture_exclusion_reason(relative, name)
            if exclusion_reason is None:
                managed_names.append(name)
            else:
                manifest["excluded"].append(
                    {
                        "path": (relative / name).as_posix(),
                        "reason": exclusion_reason,
                    }
                )
        for name in managed_names:
            child_relative = relative / name
            before = os.stat(name, dir_fd=descriptor, follow_symlinks=False)
            if stat.S_ISLNK(before.st_mode):
                raise VerificationError(
                    f"fixture link is not allowed: {child_relative}"
                )
            if stat.S_ISDIR(before.st_mode):
                child = os.open(
                    name,
                    os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW,
                    dir_fd=descriptor,
                )
                try:
                    opened = os.fstat(child)
                    if (opened.st_dev, opened.st_ino) != (before.st_dev, before.st_ino):
                        raise VerificationError(
                            f"fixture directory changed: {child_relative}"
                        )
                    (target / name).mkdir()
                    copy_directory(child, target / name, child_relative)
                    after = os.stat(name, dir_fd=descriptor, follow_symlinks=False)
                    if (after.st_dev, after.st_ino, after.st_mode) != (
                        before.st_dev,
                        before.st_ino,
                        before.st_mode,
                    ):
                        raise VerificationError(
                            f"fixture directory changed during copying: {child_relative}"
                        )
                finally:
                    os.close(child)
            elif stat.S_ISREG(before.st_mode):
                child = os.open(
                    name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=descriptor
                )
                try:
                    if file_identity(os.fstat(child)) != file_identity(before):
                        raise VerificationError(
                            f"fixture file changed before copying: {child_relative}"
                        )
                    digest = hashlib.sha256()
                    copied = 0
                    with os.fdopen(child, "rb", closefd=False) as reader, (
                        target / name
                    ).open("xb") as writer:
                        while copied < before.st_size:
                            block = reader.read(
                                min(1024 * 1024, before.st_size - copied)
                            )
                            if not block:
                                break
                            writer.write(block)
                            digest.update(block)
                            copied += len(block)
                    after = os.stat(name, dir_fd=descriptor, follow_symlinks=False)
                    if (
                        file_identity(os.fstat(child)) != file_identity(before)
                        or file_identity(after) != file_identity(before)
                        or copied != before.st_size
                    ):
                        raise VerificationError(
                            f"fixture file changed during copying: {child_relative}"
                        )
                finally:
                    os.close(child)
                manifest["files"].append(
                    {
                        "path": child_relative.as_posix(),
                        "bytes": copied,
                        "sha256": digest.hexdigest(),
                    }
                )
            else:
                raise VerificationError(
                    f"fixture entry is not a regular file or directory: {child_relative}"
                )
        after_names = sorted(
            name
            for name in os.listdir(descriptor)
            if fixture_exclusion_reason(relative, name) is None
        )
        if after_names != managed_names:
            raise VerificationError(f"fixture directory entries changed: {relative}")

    try:
        with open_directory_without_links(source) as descriptor:
            destination.mkdir()
            copy_directory(descriptor, destination, Path())
    except OSError as error:
        raise VerificationError(
            f"fixture preparation failed without following links: {error}"
        ) from error
    if not manifest["files"]:
        raise VerificationError(
            "fixture must contain at least one regular managed file"
        )
    return manifest


def write_workspace_file(root: Path, name: str, content: str) -> dict:
    """Create one previously absent managed root file without following links."""
    if fixture_exclusion_reason(Path(), name) is not None:
        raise VerificationError(f"refusing to create excluded workspace entry: {name}")
    if Path(name).name != name:
        raise VerificationError("dynamic workspace files must be created at the root")
    data = content.encode("utf-8")
    root = canonical_root(absolute(root))
    with open_directory_without_links(root) as directory:
        descriptor = os.open(
            name,
            os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
            0o600,
            dir_fd=directory,
        )
        try:
            offset = 0
            while offset < len(data):
                offset += os.write(descriptor, data[offset:])
            os.fsync(descriptor)
        finally:
            os.close(descriptor)
    path = root / name
    info = path.stat(follow_symlinks=False)
    if not stat.S_ISREG(info.st_mode) or info.st_size != len(data):
        raise VerificationError(f"dynamic workspace file was not written correctly: {name}")
    return {
        "path": name,
        "bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
    }
