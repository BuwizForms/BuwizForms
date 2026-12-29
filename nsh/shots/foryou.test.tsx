// Real-window screenshots of a return that another account filed for the owner: its card and page, and the BIR's copy of one that does not
// match. `just nsh-shots foryou` saves them. Headless (plain nsh test) it takes no pictures and passes.
import { type App, open, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

const ENTRY = "../FilingsDemo.tsx";

for (const look of LOOKS) {
  const show = (params: Record<string, unknown>): Promise<App> =>
    open(ENTRY, { width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme, host: { params } });

  test(`filed for you, ${look.name}`, async () => {
    const app = await show({ opens: true, forYou: true });
    await app.waitFor("id:filings", { timeout: 30_000 });
    if (look.width < 600) await app.press("id:filings-tabs >> label:Confirmed");
    await app.waitFor("text:Filed for you by another account", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `foryou-${look.name}-filings`);
    await app.press("id:return-4");
    await app.waitFor("id:fp-filed-for-you", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `foryou-${look.name}-form`);
  }, 90_000);

  test(`the BIR's copy, ${look.name}`, async () => {
    const app = await show({ elsewhere: "rows" });
    await app.waitFor("id:filings-elsewhere", { timeout: 30_000 });
    for (let i = 0; i < 6; i++) await app.scroll("id:filings-scroll", 1500).catch(() => {});
    await app.wait(800);
    await shoot(app, `foryou-${look.name}-list`);
    await app.press("id:elsewhere-f-3-file");
    await app.waitFor("text:14 Total Amount of Compensation", { timeout: 5_000 });
    await app.hover("text:1601C Jul 2026, as the BIR has it");
    await app.wait(500);
    await shoot(app, `foryou-${look.name}-copy`);
  }, 60_000);
}
