"""The store builds carry no developer setting, and only an agent build may listen (scripts/store_bundle.py)."""

import plistlib
import re
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

import store_bundle  # noqa: E402

JUSTFILE = (ROOT / "justfile").read_text(encoding="utf-8")
DEVELOPER_VARS = ("DEVELOPER_MODE", "DEV_MODE", "IMAP_EMAIL", "IMAP_APP_PASSWORD", "APP_PASSWORD", "APPLE_APP_PASSWORD")


def recipe(name):
    """The body of a justfile recipe, from its header to the next recipe."""
    match = re.search(rf"^{re.escape(name)}[ :].*?(?=^\S)", JUSTFILE, re.S | re.M)
    assert match, f"no recipe {name}"
    return match.group(0)


class CheckTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def app(self, plist, fmt=plistlib.FMT_XML):
        app = self.folder / "Buwiz Forms.app"
        (app / "Contents").mkdir(parents=True, exist_ok=True)
        (app / "Contents" / "Info.plist").write_bytes(plistlib.dumps(plist, fmt=fmt))
        return app

    def test_a_plist_with_developer_settings_is_refused(self):
        settings = {"LSEnvironment": {"DEVELOPER_MODE": "true", "BIR_SFTP_HOST": "127.0.0.1"}}
        for fmt in (plistlib.FMT_XML, plistlib.FMT_BINARY):
            with self.subTest(fmt=fmt):
                ok, message = store_bundle.check(self.app(settings, fmt))
                self.assertFalse(ok)
                self.assertIn("Contents/Info.plist (DEVELOPER_MODE)", message)
                self.assertIn("Contents/Info.plist (BIR_SFTP_HOST)", message)

    def test_a_package_manifest_with_developer_settings_is_refused(self):
        msix = self.folder / "app.msix"
        for body, wanted in (("<Package/>", True), ("<Package><DEVELOPER_MODE/></Package>", False)):
            with zipfile.ZipFile(msix, "w", zipfile.ZIP_DEFLATED) as package:
                package.writestr("AppxManifest.xml", body)
            self.assertEqual(store_bundle.check(msix)[0], wanted)

    def test_a_clean_app_passes_and_one_without_a_manifest_does_not(self):
        self.assertTrue(store_bundle.check(self.app({"CFBundleIdentifier": "dev.goldcoders.bir"}))[0])
        empty = self.folder / "empty.app"
        empty.mkdir()
        self.assertFalse(store_bundle.check(empty)[0])
        self.assertFalse(store_bundle.check(self.folder / "missing.ipa")[0])


class EntitlementTests(unittest.TestCase):
    def test_only_an_agent_build_may_listen(self):
        source = ROOT / "entitlements.plist"
        full = plistlib.loads(source.read_bytes())
        self.assertIn(store_bundle.NETWORK_SERVER, full)
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "store.entitlements"
            store_bundle.entitlements(source, out, agent=True)
            self.assertEqual(plistlib.loads(out.read_bytes()), full)
            store_bundle.entitlements(source, out, agent=False)
            del full[store_bundle.NETWORK_SERVER]
            self.assertEqual(plistlib.loads(out.read_bytes()), full)


class RecipeTests(unittest.TestCase):
    def test_both_apple_recipes_check_the_app_before_it_is_signed(self):
        for name in ("_package-mac-appstore", "ios-appstore"):
            body = recipe(name)
            self.assertLess(body.index('store_bundle.py check "$APP"'), body.index("codesign --force"), name)
        self.assertIn('store_bundle.py entitlements "$root/entitlements.plist" "$ENTITLEMENTS" $agent_flag',
                      recipe("_package-mac-appstore"))

    def test_every_store_build_drops_the_developer_settings(self):
        self.assertNotIn("Add :LSEnvironment:DEVELOPER_MODE", recipe("_package-mac-appstore"))
        for name in ("_package-mac-appstore", "ios-appstore", "play-bundle"):
            body = recipe(name)
            for var in DEVELOPER_VARS:
                self.assertIn(var, body, f"{name} must unset {var}")
            self.assertIn("compgen -v BIR_SFTP_", body, f"{name} must unset BIR_SFTP_*")
        windows = (ROOT / "scripts/package_nsh_windows.ps1").read_text(encoding="utf-8")
        for var in (*DEVELOPER_VARS, "Env:BIR_SFTP_*"):
            self.assertIn(var, windows)


if __name__ == "__main__":
    unittest.main()
