import os, pathlib, hashlib, shutil
from PIL import Image
T = pathlib.Path(os.environ["RUNNER_TEMP"]) / "all"
out = pathlib.Path("pictures"); out.mkdir(exist_ok=True); L = []
for side in ("old", "new"):
    d = T / f"photos-{side}-wide"
    L.append(f"kit {'0.11.1' if side == 'old' else '0.12.0'}")
    for p in sorted(d.glob("*bar-*.png")):
        im = Image.open(p).convert("RGB"); w, h = im.size
        # The bar's three columns differ from the page beside them.
        n = sum(1 for y in range(60, h - 60) if max(abs(a - b) for a, b in zip(im.getpixel((w - 18, y)), min((im.getpixel((x, y)) for x in range(w - 17, w - 1)), key=sum))) > 8)
        L.append(f"  {p.name}: size {w}x{h}, rows with a bar {n}, darkest {min(sum(im.getpixel((x, h // 3))) for x in range(w - 17, w - 1))}")
        im.crop((w - 60, 0, w, h)).save(out / f"{side}-{p.name}")
    for kind in ("light-step", "light-sections", "dark-step", "dark-sections"):
        g = {}
        for p in sorted(d.glob(f"*run*{kind}.png")):
            im = Image.open(p).convert("RGB"); w, h = im.size
            k = hashlib.sha1(im.crop((400, 60, w - 200, h - 160)).tobytes()).hexdigest()[:8]
            g.setdefault(k, []).append(p.name.split("run")[1][0])
            if len(g[k]) == 1: im.save(out / f"{kind}-{k}.png")
        L.append(f"  {kind}: " + "; ".join(f"{k} in runs {','.join(v)}" for k, v in g.items()))
pathlib.Path("result.txt").write_text("\n".join(L) + "\n"); print("\n".join(L))
