import os, pathlib, re
from PIL import Image, ImageChops
T = pathlib.Path(os.environ["RUNNER_TEMP"]) / "all"
out = pathlib.Path("pictures"); out.mkdir(exist_ok=True); L = []
for side in ("old", "new"):
    d = T / f"photos-{side}-wide"
    L.append(f"kit {'0.11.1' if side == 'old' else '0.12.0'}")
    times = (d / "wide-times.txt") if (d / "wide-times.txt").exists() else (d / "times.txt")
    L += ["  " + m for m in re.findall(r"(?:SHOT|CHANGED) .*", times.read_text())]
    for r in "123":
        last = None; row = []
        for p in sorted(d.glob(f"*pre-{r}-*.png")):
            im = Image.open(p).convert("RGB")
            if last is not None and (im.size != last.size or ImageChops.difference(im, last).getbbox()):
                row.append(p.name[-8:-4] if "empty" not in p.name else "empty"); im.crop((250, 560, 620, 720)).save(out / f"{side}-{p.name}")
                row[-1] = p.name.split(f"pre-{r}-")[1][:-4] + " " + str(ImageChops.difference(im, last).getbbox())
            last = im
        L.append(f"  round {r}: the picture changes at " + "; ".join(row))
pathlib.Path("result.txt").write_text("\n".join(L) + "\n"); print("\n".join(L))
