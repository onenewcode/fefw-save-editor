# Git workflow

One worktree per task at `.agents/worktrees/<topic>`, branch
`feat|fix|docs|chore|investigate/<topic>`, never shared between sessions (a lone
session may use a plain branch instead). Check `git status --short --branch`,
`git branch --show-current`, and `git worktree list` first — the checkout is
gitignored, so `git status` won't show it. If the tree is dirty, ask; never
stash, reset, clean, or stage another session's work.

```bash
git fetch origin
git worktree add .agents/worktrees/<topic> -b <type>/<topic> origin/main
cd .agents/worktrees/<topic>
```

Stage only this task's files and recheck `git branch --show-current` before
every commit and push. Commit only when asked — a commit authorizes no push or
PR; open that PR against `main`, merge only when asked, then
`git pull --ff-only origin main` in the main checkout.
