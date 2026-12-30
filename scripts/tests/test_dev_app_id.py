"""`nsh run` installs the development app under nsh.json's `id` on Android and on the iOS Simulator. Everything that
starts it, stops it or writes into its private files names that same id."""
import json
import re
import unittest
from pathlib import Path

from scripts.e2e import runner
from scripts.proof import android_device_proofs

ROOT = Path(__file__).resolve().parents[2]
APP_ID = json.loads((ROOT / "nsh" / "nsh.json").read_text(encoding="utf-8"))["id"]


class DevAppId(unittest.TestCase):
    def named(self, path, pattern):
        found = re.findall(pattern, (ROOT / path).read_text(encoding="utf-8"), re.MULTILINE)
        self.assertTrue(found, f"{path} names no development app")
        return set(found)

    def test_the_runner_and_the_device_proofs_use_the_apps_own_id(self):
        self.assertEqual(runner.ANDROID_HOST, APP_ID)
        self.assertEqual(android_device_proofs.HOST, APP_ID)
        self.assertEqual(android_device_proofs.ACTIVITY, f"{APP_ID}/com.longbridge.nsh.DevActivity")

    def test_the_token_hand_offs_use_the_apps_own_id(self):
        self.assertEqual(self.named("nsh/agent/android-handoff.sh", r"^host=(\S+)$"), {APP_ID})
        self.assertEqual(self.named("nsh/agent/ios-handoff.sh", r'get_app_container "\$device" (\S+) data'), {APP_ID})
        self.assertEqual(self.named("justfile", r"\$agentHost = '([^']+)'"), {APP_ID})

    def test_the_guide_cleans_up_in_the_apps_own_files(self):
        self.assertEqual(self.named("docs/proof/E2E.md", r"shell run-as (\S+)"), {APP_ID})


if __name__ == "__main__":
    unittest.main()
