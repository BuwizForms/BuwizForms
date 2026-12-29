"""pip never interrupts a Rust toolchain install.

pip sends the compiler's version with its requests: it runs `rustc --version` and stops it after half a second. With
rustup's rustc, in a folder whose rust-toolchain.toml names a toolchain the machine does not have, that call starts
the install. So a workflow job installs its toolchain before pip runs, or keeps rustup from installing in pip's step.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github/workflows"
PIP = re.compile(r"\bpip3? install\b")
TOOLCHAIN = "uses: dtolnay/rust-toolchain@"
NO_AUTO_INSTALL = re.compile(r'^\s+RUSTUP_AUTO_INSTALL: "0"$', re.MULTILINE)


def jobs(workflow: str) -> dict[str, str]:
    parts = re.split(r"(?m)^  ([A-Za-z0-9_-]+):\s*$", workflow.split("\njobs:\n", 1)[1])
    return dict(zip(parts[1::2], parts[2::2]))


def steps(job: str) -> list[str]:
    return re.split(r"(?m)^(?=    (?:  )?- )", job.split("steps:\n", 1)[-1])


def unguarded_pip_steps(job: str) -> list[str]:
    found, installed = [], False
    for step in steps(job):
        text = "\n".join(line for line in step.splitlines() if not line.lstrip().startswith("#"))
        installed = installed or TOOLCHAIN in text
        if PIP.search(text) and not installed and not NO_AUTO_INSTALL.search(text):
            found.append(text.strip().splitlines()[0])
    return found


class RustBeforePipTests(unittest.TestCase):
    def test_every_pip_step_comes_after_the_toolchain_or_keeps_rustup_from_installing(self) -> None:
        seen = 0
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for name, job in jobs(path.read_text(encoding="utf-8")).items():
                seen += sum(1 for step in steps(job) if PIP.search(step))
                with self.subTest(workflow=path.name, job=name):
                    self.assertEqual(unguarded_pip_steps(job), [])
        self.assertGreaterEqual(seen, 5)

    def test_the_check_names_a_pip_step_that_comes_first(self) -> None:
        pip = "    - name: Packages\n      run: python -m pip install numpy\n"
        rust = "    - name: Rust\n      uses: dtolnay/rust-toolchain@master\n"
        guard = '      env:\n        RUSTUP_AUTO_INSTALL: "0"\n'
        self.assertEqual(unguarded_pip_steps("    steps:\n" + pip + rust), ["- name: Packages"])
        self.assertEqual(unguarded_pip_steps("    steps:\n" + rust + pip), [])
        self.assertEqual(unguarded_pip_steps("    steps:\n" + pip + guard + rust), [])


if __name__ == "__main__":
    unittest.main()
