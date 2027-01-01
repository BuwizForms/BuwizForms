// Real-window screenshots of "Mark as paid" (Filings and the form page, before and after) and of the choice between two versions.
// `just nsh-shots paid` saves them. Headless (plain nsh test) it takes no pictures and passes.
import { type App, open, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

const ENTRY = "../FilingsDemo.tsx";

for (const look of LOOKS) {
  const show = (params: Record<string, unknown> = {}): Promise<App> =>
    open(ENTRY, { width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme, host: { params } });

  test(`Mark as paid, ${look.name}`, async () => {
    const app = await show({ opens: true });
    await app.waitFor("id:return-4-paid", { timeout: 30_000 });
    if (look.width < 600) await app.press("id:filings-tabs >> label:Confirmed");
    await app.wait(800);
    await shoot(app, `paid-${look.name}-filings`);
    await app.press("id:return-4");
    await app.waitFor("id:fp-paid", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `paid-${look.name}-form-confirmed`);
    await app.press("id:fp-paid");
    await app.waitFor("id:fp-paid >> text:Mark as unpaid", { timeout: 10_000 });
    // Away from the button, so that it is shown at rest.
    await app.hover("id:fp-status");
    await app.wait(500);
    await shoot(app, `paid-${look.name}-form-paid`);
  }, 90_000);

  for (const [name, params] of [["years", { years: true }], ["years-kept", { years: "kept" }]] as const) {
    test(`which tax facts to keep, ${name}, ${look.name}`, async () => {
      const app = await show(params);
      await app.waitFor("id:filings-differs", { timeout: 30_000 });
      await app.wait(800);
      await shoot(app, `paid-${look.name}-${name}`);
      const id = "differs-00012345300000-2026-choose";
      await app.press(`id:${id}`);
      await app.waitFor("id:differs-ask-here", { timeout: 5_000 });
      await app.wait(500);
      await shoot(app, `paid-${look.name}-${name}-choose`);
    }, 60_000);
  }

  test(`which one to keep, ${look.name}`, async () => {
    const app = await show({ differs: true });
    await app.waitFor("id:filings-differs", { timeout: 30_000 });
    await app.wait(800);
    await shoot(app, `paid-${look.name}-differs`);
    await app.press("id:differs-changed-choose");
    await app.waitFor("id:differs-ask-here", { timeout: 5_000 });
    await app.wait(500);
    await shoot(app, `paid-${look.name}-choose`);
  }, 60_000);
}
