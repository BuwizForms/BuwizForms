// Throw-away: where the time of an edit goes on its way to the open preview.
import { open, test } from "nsh/test";

test("cost", async () => {
  const app = await open("../PrintDemo.tsx", {
    width: 1440, height: 900, platform: "macos", colorScheme: "light",
    host: { params: { start: "form=2551Q/2026/3", savePath: "/tmp/preview-cost.pdf" } },
  });
  await app.waitFor("text:BIR Form 2551Q");
  await app.waitUntil(() => app.enabled("id:fp-print") && !app.shows("text:Opening…"));
  await app.press("id:fp-print");
  await app.waitFor("id:print-window", { timeout: 30_000 });
  await app.wait(2500);
  await app.press("id:fp-nav-2");
  const box = "id:fp-frm2551Qv2018:txt17Specify";
  await app.waitFor(box, { timeout: 15_000 });
  await app.clear(box);
  await app.wait(3000);
  for (const letter of ["a", "b", "c", "d", "e", "f"]) {
    const t0 = Date.now();
    await app.type(box, letter);
    console.log(`PERF typed ${t0} ${Date.now() - t0} ${letter}`);
    await app.wait(3000);
    await app.press("id:px-perf-read");
    await app.wait(400);
    await app.waitFor("text:/^PERFTEXT/");
    for (const line of app.texts().find((t) => t.startsWith("PERFTEXT "))!.slice(9).split("|")) console.log(line);
    await app.wait(300);
  }
}, 240_000);
