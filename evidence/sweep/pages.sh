#!/usr/bin/env bash
# Every page test on the day D, three files at a time as scripts/nsh_screen_tests.sh runs them; a red file runs again alone.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$here/../.."; cd "$root/nsh"; mkdir -p /tmp/out/f
cp "$here/zz_clock.test.tsx" .
one() (
  source "$root/scripts/test-env-prologue.sh" || exit 1
  trap 'rm -rf "$HOME"' EXIT
  export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
  [ -z "$2" ] || export CARGO_NET_OFFLINE=true
  env $2 timeout -k 5 420 nsh test "$1" </dev/null
)
file() { local o="/tmp/out/f/$(echo "$1" | sed 's,^[.]/,,' | tr '/' '_').txt"; one "$1" "$FT" > "$o" 2>&1; local c=$?; echo "$c $1" >> /tmp/out/codes-$2.txt; echo "$c $1"; }
export -f one file; export root
echo "::group::build"; FT= ; one lib/dates.test.ts ""; one screens/calendar/Calendar.test.tsx "" | tail -3; echo "::endgroup::"
. "$here/env.sh"
file ./zz_clock.test.tsx clock; grep -h 'CLOCK' /tmp/out/f/*zz_clock* | head -3; rm zz_clock.test.tsx
find . -mindepth 1 \( -path ./verify -o -name node_modules -o -name target -o -name '.*' \) -prune -o \( -name '*.test.ts' -o -name '*.test.tsx' \) -print | LC_ALL=C sort > /tmp/files
xargs -a /tmp/files -P 3 -I{} bash -c 'file "$1" first' _ {} | grep -v '^0 '
echo "first round done: $(wc -l < /tmp/out/codes-first.txt) files"
grep -v '^0 ' /tmp/out/codes-first.txt | cut -d' ' -f2 > /tmp/again || true
while read -r f; do file "$f" again; echo "::group::$f"; grep -vE '^warn |^✓ Built|^✓ Bundled' "/tmp/out/f/$(echo "$f" | sed 's,^[.]/,,' | tr '/' '_').txt" | cut -c1-900 | tail -60; echo "::endgroup::"; done < /tmp/again
{
  plain() { sed -E 's/\x1b\[[0-9;]*m//g' "$@"; }
  ran=$(for o in /tmp/out/f/*.txt; do plain "$o" | grep -qE '^(✓|✗) .* › ' && echo x; done | wc -l)
  echo "TESTS|$D|$(cat /tmp/out/f/*.txt | plain | grep -cE '^✓ .* › ') passed, $(cat /tmp/out/f/*.txt | plain | grep -cE '^✗ .* › ') failed"
  echo "DONE|$D|pages|$(wc -l < /tmp/files) files, $ran with results|$(wc -l < /tmp/again) red at first, $(grep -vc '^0 ' /tmp/out/codes-again.txt 2>/dev/null) red again alone"
  grep -v '^0 ' /tmp/out/codes-again.txt 2>/dev/null | while read -r c f; do o="/tmp/out/f/$(echo "$f" | sed 's,^[.]/,,' | tr '/' '_').txt"; plain "$o" | grep -E '^✗ .* › ' | sed -E "s/^✗ /RED|$D|pages|/; s/ \([0-9.]+m?s\)$//" || echo "RED|$D|pages|$f (no result, exit $c)"; done
} | tee /tmp/out/sum-pages-$D.txt
exit 0
