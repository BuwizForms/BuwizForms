from __future__ import annotations

import unittest
from pathlib import Path


REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
CI_WORKFLOW = REPOSITORY_ROOT / ".github/workflows/ci.yml"
RELEASE_WORKFLOW = REPOSITORY_ROOT / ".github/workflows/release.yml"
FREEZE_CHECK = "stamp_frozen_names.py --check-all"


class HtmlReleaseGatePolicyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.ci = CI_WORKFLOW.read_text(encoding="utf-8")
        cls.release = RELEASE_WORKFLOW.read_text(encoding="utf-8")

    def test_ci_and_release_gate_frozen_html_not_the_react_renderer(self) -> None:
        self.assertNotIn("\n  renderer:", self.ci)
        self.assertNotIn("npm run build:forms", self.ci)
        self.assertNotIn("npm run test:forms:visual", self.ci)
        self.assertIn("freeze_html.py --verify", self.ci)
        self.assertIn(FREEZE_CHECK, self.ci)
        self.assertNotIn("freeze_html.py --verify", self.release)
        self.assertNotIn(FREEZE_CHECK, self.release)
        self.assertNotIn("npm run build:forms", self.release)
        self.assertNotIn("npm run test:forms:visual", self.release)


if __name__ == "__main__":
    unittest.main()
