# Version control workflow

- Check command availability: use [jj](jj-workflow.md) when `jj` exists; otherwise
  use [Git](git-workflow.md) when `git` exists. Read only the selected guide.
  Report a missing prerequisite if neither exists.
- Use one task-owned checkout per concurrent session and record its starting revision.
  Preserve other sessions' changes and existing local `main` commits.
  Ask if change ownership is unclear.
- Create Git commits only when requested. Allow jj snapshots and task-owned local checkpoints.
- Treat a request to merge into `main` as authorization for the necessary task commit
  and local merge only.
- Require separate, explicit authorization for push, PR creation, and remote merge for
  this task, regardless of tool permissions. Target requested PRs at `main`.
- Synchronize when requested. Never automatically push, pull, or delete remote branches
  after a local merge.
