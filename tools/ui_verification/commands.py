"""Checked subprocess execution with a retained command trace."""

from __future__ import annotations

from datetime import datetime, timezone
import subprocess

from .models import VerificationError


class Commands:
    def __init__(self):
        self.trace: list[dict] = []

    def run(
        self,
        arguments: list[str],
        *,
        accepted: tuple[int, ...] = (0,),
        timeout: float = 10.0,
        environment: dict[str, str] | None = None,
    ) -> str:
        entry = {
            "argv": arguments,
            "started_at": datetime.now(timezone.utc).isoformat(),
        }
        if environment is not None:
            entry["environment_keys"] = sorted(environment)
        self.trace.append(entry)
        try:
            result = subprocess.run(
                arguments,
                capture_output=True,
                text=True,
                timeout=timeout,
                check=False,
                env=environment,
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            entry["error"] = str(error)
            raise VerificationError(
                f"command could not complete: {arguments[0]}: {error}"
            ) from error
        entry.update(
            returncode=result.returncode, stdout=result.stdout, stderr=result.stderr
        )
        if result.returncode not in accepted:
            raise VerificationError(
                f"command failed ({result.returncode}): {arguments!r}: {result.stderr.strip()}"
            )
        if result.returncode != 0 and result.stderr.strip():
            raise VerificationError(f"window search failed: {result.stderr.strip()}")
        return result.stdout
