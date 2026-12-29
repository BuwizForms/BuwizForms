// Real-window screenshots of what the owner of a shared TIN shows: the list, a filed return and a draft on the form page.
// `just nsh-shots ownerreturns` saves them. Headless (plain nsh test) it takes no pictures and passes.
import { type App, open, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

for (const look of LOOKS) {
  const show = (): Promise<App> =>
    open("../TaxpayerDemo.tsx", {
      width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme,
      host: { params: { tins: "share_view", start: "view=owner_returns", ownerReturns: "some" } },
    });

  for (const [id, name] of [["o-1", "filed"], ["o-2", "draft"]] as const) {
    test(`the owner's returns, ${name}, ${look.name}`, async () => {
      const app = await show();
      await app.waitFor("id:owner-return-o-1", { timeout: 30_000 });
      await app.wait(800);
      if (name === "filed") await shoot(app, `ownerreturns-${look.name}-list`);
      await app.press(`id:owner-return-${id}`);
      await app.waitFor("id:fp-owner-view", { timeout: 30_000 });
      await app.wait(800);
      await shoot(app, `ownerreturns-${look.name}-${name}`);
    }, 90_000);
  }
}
