import os, pathlib, re, statistics as st
T = pathlib.Path(os.environ["RUNNER_TEMP"]) / "all"; L = []
pathlib.Path("pictures").mkdir(exist_ok=True); pathlib.Path("pictures/none.txt").write_text("no pictures\n")
for mode in ("fast", "dev"):
    for side in ("old", "new"):
        f = T / f"photos-{side}-{mode}" / "times.txt"; L.append(f"== {'other crates at level 3, as kit 0.11.1 built them,' if mode == 'fast' else 'development'} build, kit {'0.11.1' if side == 'old' else '0.12.0'}")
        if not f.exists(): L.append("no times"); continue
        ev = sorted({(int(m[1]), m[0], int(m[2]), m[3].strip()) for m in re.findall(r"PERF (\w+) (\d{12,}) (\d+)([^\n]*)", f.read_text())})
        typed = [e for e in ev if e[1] == "typed"]; ends = {"sync": [], "ops": [], "draw": [], "shown": []}
        for i, t in enumerate(typed):
            stop = typed[i + 1][0] if i + 1 < len(typed) and typed[i + 1][0] - t[0] < 20000 else t[0] + 3500
            mine = [e for e in ev if t[0] <= e[0] < stop]
            L.append(f"  {t[3]}: " + "; ".join(f"{k} at {a - t[0]} took {d} {x}".strip() for a, k, d, x in mine))
            for k in ("sync", "ops", "draw"):
                v = [d for a, kk, d, x in mine if kk == k]
                if v: ends[k].append(sum(v))
            last = [a + d - t[0] for a, k, d, x in mine if k == "draw"]
            if last: ends["shown"].append(max(last))
        L.append("  middle values, ms: " + ", ".join(f"{k} {st.median(v)} (n {len(v)})" for k, v in ends.items() if v))
pathlib.Path("result.txt").write_text("\n".join(L) + "\n"); print("\n".join(L))
