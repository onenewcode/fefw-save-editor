# CNB setup and recovery

The repository provides main-only synchronization and independent CNB CI. A checkout does
not provision remote repositories, credentials, Runners, or branch rules.

## Operate CNB through its CLI

Use the official `cnb` CLI for repository administration, pipeline settings, build triggers,
status, and logs. The commands below were checked against CLI 1.24.2. Git object transfer
still uses Git; the CNB CLI also provides its HTTPS credential helper.

Inspect login, the destination, and available organizations first:

```bash
cnb --version
cnb status
cnb organizations list-top-groups --role Owner --page-size 100 --verbose
cnb repositories get-repos --search fefw --role Developer --page-size 100 --verbose
cnb repositories get-by-id --repo onenewcode/fefw-save-editor --verbose
```

Create the destination with the same visibility as GitHub. This project's GitHub repository
is private, so its destination must not default to public:

```bash
cnb repositories create-repo --slug onenewcode --name fefw-save-editor \
  --visibility private --verbose
```

An authenticated CLI is not necessarily authorized to create repositories. Creation needs
`group-resource:rw`. The default `cnb_cli` OAuth application can return HTTP 403, error
10025, stating that the operation requires the user in person and the application lacks
that scope, even when the account owns the organization. Do not retry with broader
visibility or assume login refresh grants extra scopes. Use the normal repository-creation
page in an already authorized CNB web session, then return to the CLI to verify the result.
An appropriately scoped access token supplied locally through `CNB_TOKEN` is another supported
CLI identity. Do not print the token or put it in a Git URL. The same OAuth application can
read a repository and trigger builds while being denied `repo-manage:rw` operations such as
changing branch protection; each operation's authorization must be checked separately.

For an empty destination, register its remote before using the CLI's credential helper.
CLI 1.24.2 deliberately rejects credential requests for hosts not present in Git remotes.
Use only the committed main tip for the initial import, with no force or other refs:

```bash
git remote add cnb https://cnb.cool/onenewcode/fefw-save-editor.git
git fetch origin main
git -c credential.https://cnb.cool.helper= \
  -c 'credential.https://cnb.cool.helper=!cnb git-credential' \
  -c credential.https://cnb.cool.useHttpPath=true \
  push cnb origin/main:refs/heads/main
```

If the remote is already configured, inspect its URL rather than overwriting it. Verify
the imported main's SHA with `cnb git get-branch --repo onenewcode/fefw-save-editor
--branch main --verbose` before initializing the synchronization checkpoint.

Once the destination exists, inspect its settings before changing them:

```bash
cnb git list-branches --repo onenewcode/fefw-save-editor --page-size 100 --verbose
cnb git-settings get-pipeline-settings --repo onenewcode/fefw-save-editor --verbose
cnb git-settings list-branch-protections --repo onenewcode/fefw-save-editor --verbose
```

After importing main and setting up the catalog attachment and native nodes below, enable
automatic builds only if inspection shows they are disabled, then register the committed
cron configuration. These settings can require an identity with `repo-manage:rw`:

```bash
cnb git-settings put-pipeline-settings --repo onenewcode/fefw-save-editor \
  --auto-trigger --cron-auto-trigger
cnb build build-crontab-sync --repo onenewcode/fefw-save-editor --branch main
cnb build start-build --repo onenewcode/fefw-save-editor --branch main \
  --event api_trigger --sync false
```

Keep the returned build number (`sn`) and query its result; successful submission is not
a passing CI run:

```bash
cnb build get-build-status --repo onenewcode/fefw-save-editor --sn BUILD_NUMBER --verbose
cnb build get-build-logs --repo onenewcode/fefw-save-editor --sha COMMIT_SHA --page-size 10 --verbose
```

To test a local pipeline-configuration edit against an already uploaded source commit,
pass the file contents through the CLI's `--config` argument without shell interpolation:

```bash
python3 - <<'PY'
from pathlib import Path
import subprocess

subprocess.run([
    "cnb", "build", "start-build",
    "--repo", "onenewcode/fefw-save-editor", "--branch", "main",
    "--event", "api_trigger", "--sync", "false",
    "--config", Path(".cnb.yml").read_text(),
], check=True)
PY
```

A configuration override uploads neither local source files nor Git commits. Scripts
referenced by that configuration must already exist in the selected remote commit.
Repository creation and CLI build submission do not authorize committing or pushing local
work; follow the project's Git workflow for those operations.

## Repository and credentials

1. Create the CNB repository and import GitHub main, preserving commit IDs. Do not initialize
   an unrelated README. Both main tips must agree for the first synchronization run.
2. Enable CNB automatic builds at the repository and root-organization levels. Keep
   `.cnb.yml`, `.cnb/Dockerfile`, and `.ci/config.json` on both platforms.
3. On GitHub, set repository variable `CNB_REPOSITORY` to the CNB slug, such as
   `organization/project`, without a scheme or `.git`.
4. Install a GitHub App on this repository only, granting Contents read/write and Workflows
   read/write. Set variable `SYNC_APP_ID` and secret `SYNC_APP_PRIVATE_KEY`. No PR permission
   is needed. Do not substitute the default workflow token: the App identity permits pushes
   to trigger ordinary GitHub CI. The sync job remains disabled until both `CNB_REPOSITORY`
   and `SYNC_APP_ID` are configured, so a repository URL alone does not activate it.
5. Set GitHub secret `CNB_TOKEN` to a CNB access token with code read/write permission for
   this repository. A read-only deployment token cannot push. Tokens never enter URLs,
   checkpoint artifacts, or command output.
6. Configure both main branches to reject force-push and deletion and permit the dedicated
   sync identity's fast-forward updates. Check required-check/review rules explicitly: the
   tool does not bypass them and does not create PRs when rejected.
7. Manually dispatch **Sync main with CNB** on main with `initialize=true` once. Later
   runs restore its checkpoint. Initialization is not a recovery procedure for lost state.

CNB downloads its catalog from a commit attachment in this same private repository. The
attachment location is `cnb_catalog` in `.ci/config.json`. Upload the original catalog
archive with CNB CLI's `git post-commit-asset-upload-url`, PUT its unchanged bytes to the
returned upload URL, then confirm the returned verification URL. Use permanent retention
(`ttl=0`). Check `git get-commit-assets-by-sha` to verify the name, size, and SHA-256 against
the shared pin before enabling CI. The initial deployment already contains that attachment.

The pipeline uses its temporary `CNB_TOKEN` with code-read access; it does not import a
secret repository or need a long-lived GitHub catalog token. A fork must publish its own
attachment and change `cnb_catalog.repository`; the script rejects a mirror outside the
current build repository. This build-input bootstrap does not synchronize Git tags or
release attachments.

Only main is synchronized. Tags and release attachments stay outside this workflow.
Code synchronization success and each platform's CI status are separate results.

## CNB build nodes

Linux uses a public amd64 node and `.cnb/Dockerfile`: Ubuntu 24.04 with GTK, GStreamer,
build tools, Python 3.12, rustup, uv, actionlint, tar, and Zstandard. Normal verification uses
the current stable compiler. Catalog inputs and the stable policy come from `.ci/config.json`,
also read by GitHub CI; the additional MSRV check reads only Cargo.toml's declared floor.

Register native nodes in the root organization's build-node settings:

| Pipeline | Organization-defined tags | Host tools |
| --- | --- | --- |
| Windows | `windows`, `amd64` | Git, Python 3.12+ as `python`, rustup with native MSVC default host, Visual Studio C++ Build Tools and Windows SDK, curl, tar with Zstandard support |
| macOS | `mac`, `arm64` | Apple Silicon Mac, Git, Python 3.12+ as `python3`, rustup with native ARM64 default host, Xcode Command Line Tools, curl, tar with Zstandard support |

`runner.namespace: group` selects these nodes. Tags are administrator-defined labels.
The script checks the actual compiler host before downloading data or testing. Native
Windows/Mac pipelines have no Docker configuration; commands run on their hosts. Missing
or offline nodes do not constitute successful three-platform validation.

Main pushes, manual/API triggers, and a six-hour catch-up schedule run all three pipelines.
Linux runs formatting, workflow lint, tool regressions, pinned catalog and manifest verification, Clippy,
all-target and documentation tests, UI/CLI compilation, and MSRV tests. Native jobs run
catalog/manifest verification, Clippy, all-target tests, and UI/CLI compilation. They do not
publish releases or copy attachments. Validate actual token-driven CNB push CI once deployed.

CNB catalog downloads use the same-repository commit attachment with the build token.
Outside CNB, downloads use the GitHub release-asset API when `FEFW_CATALOG_TOKEN`, `GH_TOKEN`,
or `GITHUB_TOKEN` is available, including for private assets. With no token, only the public
download URL is attempted. Failure never changes the pin or bypasses verification.

## Frozen synchronization

Download the newest **main-sync-state** artifact, including from a failed run. Inspect
`state.json`: `reason`, `observed`, and `blocked_observed` when present. Recover retained
objects in a separate local repository:

```bash
git init --bare recovery.git
git -C recovery.git fetch /absolute/path/to/history.bundle 'refs/backups/*:refs/backups/*'
git -C recovery.git for-each-ref refs/backups/
```

Manually restore the rewritten main or integrate both histories while retaining recorded
commits. Then dispatch with `resume=true`. Resume cannot ignore ancestry loss;
`initialize=true` cannot overwrite an existing checkpoint. These recovery examples do not
write to either production remote.

Changed snapshots are uploaded immediately after the sync step; unchanged snapshots are
refreshed after seven days rather than uploaded every 15 minutes. Artifacts request
90-day retention, subject to repository policy. Archive snapshots
separately for longer retention. If artifacts were deleted or expired, recover a trusted
matching state/bundle pair before re-enabling the workflow, rather than starting from
current tips. An interrupted local invocation can leave `sync.lock`; inspect the process
and snapshot before removing a stale lock.

The standalone CLI supports local absolute paths for isolated testing:

```bash
python3 tools/sync_main.py --github /path/github.git --cnb /path/cnb.git \
  --state-dir main-sync-state --initialize
python3 tools/sync_main.py --github /path/github.git --cnb /path/cnb.git \
  --state-dir main-sync-state
```

For HTTPS, supply `SYNC_GITHUB_TOKEN` and `SYNC_CNB_TOKEN` in the environment, never URLs.
