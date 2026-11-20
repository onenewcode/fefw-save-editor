#!/usr/bin/env python3
"""Mirror GitHub main to CNB, retaining observed history and refusing rewrites.

The state directory is mandatory, exclusive, and must survive between runs. Missing
state requires explicit initialization with identical remote tips. GitHub is read-only;
only refs/heads/main is pushed to CNB. Backup refs exist only inside the exported Git bundle.
"""

import argparse
import base64
import json
import os
import re
import subprocess
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path
from urllib.parse import urlsplit

MAIN = "refs/heads/main"
SIDES = ("github", "cnb")
SHA = re.compile(r"[0-9a-f]{40}(?:[0-9a-f]{24})?\Z")


class SyncError(RuntimeError):
    """A failed prerequisite or unsafe synchronization attempt."""


def git_env():
    env = os.environ.copy()
    env["GIT_TERMINAL_PROMPT"] = "0"
    env["GIT_CONFIG_NOSYSTEM"] = "1"
    env["GIT_CONFIG_GLOBAL"] = os.devnull
    entries = []
    for host, username, variable in (
        ("github.com", "x-access-token", "SYNC_GITHUB_TOKEN"),
        ("cnb.cool", "cnb", "SYNC_CNB_TOKEN"),
    ):
        if token := env.get(variable):
            value = base64.b64encode(f"{username}:{token}".encode()).decode()
            entries.append((f"http.https://{host}/.extraheader", f"Authorization: Basic {value}"))
    env["GIT_CONFIG_COUNT"] = str(len(entries))
    for index, (key, value) in enumerate(entries):
        env[f"GIT_CONFIG_KEY_{index}"] = key
        env[f"GIT_CONFIG_VALUE_{index}"] = value
    return env


def endpoint(value):
    parsed = urlsplit(value)
    if parsed.username or parsed.password or parsed.query or parsed.fragment:
        raise SyncError("remote URLs must not contain credentials, queries, or fragments")
    if parsed.scheme:
        if parsed.scheme != "https" or not parsed.netloc:
            raise SyncError(
                "remote URLs must use HTTPS (local absolute paths are allowed for tests)"
            )
    elif not Path(value).is_absolute():
        raise SyncError("local remotes must be absolute paths")
    return value.rstrip("/")


@contextmanager
def state_lock(directory):
    directory.mkdir(parents=True, exist_ok=True)
    lock = directory / "sync.lock"
    try:
        fd = os.open(lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
    except FileExistsError as error:
        raise SyncError(
            "state directory is locked; investigate a previous run before removing sync.lock"
        ) from error
    try:
        os.close(fd)
        yield
    finally:
        lock.unlink()


class Synchronizer:
    def __init__(self, directory, github, cnb):
        self.directory = Path(directory)
        self.remotes = {"github": endpoint(github), "cnb": endpoint(cnb)}
        if self.remotes["github"] == self.remotes["cnb"]:
            raise SyncError("the two remotes must differ")
        self.repository = None
        self.state = None
        self.env = git_env()

    def git(self, *args, check=True):
        result = subprocess.run(
            ["git", "-C", str(self.repository), *args],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=180,
        )
        if check and result.returncode:
            raise SyncError(f"git {args[0]} failed: {result.stderr.strip()}")
        return result

    def ancestor(self, before, after):
        result = self.git("merge-base", "--is-ancestor", before, after, check=False)
        if result.returncode not in (0, 1):
            raise SyncError("cannot establish commit ancestry")
        return result.returncode == 0

    def load(self, initialize):
        path = self.directory / "state.json"
        bundle = self.directory / "history.bundle"
        if not path.exists():
            if not initialize or bundle.exists():
                raise SyncError(
                    "state missing; restore the last snapshot or explicitly initialize identical main tips"
                )
            self.state = {
                "version": 1,
                "remotes": self.remotes,
                "observed": {},
                "last_synced": None,
                "frozen": False,
                "reason": "",
            }
            return
        if initialize:
            raise SyncError("initialization cannot replace existing state")
        try:
            state = json.loads(path.read_text())
            valid = (
                state["version"] == 1
                and state["remotes"] == self.remotes
                and isinstance(state["frozen"], bool)
                and isinstance(state["reason"], str)
                and isinstance(state["observed"], dict)
                and set(state["observed"]) == set(SIDES)
                and all(
                    isinstance(sha, str) and SHA.fullmatch(sha)
                    for sha in state["observed"].values()
                )
                and (state["last_synced"] is None or SHA.fullmatch(state["last_synced"]))
            )
        except (KeyError, TypeError, ValueError) as error:
            raise SyncError("invalid state; restore a trusted snapshot") from error
        if not valid or not bundle.is_file():
            raise SyncError("invalid state, mismatched remotes, or missing history bundle")
        self.git("bundle", "verify", str(bundle.resolve()))
        self.git("fetch", "--no-tags", str(bundle.resolve()), "refs/backups/*:refs/backups/*")
        for sha in [*state["observed"].values(), state["last_synced"]]:
            if sha:
                self.git("cat-file", "-e", f"{sha}^{{commit}}")
        self.state = state

    def observe(self, resume=False):
        tips = {}
        for side, remote in self.remotes.items():
            result = self.git("ls-remote", "--heads", "--", remote, MAIN)
            if not result.stdout.strip():
                self.freeze(f"{side} main is missing; deletion is never propagated")
            self.git("fetch", "--no-tags", "--", remote, MAIN)
            sha = self.git("rev-parse", "FETCH_HEAD^{commit}").stdout.strip()
            if not SHA.fullmatch(sha):
                raise SyncError("remote returned an invalid commit")
            self.git("update-ref", f"refs/backups/{sha}", sha)
            previous = self.state["observed"].get(side)
            if previous and not self.ancestor(previous, sha):
                # A manually repaired CNB mirror may be reset to the authoritative
                # GitHub tip. Accept that exact repair only with explicit resume;
                # all other rewrites remain frozen.
                if resume and side == "cnb" and sha == tips.get("github"):
                    self.state["observed"][side] = sha
                    tips[side] = sha
                    continue
                self.state["blocked_observed"] = {side: sha}
                self.freeze(
                    f"{side} main history was rewritten; previous {previous}, observed {sha}"
                )
            if previous and not self.state["frozen"]:
                # Retain a successful observation even if reading the other side fails.
                self.state["observed"][side] = sha
            tips[side] = sha
        return tips

    def freeze(self, reason):
        self.state["frozen"] = True
        self.state["reason"] = reason
        raise SyncError(reason)

    def export(self):
        if self.state is None:
            return
        # A fresh state with incomplete observations must never become a baseline.
        if set(self.state["observed"]) != set(SIDES):
            return
        bundle = self.directory / "history.bundle.tmp"
        self.git("bundle", "create", str(bundle.resolve()), "--all")
        self.git("bundle", "verify", str(bundle.resolve()))
        os.replace(bundle, self.directory / "history.bundle")
        state = self.directory / "state.json.tmp"
        with state.open("w") as output:
            json.dump(self.state, output, indent=2)
            output.write("\n")
            output.flush()
            os.fsync(output.fileno())
        os.replace(state, self.directory / "state.json")

    def run(self, initialize=False, resume=False):
        with (
            state_lock(self.directory),
            tempfile.TemporaryDirectory(prefix="main-sync-") as temporary,
        ):
            self.repository = Path(temporary) / "history.git"
            self.repository.mkdir()
            self.git("init", "--bare", "--quiet")
            self.load(initialize)
            try:
                tips = self.observe(resume=resume)
                if initialize and tips["github"] != tips["cnb"]:
                    raise SyncError(
                        "initialization requires identical main tips; import main before enabling sync"
                    )
                if self.state["frozen"] and not resume:
                    raise SyncError(
                        f"synchronization is frozen: {self.state['reason']}; repair history, then resume explicitly"
                    )
                self.state["observed"] = tips
                github_tip, cnb_tip = tips["github"], tips["cnb"]
                if github_tip == cnb_tip:
                    source = target = None
                elif self.ancestor(cnb_tip, github_tip):
                    source, target = "github", "cnb"
                else:
                    if self.ancestor(github_tip, cnb_tip):
                        self.freeze(
                            "CNB main is ahead of GitHub main; GitHub is authoritative, "
                            "reconcile CNB to GitHub before resuming"
                        )
                    self.freeze(
                        "GitHub main and CNB main diverged; GitHub is authoritative, "
                        "reconcile CNB to GitHub before resuming"
                    )
                self.state.update(frozen=False, reason="")
                self.state.pop("blocked_observed", None)
                # Retain fetched objects and the pre-push observations even if push fails.
                self.export()
                if target:
                    current = self.git(
                        "ls-remote", "--heads", "--", self.remotes[target], MAIN
                    ).stdout.split()
                    if not current or current[0] != tips[target]:
                        raise SyncError(
                            "target changed during synchronization; retry with fresh observations"
                        )
                    # No force, tags, other branches, deletion, or merge commits.
                    self.git(
                        "push",
                        "--porcelain",
                        "--",
                        self.remotes[target],
                        f"{tips[source]}:{MAIN}",
                    )
                    final = self.observe(resume=resume)
                    self.state["observed"] = final
                    if final["github"] != final["cnb"]:
                        raise SyncError(
                            "main advanced during synchronization; retry on the next run"
                        )
                self.state["last_synced"] = self.state["observed"]["github"]
                return f"CNB main mirrored from GitHub at {self.state['last_synced']}"
            finally:
                self.export()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--github", required=True)
    parser.add_argument("--cnb", required=True)
    parser.add_argument("--state-dir", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--initialize", action="store_true")
    mode.add_argument("--resume", action="store_true")
    args = parser.parse_args()
    try:
        print(Synchronizer(args.state_dir, args.github, args.cnb).run(args.initialize, args.resume))
    except (SyncError, OSError, subprocess.TimeoutExpired) as error:
        print(f"main sync stopped: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
