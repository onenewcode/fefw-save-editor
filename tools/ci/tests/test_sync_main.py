"""Exercise synchronization against disposable real Git repositories, never GitHub/CNB."""

import importlib.util
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

MODULE = Path(__file__).resolve().parents[1] / "sync_main.py"
spec = importlib.util.spec_from_file_location("sync_main", MODULE)
sync_main = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync_main)


class MainSyncTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.work = self.root / "work"
        self.work.mkdir()
        self.git(self.work, "init", "-q", "-b", "main")
        self.git(self.work, "config", "user.name", "Sync test")
        self.git(self.work, "config", "user.email", "sync-test@example.invalid")
        self.git(self.work, "config", "commit.gpgsign", "false")
        self.first = self.commit("initial")
        self.remotes = {}
        for side in sync_main.SIDES:
            path = self.root / f"{side}.git"
            self.git(self.work, "clone", "-q", "--bare", str(self.work), str(path))
            self.remotes[side] = str(path)
        self.directory = self.root / "state"

    def git(self, directory, *args):
        result = subprocess.run(
            ["git", "-C", str(directory), *args], capture_output=True, text=True
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.strip()

    def commit(self, message, parent=None):
        if parent:
            self.git(self.work, "checkout", "-q", "--detach", parent)
        file = self.work / f"{message}.txt"
        file.write_text(message)
        self.git(self.work, "add", file.name)
        self.git(self.work, "commit", "-q", "-m", message)
        return self.git(self.work, "rev-parse", "HEAD")

    def set_tip(self, side, sha):
        # Force appears only in this adversarial fixture, never in the synchronizer.
        self.git(
            self.work,
            "push",
            "-q",
            "--force",
            self.remotes[side],
            f"{sha}:refs/heads/main",
        )

    def tip(self, side):
        return self.git(self.remotes[side], "rev-parse", "refs/heads/main")

    def sync(self, **options):
        return sync_main.Synchronizer(self.directory, **self.remotes).run(**options)

    def state(self):
        return json.loads((self.directory / "state.json").read_text())

    def test_first_run_requires_explicit_initialization(self):
        with self.assertRaisesRegex(sync_main.SyncError, "state missing"):
            self.sync()
        self.assertFalse((self.directory / "state.json").exists())
        self.sync(initialize=True)
        self.assertEqual(self.state()["last_synced"], self.first)
        with self.assertRaisesRegex(sync_main.SyncError, "cannot replace"):
            self.sync(initialize=True)

    def test_initialization_requires_identical_tips(self):
        newer = self.commit("newer")
        self.set_tip("github", newer)
        with self.assertRaisesRegex(sync_main.SyncError, "identical main tips"):
            self.sync(initialize=True)
        self.assertEqual(self.tip("cnb"), self.first)
        self.assertFalse((self.directory / "state.json").exists())

    def test_github_fast_forwards_cnb_and_noop_preserves_commit_ids(self):
        self.sync(initialize=True)
        newer = self.commit("from-github")
        self.set_tip("github", newer)
        self.sync()
        self.assertEqual(self.tip("github"), newer)
        self.assertEqual(self.tip("cnb"), newer)
        self.sync()
        self.assertEqual(self.state()["last_synced"], newer)

    def test_cnb_ahead_freezes_without_advancing_github(self):
        self.sync(initialize=True)
        newer = self.commit("from-cnb")
        self.set_tip("cnb", newer)
        with self.assertRaisesRegex(sync_main.SyncError, "CNB main is ahead"):
            self.sync()
        self.assertEqual(self.tip("github"), self.first)
        self.assertEqual(self.tip("cnb"), newer)
        self.assertTrue(self.state()["frozen"])

    def test_other_branches_and_tags_are_not_synchronized(self):
        self.sync(initialize=True)
        other = self.commit("feature")
        self.git(
            self.work,
            "push",
            "-q",
            self.remotes["github"],
            f"{other}:refs/heads/feature",
            f"{other}:refs/tags/v1",
        )
        self.sync()
        refs = self.git(self.remotes["cnb"], "for-each-ref", "--format=%(refname)")
        self.assertEqual(refs, "refs/heads/main")

    def test_divergence_freezes_until_reviewed_changes_are_integrated_on_github(self):
        self.sync(initialize=True)
        left = self.commit("left", self.first)
        right = self.commit("right", self.first)
        self.set_tip("github", left)
        self.set_tip("cnb", right)
        with self.assertRaisesRegex(sync_main.SyncError, "diverged"):
            self.sync()
        self.assertTrue(self.state()["frozen"])
        self.assertEqual(self.tip("github"), left)
        self.assertEqual(self.tip("cnb"), right)
        self.git(self.work, "merge", "--no-edit", left)
        merged = self.git(self.work, "rev-parse", "HEAD")
        self.set_tip("github", merged)
        with self.assertRaisesRegex(sync_main.SyncError, "frozen"):
            self.sync()
        self.sync(resume=True)
        self.assertEqual(self.tip("github"), merged)
        self.assertEqual(self.tip("cnb"), merged)
        self.assertFalse(self.state()["frozen"])

    def test_cnb_repair_to_github_tip_requires_explicit_resume(self):
        self.sync(initialize=True)
        cnb_only = self.commit("cnb-only")
        self.set_tip("cnb", cnb_only)
        with self.assertRaisesRegex(sync_main.SyncError, "CNB main is ahead"):
            self.sync()
        self.set_tip("cnb", self.first)
        with self.assertRaisesRegex(sync_main.SyncError, "rewritten"):
            self.sync()
        self.sync(resume=True)
        self.assertEqual(self.tip("github"), self.first)
        self.assertEqual(self.tip("cnb"), self.first)
        self.assertFalse(self.state()["frozen"])

    def test_rollback_is_detected_before_deciding_sync_direction(self):
        self.sync(initialize=True)
        newer = self.commit("newer")
        self.set_tip("github", newer)
        self.sync()
        self.set_tip("github", self.first)
        with self.assertRaisesRegex(sync_main.SyncError, "rewritten"):
            self.sync()
        self.assertEqual(self.tip("github"), self.first)
        self.assertEqual(self.tip("cnb"), newer)
        with self.assertRaisesRegex(sync_main.SyncError, "rewritten"):
            self.sync(resume=True)
        self.assertEqual(self.state()["observed"]["github"], newer)
        self.set_tip("github", newer)
        with self.assertRaisesRegex(sync_main.SyncError, "frozen"):
            self.sync()
        self.sync(resume=True)

    def test_identical_rewritten_tips_do_not_bypass_detection(self):
        self.sync(initialize=True)
        newer = self.commit("newer")
        self.set_tip("github", newer)
        self.sync()
        for side in sync_main.SIDES:
            self.set_tip(side, self.first)
        with self.assertRaisesRegex(sync_main.SyncError, "rewritten"):
            self.sync()
        self.assertEqual(self.state()["last_synced"], newer)
        restored = self.root / "restored.git"
        restored.mkdir()
        self.git(restored, "init", "--bare", "--quiet")
        self.git(
            restored,
            "fetch",
            str(self.directory / "history.bundle"),
            "refs/backups/*:refs/backups/*",
        )
        self.git(restored, "cat-file", "-e", f"{newer}^{{commit}}")

    def test_missing_branch_freezes_without_recreating_it(self):
        self.sync(initialize=True)
        self.git(self.remotes["cnb"], "update-ref", "-d", "refs/heads/main")
        with self.assertRaisesRegex(sync_main.SyncError, "missing"):
            self.sync()
        self.assertTrue(self.state()["frozen"])
        self.assertEqual(self.git(self.remotes["cnb"], "for-each-ref", "--format=%(refname)"), "")

    def test_corrupt_or_missing_bundle_and_changed_remotes_fail_closed(self):
        self.sync(initialize=True)
        original = (self.directory / "history.bundle").read_bytes()
        (self.directory / "history.bundle").write_bytes(b"broken")
        with self.assertRaises(sync_main.SyncError):
            self.sync()
        (self.directory / "history.bundle").unlink()
        with self.assertRaisesRegex(sync_main.SyncError, "missing history"):
            self.sync()
        (self.directory / "history.bundle").write_bytes(original)
        with self.assertRaisesRegex(sync_main.SyncError, "mismatched remotes"):
            sync_main.Synchronizer(
                self.directory, self.remotes["cnb"], self.remotes["github"]
            ).run()

    def test_failed_push_retains_observed_history(self):
        self.sync(initialize=True)
        newer = self.commit("newer")
        self.set_tip("github", newer)
        original = sync_main.Synchronizer.git

        def reject(instance, *args, **kwargs):
            if args[0] == "push":
                raise sync_main.SyncError("test push rejected")
            return original(instance, *args, **kwargs)

        with patch.object(sync_main.Synchronizer, "git", reject):
            with self.assertRaisesRegex(sync_main.SyncError, "push rejected"):
                self.sync()
        self.assertEqual(self.state()["observed"]["github"], newer)
        self.assertEqual(self.state()["last_synced"], self.first)
        self.set_tip("github", self.first)
        with self.assertRaisesRegex(sync_main.SyncError, "rewritten"):
            self.sync()

    def test_concurrent_advance_does_not_get_overwritten(self):
        self.sync(initialize=True)
        left = self.commit("left", self.first)
        right = self.commit("right", self.first)
        self.set_tip("github", left)
        original = sync_main.Synchronizer.git

        def race(instance, *args, **kwargs):
            if args[0] == "push":
                self.set_tip("cnb", right)
            return original(instance, *args, **kwargs)

        with patch.object(sync_main.Synchronizer, "git", race):
            with self.assertRaisesRegex(sync_main.SyncError, "push failed"):
                self.sync()
        self.assertEqual(self.tip("cnb"), right)

    def test_partial_observation_is_retained_when_other_remote_is_unavailable(self):
        self.sync(initialize=True)
        newer = self.commit("newer")
        self.set_tip("github", newer)
        original = sync_main.Synchronizer.git

        def offline(instance, *args, **kwargs):
            if args[0] == "ls-remote" and self.remotes["cnb"] in args:
                raise sync_main.SyncError("test remote unavailable")
            return original(instance, *args, **kwargs)

        with patch.object(sync_main.Synchronizer, "git", offline):
            with self.assertRaisesRegex(sync_main.SyncError, "unavailable"):
                self.sync()
        self.assertEqual(self.state()["observed"]["github"], newer)
        self.set_tip("github", self.first)
        with self.assertRaisesRegex(sync_main.SyncError, "rewritten"):
            self.sync()

    def test_replacement_history_is_rejected_even_when_it_advances_from_old_base(self):
        self.sync(initialize=True)
        newer = self.commit("newer", self.first)
        self.set_tip("github", newer)
        self.sync()
        replacement = self.commit("replacement", self.first)
        self.set_tip("cnb", replacement)
        with self.assertRaisesRegex(sync_main.SyncError, "rewritten"):
            self.sync()
        self.assertEqual(self.tip("github"), newer)
        self.assertEqual(self.tip("cnb"), replacement)

    def test_lock_and_credential_urls_are_rejected(self):
        self.directory.mkdir()
        (self.directory / "sync.lock").touch()
        with self.assertRaisesRegex(sync_main.SyncError, "locked"):
            self.sync(initialize=True)
        with self.assertRaisesRegex(sync_main.SyncError, "credentials"):
            sync_main.endpoint("https://user:secret@example.invalid/repo.git")

    def test_corrupt_checkpoint_does_not_reinitialize_from_matching_tips(self):
        self.sync(initialize=True)
        (self.directory / "state.json").write_text('{"version":1}')
        with self.assertRaisesRegex(sync_main.SyncError, "invalid state"):
            self.sync()
        with self.assertRaisesRegex(sync_main.SyncError, "cannot replace"):
            self.sync(initialize=True)
        self.assertEqual(self.tip("github"), self.first)
        self.assertEqual(self.tip("cnb"), self.first)


if __name__ == "__main__":
    unittest.main()
