"""Two rules of the store builds, used by `just app` (`_package-mac-appstore`) and `just ios-appstore`:

  check APP      no Info.plist or app manifest in APP (an .app folder, or a zip-based package such as .ipa or .msix)
                 names a developer setting: a checkout's .env never reaches a store build.
  entitlements SRC DST [--agent]
                 writes the Mac App Store entitlements: com.apple.security.network.server only in an --agent build
                 (the agent's own socket). Nothing else in a store build listens.
"""

from __future__ import annotations

import plistlib
import re
import sys
import zipfile
from pathlib import Path

NETWORK_SERVER = "com.apple.security.network.server"
MANIFESTS = ("info.plist", "appxmanifest.xml", "androidmanifest.xml")
DEVELOPER_KEY = re.compile(
    r"\b(?:DEVELOPER_MODE|DEV_MODE|IMAP_EMAIL|IMAP_APP_PASSWORD|APP_PASSWORD|APPLE_APP_PASSWORD|BIR_SFTP_[A-Z0-9_]*)\b"
)


def manifests(app: Path):
    """(name, bytes) of every manifest in `app`."""
    if app.is_dir():
        for path in sorted(app.rglob("*")):
            if path.name.lower() in MANIFESTS and path.is_file():
                yield path.relative_to(app).as_posix(), path.read_bytes()
        return
    with zipfile.ZipFile(app) as package:
        for name in package.namelist():
            if name.rsplit("/", 1)[-1].lower() in MANIFESTS:
                yield name, package.read(name)


def developer_keys(data: bytes) -> list[str]:
    """The developer settings a manifest names; a binary plist is read as one."""
    if data.startswith(b"bplist"):
        data = plistlib.dumps(plistlib.loads(data))
    return sorted(set(DEVELOPER_KEY.findall(data.decode("utf-8", errors="replace"))))


def check(app: Path) -> tuple[bool, str]:
    try:
        read = [(name, developer_keys(data)) for name, data in manifests(app)]
    except (OSError, ValueError, zipfile.BadZipFile, plistlib.InvalidFileException) as error:
        return False, f"{app} could not be read ({type(error).__name__}: {error})"
    if not read:
        return False, f"no Info.plist or app manifest in {app}"
    found = [f"{name} ({key})" for name, keys in read for key in keys]
    if found:
        return False, f"the store package names developer settings: {', '.join(found)}"
    return True, f"no developer setting in {', '.join(name for name, _ in read)}"


def entitlements(src: Path, dst: Path, agent: bool) -> str:
    plist = plistlib.loads(src.read_bytes())
    if not agent:
        plist.pop(NETWORK_SERVER, None)
    dst.write_bytes(plistlib.dumps(plist))
    return f"{NETWORK_SERVER}: " + ("kept (the agent's socket)" if agent else "left out (nothing listens)")


def main(argv: list[str]) -> int:
    if len(argv) == 2 and argv[0] == "check":
        ok, message = check(Path(argv[1]))
        print(("OK " if ok else "FAIL ") + message, file=sys.stderr)
        return 0 if ok else 1
    if argv[:1] == ["entitlements"] and argv[3:] in ([], ["--agent"]) and len(argv) >= 3:
        print(entitlements(Path(argv[1]), Path(argv[2]), agent=argv[3:] == ["--agent"]), file=sys.stderr)
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
