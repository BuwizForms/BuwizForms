#!/usr/bin/env bash
# Opens the disk image and both update archives of this run and reads them. Nothing leaves the machine but text and pictures.
set -uo pipefail
R="$PWD/evidence/result.txt"; : > "$R"; bad=0
say() { echo "$*" | tee -a "$R"; }
cat > "$RUNNER_TEMP/windows.swift" <<'SWIFT'
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
for w in all where (w["kCGWindowOwnerPID"] as? Int) == pid && (w["kCGWindowLayer"] as? Int) == 0 {
  let b = w["kCGWindowBounds"] as! [String: Any]; print("\(w["kCGWindowOwnerName"] ?? "") window \(b["Width"]!)x\(b["Height"]!)")
}
SWIFT
swiftc -o "$RUNNER_TEMP/windows" "$RUNNER_TEMP/windows.swift" || exit 1
open_it() { # name, app, architecture
  local name="$1" app="$2" arch="$3" exe pid seen=""
  exe="$app/Contents/MacOS/$(defaults read "$app/Contents/Info" CFBundleExecutable)"
  say "$name: version $(defaults read "$app/Contents/Info" CFBundleShortVersionString) build $(defaults read "$app/Contents/Info" CFBundleVersion), id $(defaults read "$app/Contents/Info" CFBundleIdentifier), from macOS $(defaults read "$app/Contents/Info" LSMinimumSystemVersion), $(lipo -archs "$exe")"
  if codesign --verify --deep --strict "$app" 2>> "$R"; then say "  signature whole ($(codesign -dv "$app" 2>&1 | grep -E '^Signature' ))"; else say "  SIGNATURE BROKEN"; bad=1; fi
  arch -"$arch" "$exe" > "$RUNNER_TEMP/out.txt" 2>&1 & pid=$!
  for _ in $(seq 1 60); do sleep 1; seen="$("$RUNNER_TEMP/windows" "$pid")"; [ -n "$seen" ] && break; kill -0 "$pid" 2>/dev/null || break; done
  sleep 10
  if [ -n "$seen" ] && kill -0 "$pid" 2>/dev/null; then say "  opened as $arch: $seen, still running after 10 seconds"; else say "  DID NOT OPEN as $arch"; tail -20 "$RUNNER_TEMP/out.txt" | tee -a "$R"; bad=1; fi
  screencapture -x "evidence/$name.png" || true; [ -f "evidence/$name.png" ] && sips -Z 1400 "evidence/$name.png" > /dev/null
  kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
}
O=target/release-artifacts; ls -l "$O" | awk '{print $5, $9}' | tee -a "$R"
( cd "$O" && for f in *.sha256; do shasum -a 256 -c "$f"; done ) | tee -a "$R"
M="$RUNNER_TEMP/dmg"; mkdir -p "$M"; hdiutil attach -nobrowse -readonly -mountpoint "$M" "$O"/*.dmg > /dev/null || bad=1
mkdir -p "$RUNNER_TEMP/apps/dmg"; ditto "$M/$APP_NAME.app" "$RUNNER_TEMP/apps/dmg/$APP_NAME.app"; hdiutil detach "$M" > /dev/null
open_it dmg "$RUNNER_TEMP/apps/dmg/$APP_NAME.app" arm64
for a in aarch64 x86_64; do
  d="$RUNNER_TEMP/apps/$a"; mkdir -p "$d"; tar -xzf "$O"/*-macos-$a.tar.gz -C "$d"
  if [ $a = x86_64 ]; then if arch -x86_64 /usr/bin/true 2>/dev/null; then open_it "update-$a" "$d/$APP_NAME.app" x86_64; else say "update-x86_64: this machine cannot run Intel programs, only read: $(lipo -archs "$d/$APP_NAME.app/Contents/MacOS/"*)"; fi
  else open_it "update-$a" "$d/$APP_NAME.app" arm64; fi
done
say "faults: $bad"; exit $bad
