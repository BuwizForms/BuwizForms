#!/usr/bin/env bash
# Prints every form blank and every sample return with the packages of nsh/Cargo.lock on kit 0.11.1 and on kit 0.12.0, and compares every drawing command.
set -euo pipefail
O=/tmp/out; mkdir -p "$O"; R=evidence/result.txt; : > "$R"
for side in before:0.11.1 after:0.12.0; do
  name=${side%%:*}; kit=${side##*:}; W="evidence/printer"
  cp "evidence/lock-$kit" "$W/Cargo.lock"
  export CARGO_TARGET_DIR="/tmp/target"
  cargo build --manifest-path "$W/Cargo.toml" 2>&1 | tail -3
  cp "$W/Cargo.lock" "$O/lock-$kit"
  cargo tree --locked --manifest-path "$W/Cargo.toml" --prefix none -e normal | sed 's/ (.*//' | sort -u > "$O/tree-$kit"
  /tmp/target/debug/kit-print "$O/$name" evidence/cases > "$O/print-$name.log"
  echo "kit $kit: $(wc -l < "$O/print-$name.log") prints, $(ls "$O/$name/blank" | wc -l) of them blank forms, $(awk '{n += $2} END {print n}' "$O/print-$name.log") pages" | tee -a "$R"
done
echo "packages the prints are built from: $(wc -l < "$O/tree-0.12.0"); different between the two kits:" | tee -a "$R"
diff "$O/tree-0.11.1" "$O/tree-0.12.0" | tee -a "$R" || true
python3 evidence/same.py "$O" | cut -c1-300 | tee -a "$R"
echo "control: one print of the new side replaced by another form's" | tee -a "$R"
mkdir -p "$O/control"; cp -r "$O/before" "$O/control/before"; cp -r "$O/after" "$O/control/after"
set -- "$O"/control/after/blank/*.pdf; cp "$1" "$2"
python3 evidence/same.py "$O/control" | cut -c1-300 | tee -a "$R"
