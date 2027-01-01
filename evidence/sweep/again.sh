#!/usr/bin/env bash
# One test many times, on the pretend days and on the real one, alone and beside the whole crate.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; t=a_checkpoint_a_reader_holds_back_stops_the_database_import
b=$(cargo test --locked -p bir-app-api --lib --no-run --message-format=json 2>/dev/null | python3 -c 'import json,sys
for l in sys.stdin:
    d=json.loads(l)
    if d.get("executable") and d["target"]["name"] in("bir_app_api","bir-app-api"): print(d["executable"])' | tail -1)
echo "program $b"; cd crates/bir-app-api
tell() { sed 's/\x1b\[[0-9;]*m//g' "$1" | grep -nE "panicked at|^  *(left|right):|Error|checkpoint" | cut -c1-500 | head -12; }
for D in 2027-01-31 2026-12-15 real; do
  if [ $D = real ]; then FT="A=1"; else export D; . "$here/env.sh"; fi
  bad=0; for i in $(seq 40); do env $FT timeout 120 "$b" --exact bir_module::tests::$t > /tmp/o.txt 2>&1 || { bad=$((bad+1)); [ $bad -le 2 ] && tell /tmp/o.txt; }; done
  echo "ALONE|$D|40 times|$bad red"
  bad=0; for i in $(seq 8); do env $FT timeout 900 "$b" bir_module:: > /tmp/o.txt 2>&1; grep -qE "^test bir_module::tests::$t .*ok$" /tmp/o.txt && ! grep -q "^    bir_module::tests::$t$" /tmp/o.txt || { bad=$((bad+1)); [ $bad -le 2 ] && tell /tmp/o.txt; }; grep '^test result' /tmp/o.txt | tail -1; done
  echo "TOGETHER|$D|8 times|$bad red"
done
exit 0
