# Architecture — Main Synchronization

GitHub `refs/heads/main` is authoritative and is mirrored one way to CNB. No other branch,
tag, PR, issue, release, or attachment is copied. The sync workflow never writes to GitHub,
merges commits, creates PRs, deletes refs, or force-pushes. Platform CI is independent of
synchronization.

## Source files

| Path | Responsibility |
| --- | --- |
| `.github/workflows/sync-main.yml` | Main-push, scheduled/manual controller, checkpoint restore and publication |
| `tools/ci/sync_main.py` | Main observation, history checks, backups, GitHub-to-CNB fast-forward pushes, persistent freeze |
| `tools/ci/tests/test_sync_main.py` | Real local Git tests for one-way fast-forwards, state corruption, failures, deletion, rewrites, and races |

## State and backup boundary

The controller runs on GitHub `main` pushes and every 15 minutes in the upstream repository
when the `CNB_REPOSITORY` repository variable is configured. GitHub's built-in token reads
the source; the `CNB_TOKEN` secret can update the mirror. A fixed concurrency group serializes
runs. A local exclusive lock prevents concurrent access to the same state directory.

Each snapshot contains `state.json` and `history.bundle`. State binds the remote URLs,
records each side's last observed commit and the last synchronized commit, and persists
the frozen flag and reason. Credentials use host-scoped Git environment configuration,
not URLs or snapshots. The bundle contains private, content-addressed
`refs/backups/<sha>` refs for observed commits; those refs are never pushed to either server.

Snapshots are GitHub Actions artifacts named `main-sync-state`, requested with 90-day
retention, subject to repository policy. The newest artifact is restored only after checking
that it came from this workflow on upstream main, from a push, schedule, or manual event.
Expired, missing, corrupt, incomplete, or endpoint-mismatched state fails closed. There is no
fallback to an older artifact or implicit new baseline. Explicit initialization requires
identical existing main tips.

The script exports the bundle and state before pushing and again on exit, including failure.
The workflow uploads changed snapshots after a completed sync step even when it failed;
unchanged snapshots are refreshed after seven days to avoid duplicating history every run.
A job killed before upload can leave only the previous artifact; protection covers retained
observations, not commits created and erased between observations. Longer-term recovery
requires archiving snapshots outside artifact retention. Local state files are atomically
replaced individually; an interrupted inconsistent pair is rejected on import.

## Synchronization decisions

Every successful fetch pins the commit in the bundle and compares it with that side's
previous observation. The new tip must contain the previous tip. Equal current tips do not
bypass this check. A successful observation survives failure to read the other side.
Missing main and non-descendant updates persist a freeze without recreating or overwriting
the affected branch. Previous ancestry anchors remain intact after a rewrite.

Identical normal tips are a no-op. When CNB `main` is an ancestor of GitHub `main`, the
controller pushes the GitHub tip to CNB with an explicit `<sha>:refs/heads/main` refspec.
CNB is checked again before pushing. If CNB is ahead or the histories diverge, sync freezes;
it never sends CNB commits to GitHub. Review any useful CNB-only changes and integrate them
through the normal GitHub workflow. The new GitHub `main` must then contain the useful CNB
history, or an administrator must restore the mirror to GitHub `main`, before explicitly
resuming. Normal Git rejects concurrent non-fast-forward updates; the controller never
retries with force. Post-push observations verify the result. Concurrent advancement can
defer convergence to the next run.

## Permissions and CI events

GitHub access is read-only through the workflow token. CNB writes use the repository-scoped
`CNB_TOKEN` secret. The mirror's protection must allow that identity's fast-forward updates
while denying force-push and deletion. GitHub's branch protections remain the primary review
and merge boundary.

The controller adds no skip markers. A GitHub main push starts GitHub CI and the mirror
controller; after the CNB fast-forward, the CNB main-push event starts its Linux CI.
CNB additionally validates current main every six hours, including commits whose skip
marker suppressed push CI. Neither CI nor synchronization creates commits; matching tips
do not generate a synchronization loop.

## Initial setup and recovery

Create a private CNB repository with matching visibility, import only GitHub `main` so its
commit IDs match, and keep `.cnb.yml`, `.cnb/Dockerfile`, and `.ci/config.json` in that mirror.
Set the GitHub repository variable `CNB_REPOSITORY` to the CNB slug and the secret
`CNB_TOKEN` to a CNB token with code read/write access to that repository. Enable CNB
automatic builds and register its cron trigger. The initial GitHub Actions dispatch must
use `initialize=true` once both `main` tips match; later runs restore the trusted
`main-sync-state` artifact. Missing, expired, corrupt, or mismatched state fails closed.

For a frozen run, download its latest state artifact and inspect `reason`, `observed`, and
`blocked_observed`. Preserve any useful commits, restore/integrate through GitHub, reconcile
CNB `main` to the GitHub history, then dispatch with `resume=true`. Resume does not bypass
GitHub ancestry checks. Never reinitialize to current tips after losing a checkpoint; first
restore a trusted state and history bundle. The standalone script accepts local absolute
repository paths for isolated testing; provide `SYNC_GITHUB_TOKEN` and `SYNC_CNB_TOKEN` in
the environment for HTTPS.
