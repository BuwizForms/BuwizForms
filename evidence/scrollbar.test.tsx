// Throw-away: how long the scroll bar stays after a scroll.
import { open, test } from "nsh/test";
import { shoot } from "./shoot";

for (const code of ["0605", "1701", "2000"]) {
  test(`bar-${code}`, async () => {
    const app = await open("../FormAnyShot.tsx", {
      width: 1440, height: 900, platform: "macos", colorScheme: "light",
      host: { params: { formCode: code, year: 0, period: 0, mode: "sample", openParts: "all" } },
    });
    await app.waitFor("id:fp-check", { timeout: 60_000 });
    await app.waitFor("text:Opening…", { state: "gone", timeout: 60_000 });
    for (const ms of [0, 400, 700, 900, 1200, 2000, 5000]) {
      await app.wait(3000);
      await app.scroll("id:form-scroll", 200);
      const from = Date.now();
      await app.wait(ms);
      const at = Date.now() - from;
      await shoot(app, `bar-${code}-${String(ms).padStart(4, "0")}`);
      console.log(`BAR ${code} wait ${ms} asked at ${at} taken by ${Date.now() - from}`);
    }
  }, 240_000);
}
