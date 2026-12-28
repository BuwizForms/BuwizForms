"""The two stand-ins for cargo add the app's features in every workspace nsh generates, and nowhere else."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
AGENT = "app_nsh_app_ebirforms/agent,app_nsh_app_ebirforms/test-support"
MANIFEST = '[workspace]\n\n[patch.crates-io]\nnsh-core = { path = "/kit/nsh-core" }\nother = { path = "/other" }\n\n[profile.dev]\n'
MIRROR = '[patch."https://github.com/hexuria/nsh"]\nnsh-core = { path = "/kit/nsh-core" }\n'


@unittest.skipIf(os.name == "nt", "sh scripts")
class CargoWrapperTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.cargo = self.root / "cargo"
        self.cargo.write_text('#!/bin/sh\necho "$@"\n')
        self.cargo.chmod(0o755)

    def run_wrapper(self, script, manifest, command="build", **env):
        path = self.root / manifest
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(MANIFEST)
        clean = {k: v for k, v in os.environ.items() if not k.startswith("NSH_")}
        done = subprocess.run(["sh", str(ROOT / script), command, "--manifest-path", str(path)], text=True, capture_output=True,
                              env={**clean, "NSH_REAL_CARGO": str(self.cargo), **env})
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout, path.read_text()

    def test_the_store_build_carries_its_feature_in_both_generated_workspaces(self):
        for folder in ("rust", "rust-describe"):
            with self.subTest(folder=folder):
                out, manifest = self.run_wrapper("nsh/mas/cargo-with-mas.sh", f"nsh/.nsh/{folder}/Cargo.toml")
                self.assertTrue(out.rstrip().endswith("--features app_nsh_app_ebirforms/mas_build"), out)
                self.assertIn(MIRROR, manifest)
                out, _ = self.run_wrapper("nsh/mas/cargo-with-mas.sh", f"nsh/.nsh/{folder}/Cargo.toml", NSH_MAS_AGENT="1")
                self.assertIn("app_nsh_app_ebirforms/mas_build,app_nsh_app_ebirforms/agent", out)

    def test_the_agent_build_carries_its_features_in_both_generated_workspaces(self):
        for folder in ("rust", "rust-describe"):
            with self.subTest(folder=folder):
                out, manifest = self.run_wrapper("nsh/agent/cargo-with-agent.sh", f"nsh/.nsh/{folder}/Cargo.toml")
                self.assertTrue(out.rstrip().endswith(f"--features {AGENT}"), out)
                self.assertIn(MIRROR, manifest)

    def test_every_other_build_and_command_passes_through(self):
        for script in ("nsh/mas/cargo-with-mas.sh", "nsh/agent/cargo-with-agent.sh"):
            for manifest, command in (("nsh/Cargo.toml", "build"), ("nsh/.nsh/rust-describe/Cargo.toml", "metadata")):
                with self.subTest(script=script, manifest=manifest, command=command):
                    out, text = self.run_wrapper(script, manifest, command)
                    self.assertNotIn("--features", out)
                    self.assertEqual(text, MANIFEST)

    def test_the_windows_stand_in_names_both_generated_workspaces(self):
        source = (ROOT / "nsh/agent/cargo-with-agent.cmd").read_text()
        for folder in ("rust", "rust-describe"):
            self.assertIn(f'if not "!a:.nsh\\{folder}\\Cargo.toml=!"=="!a!" set "hit=!a!"', source)

    def test_the_windows_stand_in_adds_the_agent_features(self):
        source = (ROOT / "nsh/agent/cargo-with-agent.cmd").read_text()
        self.assertIn(f'"%real%" %* --features {AGENT}\n', source)


if __name__ == "__main__":
    unittest.main()
