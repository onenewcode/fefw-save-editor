"""Fixture source, link-race, and destination safety regressions."""

from .common import *  # noqa: F403


@unittest.skipUnless(  # noqa: F405
    verify.HAS_SAFE_DIR_FD,  # noqa: F405
    "requires descriptor-relative nofollow support",
)
class FixtureSafetyTests(TemporaryTree):  # noqa: F405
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
                with self.assertRaisesRegex(
                    verify.VerificationError, "link is not allowed"  # noqa: F405
                ):
                    verify.copy_fixture(  # noqa: F405
                        self.source, self.root / f"copy-{directory}"
                    )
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
                manifest = verify.copy_fixture(  # noqa: F405
                    source, self.root / f"copy-{index}"
                )
                self.assertEqual(
                    (self.root / f"copy-{index}" / "Auto").read_bytes(),
                    (self.source / "Auto").read_bytes(),
                )
                self.assertTrue(manifest["files"])

    def test_swapped_file_link_is_rejected_before_read(self):
        outside = self.root / "outside"
        outside.write_bytes(b"must not be copied")
        original_stat = os.stat  # noqa: F405
        original_open = os.open  # noqa: F405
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

        with mock.patch.object(  # noqa: F405
            os, "stat", side_effect=swap_after_stat  # noqa: F405
        ), mock.patch.object(  # noqa: F405
            os, "open", side_effect=inspect_open  # noqa: F405
        ):
            with self.assertRaises(verify.VerificationError):  # noqa: F405
                verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405
        self.assertTrue(swapped)
        self.assertEqual(len(attempted_flags), 1)
        self.assertTrue(attempted_flags[0] & os.O_NOFOLLOW)  # noqa: F405
        self.assertFalse((self.root / "copy/Auto").exists())
        self.assertEqual(outside.read_bytes(), b"must not be copied")

    def test_swapped_directory_link_is_rejected(self):
        directory = self.source / "nested"
        directory.mkdir()
        (directory / "content").write_bytes(b"inside fixture")
        outside = self.root / "outside"
        outside.mkdir()
        (outside / "secret").write_bytes(b"outside fixture")
        original_stat = os.stat  # noqa: F405
        swapped = False

        def swap_after_stat(path, *, dir_fd=None, follow_symlinks=True):
            nonlocal swapped
            result = original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)
            if path == "nested" and dir_fd is not None and not swapped:
                swapped = True
                directory.rename(self.root / "old-nested")
                directory.symlink_to(outside, target_is_directory=True)
            return result

        with mock.patch.object(  # noqa: F405
            os, "stat", side_effect=swap_after_stat  # noqa: F405
        ):
            with self.assertRaises(verify.VerificationError):  # noqa: F405
                verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405
        self.assertTrue(swapped)
        self.assertFalse((self.root / "copy/nested/secret").exists())

    def test_file_replaced_with_directory_does_not_leak_descriptor(self):
        original_stat, original_open = os.stat, os.open  # noqa: F405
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
            with mock.patch.object(  # noqa: F405
                os, "stat", side_effect=swap_after_stat  # noqa: F405
            ), mock.patch.object(  # noqa: F405
                os, "open", side_effect=track_open  # noqa: F405
            ):
                with self.assertRaises(verify.VerificationError):  # noqa: F405
                    verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405
            self.assertIsNotNone(entry_descriptor)
            with self.assertRaises(OSError):
                os.fstat(entry_descriptor)  # noqa: F405
        finally:
            if entry_descriptor is not None:
                try:
                    os.close(entry_descriptor)  # noqa: F405
                except OSError:
                    pass

    def test_growing_file_is_rejected_without_copying_beyond_initial_size(self):
        original = (self.source / "Auto").read_bytes()
        original_fdopen = os.fdopen  # noqa: F405

        def grow_after_open(*args, **kwargs):
            reader = original_fdopen(*args, **kwargs)
            with (self.source / "Auto").open("ab") as writer:
                writer.write(b"new concurrent content")
            return reader

        with mock.patch.object(  # noqa: F405
            os, "fdopen", side_effect=grow_after_open  # noqa: F405
        ):
            with self.assertRaisesRegex(
                verify.VerificationError,  # noqa: F405
                "changed during copying",
            ):
                verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405
        self.assertEqual((self.root / "copy/Auto").read_bytes(), original)

    def test_special_entry_is_rejected_without_opening_it(self):
        os.mkfifo(self.source / "Pipe")  # noqa: F405
        original_open = os.open  # noqa: F405

        def guarded_open(path, flags, mode=0o777, *, dir_fd=None):
            self.assertNotEqual(path, "Pipe")
            return original_open(path, flags, mode, dir_fd=dir_fd)

        with mock.patch.object(  # noqa: F405
            os, "open", side_effect=guarded_open  # noqa: F405
        ):
            with self.assertRaisesRegex(
                verify.VerificationError,  # noqa: F405
                "not a regular file or directory",
            ):
                verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405

    def test_output_inside_source_is_rejected_without_creation(self):
        with self.assertRaisesRegex(
            verify.VerificationError,  # noqa: F405
            "inside the fixture source",
        ):
            verify.copy_fixture(self.source, self.source / "copy")  # noqa: F405
        self.assertFalse((self.source / "copy").exists())

    def test_existing_destination_is_preserved(self):
        destination = self.root / "copy"
        destination.mkdir()
        (destination / "keep").write_bytes(b"existing data")
        with self.assertRaises(verify.VerificationError):  # noqa: F405
            verify.copy_fixture(self.source, destination)  # noqa: F405
        self.assertEqual((destination / "keep").read_bytes(), b"existing data")
        self.assertFalse((destination / "Auto").exists())

    def test_global_only_fixture_does_not_count_as_managed_data(self):
        (self.source / "Auto").unlink()
        (self.source / "Global").write_bytes(b"excluded")
        with self.assertRaisesRegex(
            verify.VerificationError,  # noqa: F405
            "at least one regular managed file",
        ):
            verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405
