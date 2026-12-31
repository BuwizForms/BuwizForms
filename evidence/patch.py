# Throw-away: puts timings into the preview's three steps.
import pathlib
def sub(p, pairs):
    f = pathlib.Path(p); s = f.read_text()
    for a, b in pairs:
        assert s.count(a) == 1, (p, a, s.count(a)); s = s.replace(a, b)
    f.write_text(s)
sub("screens/form/session.ts", [("      bir.screen_form_preview_sync(s.target.formCode, s.draft, s.pending, this.unlockedFor(s.pending));",
 "      const t0 = Date.now();\n      bir.screen_form_preview_sync(s.target.formCode, s.draft, s.pending, this.unlockedFor(s.pending));\n      console.log(`PERF sync ${t0} ${Date.now() - t0}`);")])
sub("screens/print/PreviewWindow.tsx", [("    void drawOps(props.previewKey)", "    const t0 = Date.now();\n    void drawOps(props.previewKey)"),
 ("        const problem = sheetOpsProblem(parsed);", "        const t1 = Date.now();\n        const problem = sheetOpsProblem(parsed);\n        console.log(`PERF ops ${t0} ${t1 - t0} check ${Date.now() - t1}`);")])
sub("screens/print/SheetCanvas.tsx", [("draw={(cx, size) => drawPage(cx, props.page(), size, token(\"paper\"), props.pixelRatio?.() ?? pixelRatio())}",
 "draw={(cx, size) => { const t0 = Date.now(); drawPage(cx, props.page(), size, token(\"paper\"), props.pixelRatio?.() ?? pixelRatio()); console.log(`PERF draw ${t0} ${Date.now() - t0} ops ${props.page().ops.length}`); }}")])
f = pathlib.Path("PrintDemo.tsx"); s = f.read_text()
f.write_text(s + "\nlet lastBeat = Date.now();\nsetInterval(() => { const now = Date.now(); if (now - lastBeat > 60) console.log(`PERF stall ${lastBeat} ${now - lastBeat}`); lastBeat = now; }, 10);\n")
