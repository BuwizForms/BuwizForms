#!/usr/bin/env python3
"""Refuse a tree or a package that carries a second way to print.

The printed form is `sheets/<form>.json`, drawn by `crates/bir-sheet` and
built into the program. No package holds pages of a form as files, and none
holds a runtime to draw them with. The release workflows check the tree; every
packaging script checks what it assembled with `--package-root`.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from collections.abc import Iterator, Sequence
from pathlib import Path

# Folders of pages and styles that forms were once drawn from.
PAGE_FOLDERS = {"formtypes", "html-frozen", "print-overrides"}
RUNTIME_FOLDERS = {"node_modules"}
RUNTIMES = {"libnode.dylib", "libnode.so", "node", "node.dll", "node.exe", "typst", "typst.exe"}
# The first tag of a form's HTML page.
HTML_FORM = re.compile(rb"<html\b[^>]*\bdata-form=")


def tree_faults(root: Path) -> Iterator[str]:
    for name in sorted(PAGE_FOLDERS):
        if (root / name).is_dir():
            yield f"{name}/: a folder of form pages; the forms are in sheets/"


def package_faults(root: Path) -> Iterator[str]:
    for folder, folders, files in os.walk(root):
        folders.sort()
        at = Path(folder).relative_to(root)
        for name in folders:
            if name.lower() in PAGE_FOLDERS:
                yield f"{(at / name).as_posix()}/: a folder of form pages"
            elif name.lower() in RUNTIME_FOLDERS:
                yield f"{(at / name).as_posix()}/: Node modules"
        for name in sorted(files):
            path = Path(folder) / name
            shown = (at / name).as_posix()
            if name.lower() in RUNTIMES:
                yield f"{shown}: a runtime the app does not use"
            elif name.lower().endswith(".typ"):
                yield f"{shown}: a Typst page"
            elif name.lower().endswith((".html", ".htm")) and HTML_FORM.search(path.read_bytes()):
                yield f"{shown}: a form as an HTML page"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument(
        "--package-root", type=Path, action="append", default=[], help="an assembled package (repeatable)"
    )
    args = parser.parse_args(argv)
    faults = list(tree_faults(args.root))
    for package in args.package_root:
        if not package.is_dir():
            print(f"No package at {package}", file=sys.stderr)
            return 2
        faults += [f"{package}: {fault}" for fault in package_faults(package)]
    for fault in faults:
        print(f"- {fault}")
    print(f"{len(faults)} fault(s)" if faults else "One way to print: no form pages and no runtime for them.")
    return 1 if faults else 0


if __name__ == "__main__":
    raise SystemExit(main())
