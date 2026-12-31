import os, pathlib
from PIL import Image, ImageChops, ImageDraw, ImageFont
T = pathlib.Path(os.environ["RUNNER_TEMP"])
out = pathlib.Path("pictures"); out.mkdir(exist_ok=True)
font = ImageFont.load_default(28)
rows = []
import sys
def files(d):
    return {p.name: p for p in sorted((T / d).rglob("*.png"))}
def pic(p): return Image.open(p).convert("RGB")
new, old, old2 = files("new"), files("old"), files("old2")
def diff(a, b):
    d = ImageChops.difference(a, b); r, g, bl = d.split()
    m = ImageChops.lighter(ImageChops.lighter(r, g), bl); h = m.histogram()
    return m, sum(h[1:]), sum(h[25:]), max((i for i, n in enumerate(h) if n), default=0), m.getbbox()
same, table, extra = 0, [], []
for name in sorted(set(new) | set(old)):
    if name not in new or name not in old:
        extra.append(f"- {name}: only on kit {'0.12.0' if name in new else '0.11.1'}"); continue
    a, b = pic(old[name]), pic(new[name])
    if a.size != b.size:
        extra.append(f"- {name}: size {a.size} on 0.11.1, {b.size} on 0.12.0"); continue
    m, n, strong, top, box = diff(a, b)
    if not n: same += 1; continue
    # The window buttons of GTK stand in the title bar, the top 40 rows.
    body = m.crop((0, 40, a.width, a.height)); hb = body.histogram(); nb, sb = sum(hb[1:]), sum(hb[25:]); bb = body.getbbox()
    c = old2.get(name); ctl = "no picture"
    if c is not None:
        c = pic(c); ctl = "other size" if c.size != a.size else str(sum(ImageChops.lighter(ImageChops.lighter(*ImageChops.difference(a, c).split()[:2]), ImageChops.difference(a, c).split()[2]).crop((0, 40, a.width, a.height)).histogram()[1:]))
    table.append((sb, nb, name, n, top, bb, ctl))
    if nb:
        marked = b.copy(); marked.paste((255, 0, 0), mask=m.point(lambda v: 255 if v else 0))
        s = Image.new("RGB", (a.width * 3 + 40, a.height + 50), "white"); dr = ImageDraw.Draw(s)
        for i, (t, p) in enumerate((("kit 0.11.1", a), ("kit 0.12.0", b), ("changed pixels in red", marked))):
            x = i * (a.width + 20); dr.text((x + 8, 8), t, fill="black", font=font); s.paste(p, (x, 50))
        s.save(out / name)
table.sort(reverse=True)
below = [t for t in table if t[1]]
text = f"# Screens on kit 0.11.1 and 0.12.0\n\nLinux, real windows. {len(set(new) & set(old))} pictures on both kits; {same} the same in every pixel; {len(table) - len(below)} differ only in the title bar's top 40 rows; {len(below)} differ below it. The control column counts the changed pixels below the title bar between two runs on kit 0.11.1.\n\n"
text += "\n".join(extra) + ("\n\n" if extra else "")
text += "| Picture | Changed below the title bar | By more than 24 of 255 | Where | Largest change | Control |\n|---|---|---|---|---|---|\n"
text += "\n".join(f"| {'[' + n + '](pictures/' + n + ')'} | {nb} | {sb} | {bb} | {top} | {ctl} |" for sb, nb, n, _, top, bb, ctl in below) + "\n"
pathlib.Path("README.md").write_text(text); print(text[:20000])
