"""Interrupt recording kept separate so the reporting module stays small."""

from __future__ import annotations


def record_interruption(report: dict, active_environment: str | None = None) -> None:
    """Mark a hard interrupt in the report instead of letting it bypass the summary.

    `KeyboardInterrupt` is not an `Exception`, so without this branch it skipped the
    aggregate and the shell saw a signal while the written report could still claim a
    status of its own. Scenarios that never completed are downgraded to not_verified.
    """
    report["interrupted"] = True
    report["errors"].append("native verification was interrupted")
    if active_environment is not None:
        report["interrupted_environment"] = active_environment
    for result in report["scenarios"]:
        if result.get("status") == "not_verified" and "reason" not in result:
            result.update(status="not_verified", reason="interrupted before completion")
