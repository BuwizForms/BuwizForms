#!/usr/bin/env bash
# The update file both ways: 1.0.4's updater reads a file the new kit writes, the new updater reads the public 1.0.4 file.
set -euo pipefail
cd "$RUNNER_TEMP"; R="$GITHUB_WORKSPACE/buwiz-forms/evidence/result.txt"; : > "$R"
say() { echo "$*" | tee -a "$R"; }
for side in old new; do ( cd "$GITHUB_WORKSPACE/buwiz-forms/evidence"; rm -rf checker-$side; cp -r checker checker-$side; sed -i "s#KIT#nsh-$side#" checker-$side/Cargo.toml; cp "$GITHUB_WORKSPACE/nsh-$side/Cargo.lock" checker-$side/Cargo.lock; cargo build --quiet --manifest-path checker-$side/Cargo.toml --target-dir "$RUNNER_TEMP/t-$side" ); done
OLD=$RUNNER_TEMP/t-old/debug/update-check; NEW=$RUNNER_TEMP/t-new/debug/update-check
mkdir -p real made app-old app-new
gh release download v1.0.4 -R "$GITHUB_REPOSITORY" -D real -p latest.json -p latest.json.sig -p '*-linux-x86_64.tar.gz' -p '*-windows-x86_64.zip' -p '*-macos-aarch64.*' || true
gh run download "$LINUX_RUN" -R "$GITHUB_REPOSITORY" -D made/linux; gh run download "$WINDOWS_RUN" -R "$GITHUB_REPOSITORY" -n windows-release -D made/windows
ls real; find made -name '*.tar.gz' -o -name '*.zip' | sort
newest() { find made -name "$1" | head -1; }
LX=$(newest '*-linux-x86_64.tar.gz'); LA=$(newest '*-linux-aarch64.tar.gz'); WX=$(newest '*-windows-x86_64.zip')
LO=$(ls real/*-linux-x86_64.tar.gz); WO=$(ls real/*-windows-x86_64.zip)
tar xzf "$LO" -C app-old; tar xzf "$LX" -C app-new; unzip -q "$WO" -d win-old; unzip -q "$WX" -d win-new
conf() { find "$1" -name nsh-updater.json | head -1; }
for d in app-old app-new win-old win-new; do say "config in $d: $(conf $d) $(tr -d '\n ' < "$(conf $d)")"; done
nsh keygen "$RUNNER_TEMP/try" > /dev/null; ls "$RUNNER_TEMP" | grep try; PUB=$(tr -d '\n' < "$RUNNER_TEMP/try.pub")
# This checkout only: the tool holds the signing key against nsh.json, so the throw-away key goes there.
python3 - "$GITHUB_WORKSPACE/buwiz-forms/nsh/nsh.json" "$PUB" <<'PY'
import json, sys
p, key = sys.argv[1:]; s = open(p).read(); d = json.loads(s)
def find(o):
    if isinstance(o, dict):
        for k, v in o.items():
            if k == "publicKey": yield v
            else: yield from find(v)
k = list(find(d)); assert len(k) == 1, k
open(p, "w").write(s.replace(k[0], key))
PY
mkdir -p file; ( cd "$GITHUB_WORKSPACE/buwiz-forms"; nsh update-manifest $(for f in "$LX" "$LA" "$WX"; do echo "$RUNNER_TEMP/$f"; done) --entry nsh --key "$RUNNER_TEMP/try.secret" --base-url "https://github.com/$GITHUB_REPOSITORY/releases/download/v1.0.5" --out "$RUNNER_TEMP/file" )
say ""; say "the file the new kit writes:"; tee -a "$R" < file/latest.json; say ""
say "its keys: $(python3 -c "import json; a, b = (json.load(open(p)) for p in ('file/latest.json', 'real/latest.json')); print('new', sorted(a), sorted(next(iter(a['platforms'].values()))), '| 1.0.4', sorted(b), sorted(next(iter(b['platforms'].values()))), '| id', a['id'], b['id'])")"
say ""; say "1.0.4's updater (kit 0.11.1), 1.0.4's own configs, the file above:"
say "$($OLD offer "$(conf app-old)" file/latest.json file/latest.json.sig linux-x86_64 '' "$PUB")"
say "$($OLD offer "$(conf app-old)" file/latest.json file/latest.json.sig linux-aarch64 '' "$PUB")"
say "$($OLD offer "$(conf win-old)" file/latest.json file/latest.json.sig windows-x86_64 '' "$PUB")"
say "with 1.0.4's real key (must be refused, the file is signed with a throw-away one): $($OLD offer "$(conf app-old)" file/latest.json file/latest.json.sig linux-x86_64)"
say ""; say "the new updater (kit 0.12.0), the new packages' configs, the public 1.0.4 file with its real key:"
for p in linux-x86_64 linux-aarch64 windows-x86_64 macos-aarch64 macos-x86_64; do case $p in windows*) c=$(conf win-new);; *) c=$(conf app-new);; esac; say "$p: $($NEW offer "$c" real/latest.json real/latest.json.sig $p) | said to be 1.0.3: $($NEW offer "$c" real/latest.json real/latest.json.sig $p 1.0.3)"; done
say "the new updater reads the new file, said to be 1.0.4: $($NEW offer "$(conf app-new)" file/latest.json file/latest.json.sig linux-x86_64 1.0.4 "$PUB")"
say "control, an app of another id: $($NEW offer "$(conf app-new)" file/latest.json file/latest.json.sig linux-x86_64 1.0.4 "$PUB" com.example.other)"
say ""; say "1.0.4 on Linux replaced by the new package, by 1.0.4's own updater code:"
C=$(conf app-old); EXE=$(find app-old -type f -perm -u+x -exec sh -c 'file -b "$1" | grep -q ELF && echo "$1"' _ {} \; | head -1); say "program: $EXE"
TOP=$(find app-old -mindepth 1 -maxdepth 1); ( cd "$TOP"; find . -type f -print0 | sort -z | xargs -0 sha256sum ) > before.txt
say "$($OLD install "$RUNNER_TEMP/$EXE" "$C" "$RUNNER_TEMP/$LX")"
( cd "$TOP"; find . -type f -print0 | sort -z | xargs -0 sha256sum ) > after.txt; NT=$(find app-new -mindepth 1 -maxdepth 1); ( cd "$NT"; find . -type f -print0 | sort -z | xargs -0 sha256sum ) > want.txt
if diff after.txt want.txt > differ.txt; then say "every file is the new package's: $(wc -l < want.txt) files"; else say "files differ:"; tee -a "$R" < differ.txt; fi
say "control, 1.0.4 before against the new package: $(diff before.txt want.txt | grep -c "^[<>]" || true) lines differ"
say "version in the installed config: $(python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['version'])" "$(conf app-old)")"
