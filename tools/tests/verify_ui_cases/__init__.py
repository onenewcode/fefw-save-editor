"""Regression groups for the structured UI verifier."""

import sys
from pathlib import Path

# Importing any regression group must work from any discovery start directory,
# so the verifier package root is resolved here instead of in each module.
PACKAGE_ROOT = Path(__file__).resolve().parents[2]
if str(PACKAGE_ROOT) not in sys.path:
    sys.path.insert(0, str(PACKAGE_ROOT))
