"""Python module-size and first-party dependency-direction regressions."""

from __future__ import annotations

import ast
from pathlib import Path
import unittest

TOOLS = Path(__file__).resolve().parents[2]
MAX_MODULE_LINES = 300


def python_modules() -> dict[str, Path]:
    modules = {}
    for path in TOOLS.rglob("*.py"):
        if ".venv" in path.parts:
            continue
        relative = path.relative_to(TOOLS).with_suffix("")
        parts = list(relative.parts)
        if parts[-1] == "__init__":
            parts.pop()
        name = ".".join(parts)
        if name:
            modules[name] = path
    return modules


def first_party_dependencies(module: str, path: Path, modules: set[str]) -> set[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    package = module if path.name == "__init__.py" else module.rpartition(".")[0]
    dependencies = set()
    for node in ast.walk(tree):
        candidates = []
        if isinstance(node, ast.Import):
            candidates.extend(alias.name for alias in node.names)
        elif isinstance(node, ast.ImportFrom):
            if node.level:
                base = package.split(".")
                if node.level > 1:
                    base = base[: -(node.level - 1)]
                prefix = ".".join([*base, node.module] if node.module else base)
            else:
                prefix = node.module or ""
            candidates.append(prefix)
            candidates.extend(
                f"{prefix}.{alias.name}" if prefix else alias.name
                for alias in node.names
            )
        dependencies.update(
            candidate
            for candidate in candidates
            if candidate in modules and candidate != module
        )
    return dependencies


def cycles(graph: dict[str, set[str]]) -> list[list[str]]:
    found = []
    visited = set()
    active = []

    def visit(module: str) -> None:
        if module in active:
            start = active.index(module)
            found.append([*active[start:], module])
            return
        if module in visited:
            return
        active.append(module)
        for dependency in sorted(graph[module]):
            visit(dependency)
        active.pop()
        visited.add(module)

    for module in sorted(graph):
        visit(module)
    return found


class PythonStructureTests(unittest.TestCase):
    def test_first_party_modules_stay_below_the_size_limit(self):
        oversized = {
            str(path.relative_to(TOOLS)): line_count
            for path in TOOLS.rglob("*.py")
            if ".venv" not in path.parts
            and (
                line_count := len(
                    path.read_text(encoding="utf-8").splitlines()
                )
            )
            > MAX_MODULE_LINES
        }
        self.assertEqual(
            oversized,
            {},
            f"split modules above {MAX_MODULE_LINES} lines by responsibility",
        )

    def test_first_party_import_graph_is_acyclic(self):
        modules = python_modules()
        graph = {
            module: first_party_dependencies(module, path, set(modules))
            for module, path in modules.items()
        }
        self.assertEqual(cycles(graph), [], "first-party import cycles found")
