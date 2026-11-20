"""Shared regression scaffolding: the temporary-tree base case."""

import tempfile
import unittest
from pathlib import Path


class TemporaryTree(unittest.TestCase):
    """Provide an isolated tree holding one synthetic save fixture."""

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="verify-ui-regression-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "fixture"
        self.source.mkdir()
        (self.source / "Auto").write_bytes(b"synthetic fixture bytes, not a game save")
