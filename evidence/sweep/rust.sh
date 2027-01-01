#!/usr/bin/env bash
# rust.sh <kind> <cargo arguments>: builds once, then runs the tests on each day of DAYS.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; kind=$1; shift
mkdir -p /tmp/out
cargo test --locked "$@" --no-run || exit 1
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="$here/runner.sh"
for D in $DAYS; do
  export D; . "$here/env.sh"
  echo "::group::$kind $D"
  cargo test --locked "$@" --no-fail-fast > /tmp/out/$kind-$D.txt 2>&1
  echo "exit $?"
  grep -hE '^test result' /tmp/out/$kind-$D.txt | awk '{p+=$4;f+=$6} END {print "programs",NR,"passed",p,"failed",f}'
  sed -n '/^---- .* stdout ----$/,/^failures:$/p' /tmp/out/$kind-$D.txt | cut -c1-600 | head -400
  grep -nE 'could not (execute|compile)|signal:|exit status: 124' /tmp/out/$kind-$D.txt | head
  echo "::endgroup::"
  n=$(grep -hE '^test result' /tmp/out/$kind-$D.txt | wc -l)
  echo "DONE|$D|$kind|$n test programs|$(grep -hE '^test result' /tmp/out/$kind-$D.txt | awk '{p+=$4;f+=$6} END {print p" passed "f" failed"}')" | tee -a /tmp/out/sum-$kind-$D.txt
  awk '/^failures:$/{on=1;next} /^test result/{on=0} on&&/^    [^ ]+$/{print $1}' /tmp/out/$kind-$D.txt | sort -u | sed "s/^/RED|$D|$kind|/" | tee -a /tmp/out/sum-$kind-$D.txt
done
