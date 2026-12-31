// Throw-away: how long an edit in the form takes to show in the open preview.
import { open, test } from "nsh/test";

for (let round = 1; round <= 3; round++) {
  test(`preview-${round}`, async () => {
    const app = await open("../PrintDemo.tsx", {
      width: 1440, height: 900, platform: "macos", colorScheme: "light",
      host: { params: { start: "form=2551Q/2026/3", savePath: "/tmp/preview-delay.pdf" } },
    });
    await app.waitFor("text:BIR Form 2551Q");
    await app.waitUntil(() => app.enabled("id:fp-print") && !app.shows("text:Opening…"));
    await app.press("id:fp-print");
    await app.waitFor("id:print-window", { timeout: 30_000 });
    await app.wait(2500);
    const key = app.texts().find((t) => t.startsWith("key: "))?.slice(5) ?? "2551Q";
    const preview = app.window(`print:${key}`);
    await app.press("id:fp-nav-2");
    const box = "id:fp-frm2551Qv2018:txt17Specify";
    await app.waitFor(box, { timeout: 15_000 });
    await app.clear(box);
    const rev = () => app.texts().find((t) => t.startsWith("preview 2551Q: revision")) ?? "";
    await app.wait(3000);
    let before = rev();
    await preview.screenshot(`pre-${round}-0-empty.png`);
    for (const [i, letters] of ["x", "y", "z"].entries()) {
      const from = Date.now();
      await app.type(box, letters);
      let changed = 0;
      for (let shot = 1; shot <= 12; shot++) {
        await app.wait(150);
        if (!changed && rev() !== before) changed = Date.now() - from;
        const at = Date.now() - from;
        await preview.screenshot(`pre-${round}-${i + 1}${letters}-${String(shot).padStart(2, "0")}.png`);
        console.log(`SHOT ${round} ${letters} ${shot} asked ${at} taken ${Date.now() - from} ${rev()}`);
      }
      console.log(`CHANGED ${round} ${letters} after ${changed}`);
      before = rev();
    }
  }, 240_000);
}
