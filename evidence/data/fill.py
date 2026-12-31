#!/usr/bin/env python3
"""One made-up row, by SQL, in each table that 1.0.4 made and the steps left empty."""
import sqlite3, sys
c = sqlite3.connect(sys.argv[1]); done = []; no = []
for (t,) in c.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%' order by 1").fetchall():
    if c.execute(f'select count(*) from "{t}"').fetchone()[0]: continue
    cols = [(r[1], (r[2] or "").upper(), r[5]) for r in c.execute(f'pragma table_info("{t}")')]
    use = [(n, k) for n, k, pk in cols if not (pk and "INT" in k)]
    val = lambda n, k: 7 if "INT" in k else 1.5 if "REAL" in k else "12345678900000" if "tin" in n else '{"made":"up"}' if "json" in n else "2026-06-01T00:00:00Z" if n.endswith("_at") or "date" in n else f"made-up {n} ñ"
    try: c.execute(f'insert into "{t}" ({", ".join(chr(34)+n+chr(34) for n, _ in use)}) values ({", ".join("?" * len(use))})', [val(n, k) for n, k in use]); done.append(t)
    except sqlite3.Error as e: no.append(f"{t} ({e})")
c.commit()
print("filled by SQL, not by the app: " + ", ".join(done)); print("left empty: " + (", ".join(no) or "none"))
