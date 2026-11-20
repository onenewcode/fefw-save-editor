"""Fixture inventory, exclusion, link-race, and destination safety regressions."""

import hashlib
import os
import unittest
from pathlib import Path
from unittest import mock

import ui_verification as verify
from ui_verification.models import HAS_SAFE_DIR_FD

from .common import TemporaryTree


@unittest.skipUnless(
    HAS_SAFE_DIR_FD,
    "requires descriptor-relative nofollow support",
)
class FixtureExclusionTests(TemporaryTree):
    def test_root_global_is_never_inspected_for_any_entry_type(self):
        for entry_type in ("file", "directory", "symlink", "broken_symlink"):
            with self.subTest(entry_type=entry_type):
                source = self.root / entry_type
                source.mkdir()
                (source / "Auto").write_bytes(b"managed fixture")
                protected = source / "Global"
                if entry_type == "file":
                    protected.write_bytes(b"excluded bytes")
                elif entry_type == "directory":
                    protected.mkdir()
                    (protected / "protected").write_bytes(b"excluded bytes")
                else:
                    target = self.root / f"{entry_type}-target"
                    if entry_type == "symlink":
                        target.mkdir()
                        (target / "protected").write_bytes(b"excluded bytes")
                    protected.symlink_to(target, target_is_directory=True)

                original_open, original_stat, original_listdir = (
                    os.open,
                    os.stat,
                    os.listdir,
                )
                descriptor_paths = {}
                inspected = []

                def checked_path(path, directory=None):
                    if isinstance(path, int):
                        result = descriptor_paths.get(path)
                    elif directory is not None:
                        result = descriptor_paths[directory] / path
                    else:
                        result = Path(path)
                    if result is not None:
                        self.assertFalse(result.is_relative_to(protected), str(result))
                        inspected.append(result)
                    return result

                def guarded_open(path, flags, mode=0o777, *, dir_fd=None):
                    resolved = checked_path(path, dir_fd)
                    descriptor = original_open(path, flags, mode, dir_fd=dir_fd)
                    descriptor_paths[descriptor] = resolved
                    return descriptor

                def guarded_stat(path, *, dir_fd=None, follow_symlinks=True):
                    checked_path(path, dir_fd)
                    return original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)

                def guarded_listdir(path):
                    checked_path(path)
                    return original_listdir(path)

                destination = self.root / f"copy-{entry_type}"
                with (
                    mock.patch.object(os, "open", side_effect=guarded_open),
                    mock.patch.object(os, "stat", side_effect=guarded_stat),
                    mock.patch.object(os, "listdir", side_effect=guarded_listdir),
                ):
                    manifest = verify.copy_fixture(source, destination)

                self.assertTrue(inspected)
                self.assertEqual((destination / "Auto").read_bytes(), b"managed fixture")
                self.assertFalse((destination / "Global").exists())
                self.assertEqual([entry["path"] for entry in manifest["files"]], ["Auto"])
                self.assertEqual(manifest["excluded"][0]["path"], "Global")

    def test_exclusion_is_exact_and_only_at_fixture_root(self):
        (self.source / "global").write_bytes(b"lowercase")
        (self.source / "sub").mkdir()
        (self.source / "sub/Global").write_bytes(b"nested")
        manifest = verify.copy_fixture(self.source, self.root / "copy")
        self.assertEqual(
            {entry["path"] for entry in manifest["files"]},
            {"Auto", "global", "sub/Global"},
        )
        for entry in manifest["files"]:
            content = (self.source / entry["path"]).read_bytes()
            self.assertEqual(entry["sha256"], hashlib.sha256(content).hexdigest())
            self.assertEqual(entry["bytes"], len(content))


@unittest.skipUnless(
    HAS_SAFE_DIR_FD,
    "requires descriptor-relative nofollow support",
)
class FixtureSafetyTests(TemporaryTree):
    def test_other_file_and_directory_links_are_rejected(self):
        for directory in (False, True):
            with self.subTest(directory=directory):
                target = self.root / f"outside-{directory}"
                if directory:
                    target.mkdir()
                    (target / "content").write_bytes(b"outside fixture")
                else:
                    target.write_bytes(b"outside fixture")
                link = self.source / "Link"
                link.symlink_to(target, target_is_directory=directory)
                with self.assertRaisesRegex(verify.VerificationError, "link is not allowed"):
                    verify.copy_fixture(self.source, self.root / f"copy-{directory}")
                link.unlink()

    def test_source_or_ancestor_link_is_resolved_before_the_no_follow_walk(self):
        # Platform prefixes such as /var and /tmp are symlinks on macOS; the caller-supplied
        # root is resolved once, then every descendant is opened without following links.
        ancestor = self.root / "linked-parent"
        ancestor.symlink_to(self.root, target_is_directory=True)
        direct = self.root / "linked-fixture"
        direct.symlink_to(self.source, target_is_directory=True)
        for index, source in enumerate((direct, ancestor / "fixture")):
            with self.subTest(source=source):
                manifest = verify.copy_fixture(source, self.root / f"copy-{index}")
                self.assertEqual(
                    (self.root / f"copy-{index}" / "Auto").read_bytes(),
                    (self.source / "Auto").read_bytes(),
                )
                self.assertTrue(manifest["files"])

    def test_swapped_file_link_is_rejected_before_read(self):
        outside = self.root / "outside"
        outside.write_bytes(b"must not be copied")
        original_stat = os.stat
        original_open = os.open
        attempted_flags = []
        swapped = False

        def swap_after_stat(path, *, dir_fd=None, follow_symlinks=True):
            nonlocal swapped
            result = original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)
            if path == "Auto" and dir_fd is not None and not swapped:
                swapped = True
                (self.source / "Auto").unlink()
                (self.source / "Auto").symlink_to(outside)
            return result

        def inspect_open(path, flags, mode=0o777, *, dir_fd=None):
            if path == "Auto":
                attempted_flags.append(flags)
            return original_open(path, flags, mode, dir_fd=dir_fd)

        with (
            mock.patch.object(os, "stat", side_effect=swap_after_stat),
            mock.patch.object(os, "open", side_effect=inspect_open),
        ):
            with self.assertRaises(verify.VerificationError):
                verify.copy_fixture(self.source, self.root / "copy")
        self.assertTrue(swapped)
        self.assertEqual(len(attempted_flags), 1)
        self.assertTrue(attempted_flags[0] & os.O_NOFOLLOW)
        self.assertFalse((self.root / "copy/Auto").exists())
        self.assertEqual(outside.read_bytes(), b"must not be copied")

    def test_swapped_directory_link_is_rejected(self):
        directory = self.source / "nested"
        directory.mkdir()
        (directory / "content").write_bytes(b"inside fixture")
        outside = self.root / "outside"
        outside.mkdir()
        (outside / "secret").write_bytes(b"outside fixture")
        original_stat = os.stat
        swapped = False

        def swap_after_stat(path, *, dir_fd=None, follow_symlinks=True):
            nonlocal swapped
            result = original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)
            if path == "nested" and dir_fd is not None and not swapped:
                swapped = True
                directory.rename(self.root / "old-nested")
                directory.symlink_to(outside, target_is_directory=True)
            return result

        with mock.patch.object(os, "stat", side_effect=swap_after_stat):
            with self.assertRaises(verify.VerificationError):
                verify.copy_fixture(self.source, self.root / "copy")
        self.assertTrue(swapped)
        self.assertFalse((self.root / "copy/nested/secret").exists())

    def test_file_replaced_with_directory_does_not_leak_descriptor(self):
        original_stat, original_open = os.stat, os.open
        entry_descriptor = None
        swapped = False

        def swap_after_stat(path, *, dir_fd=None, follow_symlinks=True):
            nonlocal swapped
            result = original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)
            if path == "Auto" and dir_fd is not None and not swapped:
                swapped = True
                (self.source / "Auto").unlink()
                (self.source / "Auto").mkdir()
            return result

        def track_open(path, flags, mode=0o777, *, dir_fd=None):
            nonlocal entry_descriptor
            descriptor = original_open(path, flags, mode, dir_fd=dir_fd)
            if path == "Auto":
                entry_descriptor = descriptor
            return descriptor

        try:
            with (
                mock.patch.object(os, "stat", side_effect=swap_after_stat),
                mock.patch.object(os, "open", side_effect=track_open),
            ):
                with self.assertRaises(verify.VerificationError):
                    verify.copy_fixture(self.source, self.root / "copy")
            self.assertIsNotNone(entry_descriptor)
            with self.assertRaises(OSError):
                os.fstat(entry_descriptor)
        finally:
            if entry_descriptor is not None:
                try:
                    os.close(entry_descriptor)
                except OSError:
                    pass

    def test_growing_file_is_rejected_without_copying_beyond_initial_size(self):
        original = (self.source / "Auto").read_bytes()
        original_fdopen = os.fdopen

        def grow_after_open(*args, **kwargs):
            reader = original_fdopen(*args, **kwargs)
            with (self.source / "Auto").open("ab") as writer:
                writer.write(b"new concurrent content")
            return reader

        with mock.patch.object(os, "fdopen", side_effect=grow_after_open):
            with self.assertRaisesRegex(
                verify.VerificationError,
                "changed during copying",
            ):
                verify.copy_fixture(self.source, self.root / "copy")
        self.assertEqual((self.root / "copy/Auto").read_bytes(), original)

    def test_special_entry_is_rejected_without_opening_it(self):
        os.mkfifo(self.source / "Pipe")
        original_open = os.open

        def guarded_open(path, flags, mode=0o777, *, dir_fd=None):
            self.assertNotEqual(path, "Pipe")
            return original_open(path, flags, mode, dir_fd=dir_fd)

        with mock.patch.object(os, "open", side_effect=guarded_open):
            with self.assertRaisesRegex(
                verify.VerificationError,
                "not a regular file or directory",
            ):
                verify.copy_fixture(self.source, self.root / "copy")

    def test_output_inside_source_is_rejected_without_creation(self):
        with self.assertRaisesRegex(
            verify.VerificationError,
            "inside the fixture source",
        ):
            verify.copy_fixture(self.source, self.source / "copy")
        self.assertFalse((self.source / "copy").exists())

    def test_existing_destination_is_preserved(self):
        destination = self.root / "copy"
        destination.mkdir()
        (destination / "keep").write_bytes(b"existing data")
        with self.assertRaises(verify.VerificationError):
            verify.copy_fixture(self.source, destination)
        self.assertEqual((destination / "keep").read_bytes(), b"existing data")
        self.assertFalse((destination / "Auto").exists())

    def test_global_only_fixture_does_not_count_as_managed_data(self):
        (self.source / "Auto").unlink()
        (self.source / "Global").write_bytes(b"excluded")
        with self.assertRaisesRegex(
            verify.VerificationError,
            "at least one regular managed file",
        ):
            verify.copy_fixture(self.source, self.root / "copy")
