# Git workflow

## Start

Check `git status --short --branch`, `git branch --show-current`, and
`git worktree list`. If the tree is dirty, ask how to preserve or carry the
work; never stash, reset, clean, or stage another session's work.

Prefer a task-owned worktree; a new branch is acceptable for single-session,
non-parallel work. Never share a worktree between sessions. Name branches
`feat/<topic>`, `fix/<topic>`, `docs/<topic>`, `chore/<topic>`, or
`investigate/<topic>`.

```bash
git fetch origin
git worktree add ../fefw-save-editor-<topic> -b <type>/<topic> origin/main
cd ../fefw-save-editor-<topic>
```

## Work

- Run Git, build, and test commands from the task checkout.
- Stage only files touched by this task; never `git add -A` in a shared checkout.
- Recheck `git branch --show-current` before every commit and push.

## Integrate

- Do not commit unless explicitly requested. Commit authorization is not push
  authorization; push, PR, issue, and remote changes require separate requests.
- After committing, check `git show --stat HEAD` lists your files and only yours.
- Integrate through a PR targeting `main`; do not merge it as an agent unless
  explicitly asked. Afterwards, `git pull --ff-only` in the main checkout.
- Remove only your clean, merged worktree and branch.

```bash
git worktree remove ../fefw-save-editor-<topic>
git branch -d <type>/<topic>
```
