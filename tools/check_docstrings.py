"""Checks that the docstrings of the extension are the first sentences of the docstrings in the stubs.

The stubs hold the documentation of the Python API. The extension only carries one line for ``help()``, written as a
``///`` comment in Rust, which has to stay equal to the first sentence of the stub. Names without a docstring in the
stubs are not checked.
"""

from __future__ import annotations

import ast
import importlib
import inspect
import re
import sys
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Iterator

PACKAGE = "shinqlx"
STUB_DIRECTORY = Path(__file__).resolve().parent.parent / "python" / PACKAGE

DIRECTIVE = re.compile(r"^\.\. [\w-]+::.*(?:\n[ \t]+\S.*|\n[ \t]*(?=\n[ \t]))*", re.MULTILINE)
ROLE_WITH_TITLE = re.compile(r":[\w:]+:`([^`<]+?)\s*<[^`>]*>`")
ROLE = re.compile(r":[\w:]+:`~?(?:\.?(?:\w+\.)*)?([^`]+)`")
SENTENCE_END = re.compile(r"(?<!e\.g)(?<!i\.e)\.(?=\s|$)")

Documented = tuple[str, str]


def plain_text(text: str) -> str:
    """Removes the reStructuredText and Markdown markup and joins the lines."""
    text = ROLE.sub(r"\1", ROLE_WITH_TITLE.sub(r"\1", text))
    return " ".join(text.replace("*", "").replace("`", "").split())


def summary(docstring: str) -> str:
    """Returns the first sentence of the first paragraph of a docstring as plain text."""
    paragraph = DIRECTIVE.sub("", inspect.cleandoc(docstring)).strip().split("\n\n")[0]
    text = plain_text(paragraph)
    end = SENTENCE_END.search(text)
    return text[: end.end()] if end else text


def documented_names(body: list[ast.stmt], prefix: str = "") -> Iterator[Documented]:
    """Yields the dotted names and docstrings of the public classes and functions of a stub."""
    seen: set[str] = set()
    for node in body:
        if not isinstance(node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        if node.name.startswith("_"):
            continue
        name = f"{prefix}{node.name}"
        docstring = ast.get_docstring(node)
        if docstring and name not in seen:
            seen.add(name)
            yield name, docstring
        if isinstance(node, ast.ClassDef):
            yield from documented_names(node.body, f"{name}.")


def runtime_docstring(module: object, name: str) -> tuple[bool, str | None]:
    """Looks a dotted name up without calling descriptors; the first value tells whether it exists."""
    found = module
    for part in name.split("."):
        found = inspect.getattr_static(found, part, None)
        if found is None:
            return False, None
    return True, getattr(found, "__doc__", None)


def mismatches(module: object, stub: str) -> Iterator[str]:
    """Yields a message for each name whose runtime docstring differs from the summary of the stub."""
    for name, docstring in documented_names(ast.parse(stub).body):
        exists, actual = runtime_docstring(module, name)
        expected = summary(docstring)
        if exists and plain_text(actual or "") != expected:
            yield f"{name}: expected {expected!r}, found {actual!r}"


def runtime_module(stub: Path) -> object:
    """Returns the object of the extension that holds the names of a stub."""
    package = importlib.import_module(PACKAGE)
    if stub.stem.startswith("_"):
        return package
    return getattr(package, stub.stem)


def main() -> int:
    """Compares all stubs of the package with the extension and reports the differences."""
    found = [
        f"{stub.name}: {message}"
        for stub in sorted(STUB_DIRECTORY.glob("*.pyi"))
        for message in mismatches(runtime_module(stub), stub.read_text())
    ]
    for message in found:
        print(message)
    print(f"{len(found)} docstrings differ from the stubs" if found else "the docstrings match the stubs")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
