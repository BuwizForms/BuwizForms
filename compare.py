import os, pathlib
from PIL import Image, ImageChops, ImageDraw, ImageFont
T = pathlib.Path(os.environ["RUNNER_TEMP"])
out = pathlib.Path("pictures"); out.mkdir(exist_ok=True)
font = ImageFont.load_default(28)
rows = []
def load(d):
    return {p.name: Image.open(p).convert("RGB") for p in sorted((T / d).rglob("*.png"))}
new, old, old2 = load("new"), load("old"), load("old2")
def diff(a, b):
    """Changed pixels, those that change by more than 24 of 255, the largest change and the box around them."""
    d = ImageChops.difference(a, b)
    r, g, bl = d.split()
    m = ImageChops.lighter(ImageChops.lighter(r, g), bl)
    h = m.histogram()
    return m, sum(h[1:]), sum(h[25:]), max(i for i, n in enumerate(h) if n), m.getbbox()
for name in sorted(set(new) | set(old)):
    if name not in new or name not in old:
        rows.append(f"| {name} | only on {'0.12.0' if name in new else '0.11.1'} | | | | |"); continue
    a, b = old[name], new[name]
    if a.size != b.size:
        note = f"size {a.size} and {b.size}"
        w, h = max(a.width, b.width), max(a.height, b.height)
        a2, b2 = Image.new("RGB", (w, h)), Image.new("RGB", (w, h)); a2.paste(a); b2.paste(b); a, b = a2, b2
    else:
        note = f"{a.width} x {a.height}"
    m, n, strong, top, box = diff(a, b)
    c = old2.get(name)
    ctl = "no picture" if c is None else ("other size" if c.size != old[name].size else str(diff(old[name], c)[1]))
    rows.append(f"| {name} | {note} | {n} of {a.width*a.height} | {strong} | {top} | {box} | {ctl} |")
    print(rows[-1])
    marked = b.copy()
    marked.paste((255, 0, 0), mask=m.point(lambda v: 255 if v else 0))
    s = Image.new("RGB", (a.width * 3 + 40, a.height + 50), "white")
    dr = ImageDraw.Draw(s)
    for i, (t, p) in enumerate((("kit 0.11.1", a), ("kit 0.12.0", b), ("changed pixels in red", marked))):
        x = i * (a.width + 20)
        dr.text((x + 8, 8), t, fill="black", font=font); s.paste(p, (x, 50))
    s.save(out / name)
    if box and "wide-light-top" in name:
        for t, i in (("0.11.1", a), ("0.12.0", b)):
            g = i.crop(box).convert("L"); print(t)
            for y in range(g.height): print("".join(" .:*#"[min(4, (255 - g.getpixel((x, y))) // 45)] for x in range(g.width)))
    if box:
        p = 12
        q = (max(0, box[0]-p), max(0, box[1]-p), min(a.width, box[2]+p), min(a.height, box[3]+p))
        k = max(1, min(4, 1400 // max(1, q[2]-q[0])))
        crops = [i.crop(q).resize(((q[2]-q[0])*k, (q[3]-q[1])*k), Image.NEAREST) for i in (a, b)]
        s = Image.new("RGB", (crops[0].width, crops[0].height * 2 + 100), "white"); dr = ImageDraw.Draw(s)
        dr.text((8, 8), "kit 0.11.1", fill="black", font=font); s.paste(crops[0], (0, 50))
        dr.text((8, 58 + crops[0].height), "kit 0.12.0", fill="black", font=font); s.paste(crops[1], (0, 100 + crops[0].height))
        s.save(out / ("close-" + name))
head = "| Picture | Size | Changed pixels | By more than 24 of 255 | Largest change | Where | Changed between two runs on 0.11.1 |\n|---|---|---|---|---|---|---|\n"
pathlib.Path("README.md").write_text("# Base screens on kit 0.11.1 and 0.12.0\n\nLinux, real window. 0.11.1: run 52836942573. 0.12.0: run 52853695908. Control: run 52817690097, also 0.11.1.\n\n" + head + "\n".join(rows) + "\n\n" + "\n".join(f"![{p.name}](pictures/{p.name})" for p in sorted(out.glob("*.png"))) + "\n")
