"""shapes.py <new.msix> <new list> <old list>: says what kind of text each strange hit is, never the text itself."""
import re, sys, zipfile
package, new, old = sys.argv[1:4]
rows = [line.rstrip("\n").split("\t") for line in open(new, encoding="utf-8")]
before = {(r[0], r[3]) for r in (line.rstrip("\n").split("\t") for line in open(old, encoding="utf-8"))}
blobs = {}
with zipfile.ZipFile(package) as archive:
    for info in archive.infolist():
        blobs[info.filename] = archive.read(info)
SAFE = {"runner", "runneradmin", "Public", "user", "root"}
WORDS = re.compile(r"[a-z]{2,}(?:[-_][a-z]{2,})+")
for kind in ("key of a service", "home folder", "this computer", "private key", "test or private server"):
    hits = [r for r in rows if r[0] == kind and r[1] == "-"]
    print(f"== {kind}: {len(hits)}")
    for _, _, count, text, places in hits:
        start = re.match(r"AKIA|gh[pousr]_|github_pat_|sk-|re_|xox[abpr]-|AIza|SG\.|eyJ|/Users/|/home/|\\Users\\|[a-z0-9.]+", text).group()
        raw, glued = text.encode("latin-1"), None
        for blob in blobs.values():
            at = blob.find(raw)
            if at > 0:
                glued = bool(re.match(rb"[A-Za-z0-9_-]", blob[at - 1:at])); break
        person = None if kind != "home folder" else re.split(r"[/\\]", text)[2] in SAFE
        print("  ", {"starts": start, "letters": len(text), "times": int(count), "part of a longer word": glued,
              "only small words with - or _": bool(WORDS.fullmatch(text)), "digits": sum(c.isdigit() for c in text),
              "capitals": sum(c.isupper() for c in text), "also in 1.0.3": (kind, text) in before,
              "build machine's own folder": person, "in": places[:60]})
for kind in sorted({r[0] for r in rows}):
    mine = {r[3] for r in rows if r[0] == kind and r[1] == "-"}
    print(f"{kind}: strange {len(mine)}, of them not in 1.0.3: {len([t for t in mine if (kind, t) not in before])}")
