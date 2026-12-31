#!/usr/bin/env bash
# The released 1.0.4 writes a database, this branch's code opens it, every row and answer is compared.
set -euo pipefail
HERE=$PWD; W=/tmp/w; mkdir -p $W; R=$HERE/evidence/data/result.txt; : > "$R"
say() { echo "$*" | tee -a "$R"; }
make() { # name, checkout, features
  mkdir -p "$W/$1"; cp -r "$HERE/evidence/data/src" "$W/$1/"; sed "s|BIR_CORE|$2/crates/bir-core|" "$HERE/evidence/data/Cargo.toml" > "$W/$1/Cargo.toml"
  cp "$2/nsh/Cargo.lock" "$W/$1/Cargo.lock"
  CARGO_TARGET_DIR="$W/target-$1" cargo build --manifest-path "$W/$1/Cargo.toml" --features "$3" 2>&1 | grep -vE '^ *(Compiling|Downloaded|Downloading|Adding|Removing|Updating)' | tail -60
  cp "$W/target-$1/debug/data-proof" "$W/$1.bin"
}
make old "$OLD" write
make old-read "$OLD" ""  
make new "$HERE" newer
export HOME=/tmp/home XDG_DATA_HOME=/tmp/home/data; mkdir -p "$XDG_DATA_HOME"; cd "$W"
say "written by: tag v1.0.4 ($(git -C "$OLD" rev-parse --short HEAD)); opened by: $(git -C "$HERE" log -1 --format=%h -- crates nsh) (code of this branch)"
mkdir -p db; ./old.bin write db/bir_data.db 2>&1 | tee -a "$R"
python3 "$HERE/evidence/data/fill.py" db/bir_data.db 2>&1 | tee -a "$R"
./old-read.bin read db/bir_data.db settled.json   # 1.0.4 starts once more on it
say "kind of database: $(head -c 15 db/bir_data.db)"
for n in before readold readnew again goon; do mkdir -p $n; cp db/bir_data.db $n/; done
./old-read.bin read readold/bir_data.db old.json 2>&1 | tee -a "$R"
./new.bin read readnew/bir_data.db new.json 2>&1 | tee -a "$R"
cp readnew/bir_data.db again/bir_data.db; ./new.bin read again/bir_data.db again.json
say "the reader of 1.0.4 on its own file:"; python3 "$HERE/evidence/data/compare.py" before/bir_data.db readold/bir_data.db old.json old.json readold/bir_data.db | grep -E 'CELL|ROWS|FAULTS' | tee -a "$R" || true
say "== 1.0.4 against the newer code"
python3 "$HERE/evidence/data/compare.py" before/bir_data.db readnew/bir_data.db old.json new.json again/bir_data.db 2>&1 | tee -a "$R"
say "== control: one cell of a copy changed, the comparison must see it"
mkdir -p control; cp readnew/bir_data.db control/; python3 - <<'E'
import sqlite3; c = sqlite3.connect("control/bir_data.db"); print("changed", c.execute("update settings set value='x' where key='proof_made_up'").rowcount); c.commit()
E
python3 "$HERE/evidence/data/compare.py" before/bir_data.db control/bir_data.db old.json new.json control/bir_data.db | grep -E 'CELL|FAULTS' | tee -a "$R"
say "== the newer code goes on working with it"
./new.bin go-on goon/bir_data.db 2>&1 | tee -a "$R"
./new.bin read goon/bir_data.db goon.json; python3 - <<'E' | tee -a "$R"
import json
a, b = json.load(open("new.json"))["same"], json.load(open("goon.json"))["same"]
print("  answers that changed: " + ", ".join(k for k in a if a[k] != b[k]))
E
