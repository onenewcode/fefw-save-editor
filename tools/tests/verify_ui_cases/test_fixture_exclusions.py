"""Fixture exclusion and inventory regressions."""

from .common import *  # noqa: F403


@unittest.skipUnless(  # noqa: F405
    verify.HAS_SAFE_DIR_FD,  # noqa: F405
    "requires descriptor-relative nofollow support",
)
class FixtureExclusionTests(TemporaryTree):  # noqa: F405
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
                    os.open,  # noqa: F405
                    os.stat,  # noqa: F405
                    os.listdir,  # noqa: F405
                )
                descriptor_paths = {}
                inspected = []

                def checked_path(path, directory=None):
                    if isinstance(path, int):
                        result = descriptor_paths.get(path)
                    elif directory is not None:
                        result = descriptor_paths[directory] / path
                    else:
                        result = Path(path)  # noqa: F405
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
                    return original_stat(
                        path, dir_fd=dir_fd, follow_symlinks=follow_symlinks
                    )

                def guarded_listdir(path):
                    checked_path(path)
                    return original_listdir(path)

                destination = self.root / f"copy-{entry_type}"
                with mock.patch.object(  # noqa: F405
                    os, "open", side_effect=guarded_open  # noqa: F405
                ), mock.patch.object(  # noqa: F405
                    os, "stat", side_effect=guarded_stat  # noqa: F405
                ), mock.patch.object(  # noqa: F405
                    os, "listdir", side_effect=guarded_listdir  # noqa: F405
                ):
                    manifest = verify.copy_fixture(source, destination)  # noqa: F405

                self.assertTrue(inspected)
                self.assertEqual(
                    (destination / "Auto").read_bytes(), b"managed fixture"
                )
                self.assertFalse((destination / "Global").exists())
                self.assertEqual(
                    [entry["path"] for entry in manifest["files"]], ["Auto"]
                )
                self.assertEqual(manifest["excluded"][0]["path"], "Global")

    def test_exclusion_is_exact_and_only_at_fixture_root(self):
        (self.source / "global").write_bytes(b"lowercase")
        (self.source / "Global.bak").write_bytes(b"suffix")
        (self.source / "sub").mkdir()
        (self.source / "sub/Global").write_bytes(b"nested")
        manifest = verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405
        self.assertEqual(
            {entry["path"] for entry in manifest["files"]},
            {"Auto", "global", "sub/Global"},
        )
        for entry in manifest["files"]:
            content = (self.source / entry["path"]).read_bytes()
            self.assertEqual(entry["sha256"], hashlib.sha256(content).hexdigest())  # noqa: F405
            self.assertEqual(entry["bytes"], len(content))
        self.assertIn(
            {"path": "Global.bak", "reason": "backup omitted before entry inspection"},
            manifest["excluded"],
        )

    def test_backup_entries_are_skipped_before_stat_or_open_at_any_depth(self):
        nested = self.source / "nested"
        nested.mkdir()
        (nested / "Chapter.bak").write_bytes(b"nested backup")
        backup_directory = self.source / "Archive.BAK"
        backup_directory.mkdir()
        (backup_directory / "secret").write_bytes(b"must not be traversed")
        backup_link = self.source / "Auto.Bak"
        backup_link.symlink_to(self.source / "Auto")

        original_stat, original_open = os.stat, os.open  # noqa: F405

        def guarded_stat(path, *, dir_fd=None, follow_symlinks=True):
            if isinstance(path, str) and path.casefold().endswith(".bak"):
                self.fail(f"backup was inspected with stat: {path}")
            return original_stat(path, dir_fd=dir_fd, follow_symlinks=follow_symlinks)

        def guarded_open(path, flags, mode=0o777, *, dir_fd=None):
            if isinstance(path, str) and path.casefold().endswith(".bak"):
                self.fail(f"backup was inspected with open: {path}")
            return original_open(path, flags, mode, dir_fd=dir_fd)

        with mock.patch.object(  # noqa: F405
            os, "stat", side_effect=guarded_stat  # noqa: F405
        ), mock.patch.object(  # noqa: F405
            os, "open", side_effect=guarded_open  # noqa: F405
        ):
            manifest = verify.copy_fixture(self.source, self.root / "copy")  # noqa: F405

        self.assertEqual(
            {entry["path"] for entry in manifest["files"]},
            {"Auto"},
        )
        self.assertEqual(
            {entry["path"] for entry in manifest["excluded"]},
            {"Archive.BAK", "Auto.Bak", "nested/Chapter.bak"},
        )
        self.assertFalse((self.root / "copy/Archive.BAK").exists())
        self.assertFalse((self.root / "copy/Auto.Bak").exists())
