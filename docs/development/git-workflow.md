# Git workflow

- Inspect `git status --short --branch`, `git branch --show-current`, and `git worktree list`.
- Create a task worktree with `git worktree add <task-path> -b <type>/<topic> main`.
  Use type `feat|fix|docs|chore|investigate`. Set the tool working directory to the
  task worktree; a lone session may use a plain task branch.
- Stage only explicit task paths or selected hunks with `git add -p`;
  inspect `git diff --cached` before a requested commit.
- Recheck the branch before each commit, merge, and push. Rebase only this task's
  unpublished branch; never stash, reset, clean, or rewrite another session's work.
- Use pathspecs to filter operations; use `git sparse-checkout` only to control files on disk.
- Before delivery, review `git diff <base>` and run `git diff --check <base>` to cover
  task commits and current tracked edits. Integrate in a separate worktree, resolve
  conflicts, and verify the combined result.
