#!/usr/bin/env bash
# One small try of the pretend clock on the page tests: three files, each with a limit of three minutes.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; root="$here/../.."; cd "$root/nsh"
cp "$here/zz_clock.test.tsx" .
one() (
  source "$root/scripts/test-env-prologue.sh" || exit 1
  trap 'rm -rf "$HOME"' EXIT
  export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
  env $2 timeout -k 5 180 nsh test "$1" </dev/null 2>&1 | grep -vE '^warn '
)
export RUST_BACKTRACE=0
( source "$root/scripts/test-env-prologue.sh"; export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0; nsh test lib/dates.test.ts </dev/null 2>&1 | tail -3 )
for D in 2027-01-10 2028-02-29; do
  . "$here/env.sh"
  for f in zz_clock.test.tsx screens/calendar/Calendar.test.tsx screens/home/home.test.tsx; do s=$SECONDS; echo "== $D $f"; one "$f" "$FT"; echo "took $((SECONDS-s)) s"; done
done
