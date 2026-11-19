"""Small reporting helpers shared by CLI and orchestration modules."""

import json
import os
import tempfile
from pathlib import Path


def write_json(path: Path, value: object) -> None:
    """Write JSON via a same-directory temporary file and atomic replace.

    A hard termination or crash mid-write must never leave a truncated final report;
    readers always see either the previous complete file or the new complete file.
    """
    text = json.dumps(value, indent=2) + "\n"
    descriptor, tmp_name = tempfile.mkstemp(
        prefix=f".{path.name}.", suffix=".tmp", dir=path.parent
    )
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp_path, path)
    except BaseException:
        try:
            tmp_path.unlink()
        except OSError:
            pass
        raise
