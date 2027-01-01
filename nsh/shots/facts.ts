// Pictures for one decision (never merged): the questions about each year's tax facts, in a real window. Made-up data.
import { open, test } from "nsh/test";
import { shoot } from "./shoot";

export function facts(look: { name: string; width: number; height: number }): void {
  for (const colorScheme of ["light", "dark"] as const) {
    const name = (page: string) => `facts-${page}-${look.name}-${colorScheme}`;
    const at = (entry: string, params: Record<string, unknown>) =>
      open(entry, { width: look.width, height: look.height, platform: "macos", colorScheme, host: { params } });
    const settings = (params: Record<string, unknown>) => at("../SettingsDemo.tsx", { solo: true, cloud: "in", ...params });

    for (const [page, returns] of [["1-consent-question", "ask"], ["2-facts-alone-question", "on"]] as const) {
      test(name(page), async () => {
        const app = await settings({ returns, facts: "no" });
        await app.waitFor("id:returns-question", { timeout: 60_000 });
        await app.wait(1000);
        await shoot(app, name(page));
      }, 180_000);
    }

    test(name("3-settings-switch"), async () => {
      const app = await settings({ returns: "on", facts: "yes", start: "section=account" });
      await app.waitFor("id:settings-years-switch", { timeout: 60_000 });
      if (look.width < 600) await app.scroll("id:settings-scroll", 200).catch(() => {});
      await app.wait(1000);
      await shoot(app, name("3-settings-switch"));
      await app.press("id:settings-returns-switch");
      await app.waitFor("id:settings-returns-stop-facts", { timeout: 10_000 });
      await app.wait(800);
      await shoot(app, name("4-stop-dialog"));
    }, 180_000);

    test(name("8-settings-says-a-year-waits"), async () => {
      const app = await settings({ returns: "on", facts: "differ", start: "section=account" });
      await app.waitFor("id:settings-returns-waiting", { timeout: 60_000 });
      if (look.width < 600) await app.scroll("id:settings-scroll", 200).catch(() => {});
      await app.wait(1000);
      await shoot(app, name("8-settings-says-a-year-waits"));
    }, 180_000);

    test(name("9-home-says-what-waits"), async () => {
      const app = await at("../FilingsDemo.tsx", { start: "view=home", differs: true, years: true });
      await app.waitFor("id:home-choices", { timeout: 60_000 });
      await app.wait(1000);
      await shoot(app, name("9-home-says-what-waits"));
    }, 180_000);

    for (const [page, years] of [["two-devices", true], ["two-devices-sent-return", "kept"]] as const) {
      test(name(page), async () => {
        const app = await at("../FilingsDemo.tsx", { years });
        await app.waitFor("id:filings-differs", { timeout: 60_000 });
        await app.wait(1000);
        if (years === true) await shoot(app, name("5-two-devices-in-filings"));
        await app.press("id:differs-00012345300000-2026-choose");
        await app.waitFor("id:differs-ask-here", { timeout: 10_000 });
        await app.wait(800);
        await shoot(app, name(years === true ? "6-two-devices-question" : "7-two-devices-question-after-a-sent-return"));
      }, 180_000);
    }
  }
}
