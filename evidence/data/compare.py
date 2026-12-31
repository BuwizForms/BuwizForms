#!/usr/bin/env python3
"""compare.py <before.db> <after.db> <before.json> <after.json> <again.db> : every row and every answer of the released version, looked for in the newer one."""
import sys, sqlite3, json
b, a, bj, aj, again = sys.argv[1:6]
def tables(p):
    c = sqlite3.connect(f"file:{p}?mode=ro", uri=True); c.text_factory = lambda x: x.decode("utf-8", "surrogateescape")
    names = [r[0] for r in c.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%' order by 1")]
    out = {}
    for n in names:
        cols = [r[1] for r in c.execute(f'pragma table_info("{n}")')]
        out[n] = (cols, [dict(zip(cols, r)) for r in c.execute(f'select * from "{n}" order by rowid')])
    return c.execute("pragma user_version").fetchone()[0], c.execute("pragma integrity_check").fetchone()[0], len(c.execute("pragma foreign_key_check").fetchall()), out
vb, ib, fb, B = tables(b); va, ia, fa, A = tables(a); vg, ig, fg, G = tables(again)
bad = 0
print(f"schema {vb} -> {va}; integrity: {ib} -> {ia}; broken links: {fb} -> {fa}")
bad += ia != "ok" or fa > fb
rows = 0; cells = 0; filled = []; empty = []
for t, (cols, before) in B.items():
    if t not in A: print(f"TABLE GONE: {t}, {len(before)} rows"); bad += 1; continue
    after = A[t][1]
    lost = [c for c in cols if c not in A[t][0]]
    if lost: print(f"COLUMNS GONE: {t} {lost}"); bad += 1
    if len(before) != len(after): print(f"ROWS: {t} {len(before)} -> {len(after)}"); bad += 1
    for n, (x, y) in enumerate(zip(before, after)):
        rows += 1
        for c in cols:
            cells += 1
            if c in y and (type(x[c]) is not type(y[c]) or x[c] != y[c]): print(f"CELL: {t} row {n+1} {c}: {str(x[c])[:160]!r} -> {str(y[c])[:160]!r}"); bad += 1
    (filled if before else empty).append(f"{t} {len(before)}" if before else t)
print(f"tables with rows ({len(filled)}): " + ", ".join(filled)); print(f"tables without a row, so not proven ({len(empty)}): " + ", ".join(empty))
print(f"rows compared {rows}, cells compared {cells}")
print("new tables: " + (", ".join(f"{t} {len(A[t][1])}" for t in A if t not in B) or "none"))
for t in A:
    if t in B:
        new = [c for c in A[t][0] if c not in B[t][0]]
        if new: print(f"new columns: {t} {new}")
if G != A: print("A SECOND OPEN CHANGED ROWS: " + ", ".join(t for t in A if G.get(t) != A[t])); bad += 1
else: print("a second open changes no row")
x, y = json.load(open(bj))["same"], json.load(open(aj)); newer = y.get("newer"); y = y["same"]
diff = []; said = 0
def walk(p, u, v):
    global said
    if isinstance(u, dict) and isinstance(v, dict):
        for k in sorted(set(u) | set(v)):
            if k not in u: diff.append(f"{p}/{k}: new, {json.dumps(v[k])[:120]}")
            elif k not in v: diff.append(f"{p}/{k}: gone, was {json.dumps(u[k])[:120]}")
            else: walk(f"{p}/{k}", u[k], v[k])
    elif isinstance(u, list) and isinstance(v, list) and len(u) == len(v):
        for n, (i, j) in enumerate(zip(u, v)): walk(f"{p}[{n}]", i, j)
    else:
        said += 1
        if u != v: diff.append(f"{p}: {json.dumps(u, ensure_ascii=False)[:200]} -> {json.dumps(v, ensure_ascii=False)[:200]}")
walk("", x, y)
print(f"answers of the app's own reads: {len(x)}, single values {said}, different {len(diff)}")
for d in diff[:60]: print("  ANSWER " + d)
refused = [k for k, v in x.items() if isinstance(v, dict) and "refused" in v]
print("reads the released version itself refused: " + (", ".join(refused) or "none"))
if newer is not None:
    print("only in the newer version, one line for each return:")
    for r in newer: print("  " + json.dumps(r))
print(f"FAULTS IN ROWS: {bad}; DIFFERENT ANSWERS: {len(diff)}")
