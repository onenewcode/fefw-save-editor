# Jujutsu workflow

- Inspect `jj status` and `jj workspace list` before editing. If uninitialized,
  coordinate active sessions and run `jj git init --colocate` once in the clean primary
  checkout; never initialize independently inside existing Git worktrees.
- Create a task workspace with `jj workspace add --name <topic> -r main <task-path>`.
  Set the tool working directory to that workspace for task commands.
- Describe changes with `jj describe -m "<summary>"`; use `jj new` for checkpoints.
  Split with `jj split -m "<summary>" <fileset>`; move fixes with
  `jj squash -u --into <change-id> <fileset>`.
- Expect snapshots to include tracked edits and new non-ignored files;
  filesets filter operations, not snapshots. Use `jj sparse set`
  only to control files on disk. Do not assume Git attributes or hooks apply.
- Rewrite only task-owned unpublished changes. Coordinate with downstream owners
  before rewriting shared ancestors; jj rebases descendants automatically.
- Let each workspace owner run `jj workspace update-stale` when needed and inspect
  divergence/conflicts. Inspect `jj op log` or `jj evolog` before recovery; never
  restore shared history or undo another workspace's operations.
- Serialize workspace creation/removal and shared bookmark updates. Snapshot task tips
  before merging them with `jj new <task-a> <task-b>` in an integration workspace.
- Before delivery, snapshot with `jj status`, review the full task using
  `jj diff --from <base> --to <tip>`, resolve conflicts, and verify the combined result.
  Create a bookmark only when needed for authorized integration/publication.
