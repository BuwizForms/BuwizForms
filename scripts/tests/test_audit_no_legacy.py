from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

import importlib.util

SCRIPT = Path(__file__).resolve().parents[1] / "audit_no_legacy.py"
SPEC = importlib.util.spec_from_file_location("audit_no_legacy", SCRIPT)
assert SPEC and SPEC.loader
audit = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(audit)


class OneWayToPrintTests(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "tree/sheets").mkdir(parents=True)
        self.write("tree/sheets/1701-2018.json", "{}")

    def write(self, name: str, text: str = "") -> None:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def run_audit(self, *packages: str) -> tuple[int, str]:
        arguments = ["--root", str(self.root / "tree")]
        for package in packages:
            arguments += ["--package-root", str(self.root / package)]
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = audit.main(arguments)
        return code, out.getvalue()

    def test_a_tree_and_a_package_without_form_pages_pass(self) -> None:
        self.write("app/bin/nsh-app-ebirforms", "program")
        self.write("app/share/doc/licenses.html", "<html><body>Licences</body></html>")
        self.assertEqual(self.run_audit("app")[0], 0)

    def test_a_folder_of_form_pages_in_the_tree_is_refused(self) -> None:
        for name in sorted(audit.PAGE_FOLDERS):
            with self.subTest(name):
                self.write(f"tree/{name}/1701.css")
                code, report = self.run_audit()
                self.assertEqual(code, 1)
                self.assertIn(f"{name}/", report)

    def test_each_page_and_runtime_in_a_package_is_named(self) -> None:
        self.write("app/bin/node")
        self.write("app/Resources/Typst.exe")
        self.write("app/Resources/node_modules/react/index.js")
        self.write("app/Resources/print-overrides/1701-2018.css")
        self.write("app/Resources/old.typ")
        self.write("app/Resources/1701.html", '<!doctype html>\n<html lang="en" data-form="1701">')
        code, report = self.run_audit("app")
        self.assertEqual(code, 1)
        for name in (
            "bin/node:", "Resources/Typst.exe:", "Resources/node_modules/:", "Resources/print-overrides/:",
            "Resources/old.typ:", "Resources/1701.html:",
        ):
            self.assertIn(name, report)
        self.assertIn("6 fault(s)", report)

    def test_a_package_that_is_not_there_is_an_error(self) -> None:
        self.assertEqual(self.run_audit("missing")[0], 2)


if __name__ == "__main__":
    unittest.main()
