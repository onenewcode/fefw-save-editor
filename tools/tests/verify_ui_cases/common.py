"""Shared imports and temporary-tree setup for verifier regressions."""

from contextlib import redirect_stderr, redirect_stdout
from dataclasses import replace
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from PIL import Image, ImageDraw

TOOLS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(TOOLS))
import ui_verification as verify  # noqa: E402
from ui_verification.driver import NativeX11Driver  # noqa: E402
from ui_verification.models import HAS_SAFE_DIR_FD  # noqa: E402


class TemporaryTree(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="verify-ui-regression-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "fixture"
        self.source.mkdir()
        (self.source / "Auto").write_bytes(b"synthetic fixture bytes, not a game save")
