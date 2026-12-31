"""same.py <out>: every drawing command (mutool trace) of the prints before/ and after/ hold; names each print that differs, with its lines, and takes the ones that are the same out of both."""
import difflib, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
out = sys.argv[1]
def names(side): return {os.path.relpath(os.path.join(d, f), f"{out}/{side}") for d, _, fs in os.walk(f"{out}/{side}") for f in fs if f.endswith(".pdf")}
def trace(path):
    done = subprocess.run(["mutool", "trace", path], capture_output=True, text=True)
    assert done.returncode == 0 and done.stdout, (path, done.stderr[:200])
    return [line for line in done.stdout.splitlines() if not line.startswith("<document")]
def one(name):
    x, y = trace(f"{out}/before/{name}"), trace(f"{out}/after/{name}")
    if x == y: return name, len(x), []
    return name, len(x), [line for line in difflib.unified_diff(x, y, lineterm="", n=0) if not line.startswith(("---", "+++", "@@"))]
before, after = names("before"), names("after")
with ThreadPoolExecutor(4) as pool: found = list(pool.map(one, sorted(before & after)))
print(len(found), "prints on both sides,", sum(n for _, n, _ in found), "lines of drawing commands; only before:", sorted(before - after), "only after:", sorted(after - before))
same_bytes = sum(open(f"{out}/before/{n}", "rb").read() == open(f"{out}/after/{n}", "rb").read() for n in before & after)
print("the same byte for byte:", same_bytes)
print("the same in every command:", sum(1 for *_, d in found if not d))
for name, _, lines in found:
    if lines: print("DIFFERS", name, len(lines), "lines, gone", sum(1 for line in lines if line[0] == "-"))
with open(f"{out}/differences.txt", "w") as to:
    for name, _, lines in found:
        if lines: to.write(f"== {name}\n" + "\n".join(line[:230] for line in lines[:600]) + "\n")
