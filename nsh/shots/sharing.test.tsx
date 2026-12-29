// Real-window screenshots of the sharing page: two accounts, choosing forms, and while returns are not on the account.
// `just nsh-shots sharing` saves them. Headless (plain nsh test) it takes no pictures and passes.
import { type App, open, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

for (const look of LOOKS) {
  const show = (params: Record<string, unknown>): Promise<App> =>
    open("../TaxpayerDemo.tsx", {
      width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme, host: { params: { tins: "activated", start: "view=sharing", ...params } },
    });

  test(`the sharing page, ${look.name}`, async () => {
    const app = await show({ sharing: "kept" });
    await app.waitFor("id:sharing-share-1", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `sharing-${look.name}-page`);
    await app.press("id:sharing-share-1-change");
    await app.waitFor("id:sharing-forms-save", { timeout: 5_000 });
    // Away from the list, so that no row is shown under the pointer.
    await app.hover("text:Your forms this year");
    await app.wait(500);
    await shoot(app, `sharing-${look.name}-forms`);
  }, 60_000);

  test(`returns not on the account, ${look.name}`, async () => {
    const app = await show({ sharing: "off" });
    await app.waitFor("id:sharing-not-kept", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `sharing-${look.name}-off`);
  }, 60_000);
}
