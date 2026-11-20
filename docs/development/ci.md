# CI

GitHub Actions is the primary CI. It validates pull requests, tests Linux, Windows, and macOS,
and publishes releases after all builds pass. Shared fast checks live in `tools/ci/ci.py`.

CNB mirrors GitHub `main` and adds Linux verification after mirror pushes, with manual/API
triggers and a six-hour catch-up run. It uses the same fast checks and then runs Linux tests
and builds; it does not validate GitHub pull requests or publish releases. See
[main synchronization](../architecture/main-sync.md) for mirror setup and recovery.

From the repository root, run `python3 tools/ci/ci.py config` to validate shared inputs,
`python3 tools/ci/ci.py tools` for Python-tool checks, or `python3 tools/ci/ci.py fast` for
the shared fast stage. The `linux` command also fetches and verifies the pinned catalog before
running Linux checks; see [Tools](../../tools/README.md) for local setup.
