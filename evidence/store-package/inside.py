"""inside.py <package.msix> <repository> <locked list>: looks for test servers, secrets and names of people's computers in every
file of a package. The log gets counts only; the texts themselves go into the list, which the job locks."""
import re, subprocess, sys, zipfile
from collections import Counter

# (kind, a fixed piece that every hit holds, the letters that may stand around that piece, the exact form)
LETTERS, HOST = rb"[A-Za-z0-9._%+/=:@-]", rb"[A-Za-z0-9.-]"
LOOK = [
    ("web address", [b"http://", b"https://"], rb"https?://[A-Za-z0-9.-]+(?::[0-9]+)?"),
    ("test or private server", [b".fly.dev", b".internal", b"neon.tech", b"staging", b"ngrok", b"trycloudflare", b"workers.dev", b"pages.dev"],
     rb"[A-Za-z0-9.-]*(?:\.fly\.dev|\.internal\b|neon\.tech|staging[A-Za-z0-9-]*\.[a-z]+|ngrok|trycloudflare|workers\.dev|pages\.dev)[A-Za-z0-9.:/-]*"),
    ("this computer", [b"localhost", b"127.0.0.1", b"0.0.0.0", b"10.0.2.2"], rb"(?:localhost|127\.0\.0\.1|0\.0\.0\.0|10\.0\.2\.2)(?::[0-9]+)?"),
    ("mail address", [b"@"], rb"[A-Za-z0-9._%+-]{2,}@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[a-z]{2,}"),
    ("home folder", [b"/Users/", b"/home/", b"\\Users\\"], rb"(?:/Users/|/home/|\\Users\\)[A-Za-z0-9._-]+"),
    ("private key", [b"PRIVATE KEY-----"], rb"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
    ("key of a service", [b"AKIA", b"ghp_", b"gho_", b"ghu_", b"ghs_", b"ghr_", b"github_pat_", b"sk-", b"re_", b"xox", b"AIza", b"SG.", b"eyJ"],
     rb"(?:AKIA[0-9A-Z]{16}|gh[pousr]_[0-9A-Za-z]{30,}|github_pat_[0-9A-Za-z_]{30,}|sk-[0-9A-Za-z_-]{24,}|re_[0-9A-Za-z]{8,}_[0-9A-Za-z]{16,}|xox[abpr]-[0-9A-Za-z-]{20,}|AIza[0-9A-Za-z_-]{35}|SG\.[0-9A-Za-z_-]{20,}\.[0-9A-Za-z_-]{20,}|eyJ[0-9A-Za-z_-]{16,}\.eyJ[0-9A-Za-z_-]{16,}\.[0-9A-Za-z_-]{16,})"),
    ("database address", [b"postgres", b"mysql://", b"redis://", b"libsql://", b"mongodb", b"sftp://", b"ftp://"],
     rb"(?:postgres(?:ql)?|mysql|redis|libsql|mongodb(?:\+srv)?|sftp|ftp)://[^\s\x00\"'<>]{4,80}"),
]
package, repository, locked = sys.argv[1:4]
known = lambda text: subprocess.run(["git", "-C", repository, "grep", "-qF", "-e", text, "HEAD", "--", ".", ":!evidence"]).returncode == 0
found, places = {kind: Counter() for kind, _, _ in LOOK}, {}


def look(name, blob):
    for kind, pieces, pattern in LOOK:
        exact, seen = re.compile(pattern), set()
        for piece in pieces:
            at = blob.find(piece)
            while at >= 0:
                start = max(0, at - 80)
                for match in exact.finditer(blob, start, at + 200):
                    if match.start() <= at + len(piece) and match.end() > at and match.start() not in seen:
                        seen.add(match.start())
                        text = match.group().decode("latin-1")
                        found[kind][text] += 1
                        places.setdefault((kind, text), set()).add(name)
                at = blob.find(piece, at + len(piece))


with zipfile.ZipFile(package) as archive:
    for info in archive.infolist():
        data = archive.read(info)
        look(info.filename, data)
        if info.filename.endswith((".exe", ".pri")):
            for text in re.findall(rb"(?:[\x20-\x7e]\x00){6,}", data):
                look(info.filename + " (wide)", text[::2])
with open(locked, "w") as out:
    for kind, texts in found.items():
        strange = {t for t in texts if not known(t)}
        print(f"{kind}: {len(texts)} different, {len(strange)} of them not in the repository")
        for text in sorted(texts):
            out.write(f"{kind}\t{'-' if text in strange else 'repository'}\t{texts[text]}\t{text}\t{', '.join(sorted(places[(kind, text)]))[:160]}\n")
