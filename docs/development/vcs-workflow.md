# Git workflow

- Before editing, inspect `git status --short --branch`.
- Work in the current checkout by default. Create a worktree only when explicitly requested:
  `git worktree add --detach .agents/worktrees/<topic> <base>` (`<base>` defaults to `HEAD`).
- Commit only when requested. A request to merge into `main` authorizes the task commit
  and that local merge.
- Push, Pull Requests, remote merges, and post-merge remote sync or branch deletion require
  separate, explicit authorization. Pull Requests target `main`.
