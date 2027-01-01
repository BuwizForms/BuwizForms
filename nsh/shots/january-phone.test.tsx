// Pictures for one decision (never merged): "Tax year 2027 is not added yet" on a phone, at the usual and the largest text. Made-up data.
import { open, test } from "nsh/test";
import { shoot } from "./shoot";

for (const [size, textScale] of [["usual-text", 1], ["largest-text", 3.12]] as const)
  for (const colorScheme of ["light", "dark"] as const) {
    const name = `january-7-not-added-after-phone-${size}-${colorScheme}`;
    test(name, async () => {
      const app = await open("../CalendarDemo.tsx", {
        width: 390, height: 844, platform: "macos", colorScheme,
        host: { params: { forms: ["1601C", "2551Q", "2550Q", "1701"], taxYears: [2026], start: "view=home", textScale } },
      });
      await app.waitFor("id:missing-year", { timeout: 60_000 });
      await app.wait(1000);
      await shoot(app, name);
      if (textScale > 1) {
        await app.scroll("id:main-scroll", 400);
        await app.wait(600);
        await shoot(app, `${name}-scrolled`);
      }
    }, 180_000);
  }
