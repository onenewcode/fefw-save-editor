# Architecture — Main Synchronization

Only `refs/heads/main` is synchronized between GitHub and CNB. No other branch, tag,
PR, issue, release, or attachment is copied. The sync workflow never merges commits,
creates PRs, deletes refs, or force-pushes. Platform CI is independent of synchronization.

## Source files

| Path | Responsibility |
| --- | --- |
| `.github/workflows/sync-main.yml` | Scheduled/manual controller, App identity, checkpoint restore and publication |
| `tools/sync_main.py` | Main observation, history checks, backups, fast-forward pushes, persistent freeze |
| `tools/tests/test_ci_sync.py` | Real local Git tests for both directions, state corruption, failures, deletion, rewrites, and races |

## State and backup boundary

The controller runs every 15 minutes in the upstream GitHub repository when
`CNB_REPOSITORY` and `SYNC_APP_ID` are configured. A fixed concurrency group serializes runs.
A local exclusive lock prevents concurrent access to the same state directory.

Each snapshot contains `state.json` and `history.bundle`. State binds the remote URLs,
records each side's last observed commit and the last synchronized commit, and persists
the frozen flag and reason. Credentials use host-scoped Git environment configuration,
not URLs or snapshots. The bundle contains private, content-addressed
`refs/backups/<sha>` refs for observed commits; those refs are never pushed to either server.

Snapshots are GitHub Actions artifacts named `main-sync-state`, requested with 90-day
retention, subject to repository policy. The newest artifact is restored only after checking
that it came from this workflow on upstream main, from a schedule or manual event. Expired,
missing, corrupt, incomplete, or endpoint-mismatched state fails closed. There is no fallback
to an older artifact or implicit new baseline. Explicit initialization requires identical
existing main tips.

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

Identical normal tips are a no-op. If one tip is an ancestor of the other, the behind side
receives a normal, explicit `<sha>:refs/heads/main` push. The target is checked again before
pushing. Normal Git rejects concurrent non-fast-forward updates; the controller never
retries with force. Post-push observations verify the result. Concurrent advancement can
defer convergence to the next run.

Independent histories freeze synchronization. Recovery consists of manually restoring or
integrating retained histories, followed by explicit `--resume`. Resume still enforces all
ancestry checks and cannot accept a destructive rewrite. CI failure never resets either
remote or turns code synchronization into a passing build.

## Permissions and CI events

GitHub pushes use an installation token from a repository-scoped App with Contents write
and Workflows write, because synchronized commits can modify workflow files. No PR
permission is needed. CNB writes use a repository-scoped access token. Both servers must
allow the bot's fast-forward update while denying force-push and deletion.

The controller adds no skip markers. GitHub and CNB main-push events run their own CI.
CNB additionally validates current main every six hours, including commits whose skip
marker suppressed push CI. Neither CI nor synchronization creates commits; matching tips
do not generate a synchronization loop.
