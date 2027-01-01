// Pictures for one decision (never merged): the app on 1 January 2027, in a real window. Made-up data.
import { open, test } from "nsh/test";
import { shoot } from "./shoot";

const WHEN = "after";
const FORMS = ["1601C", "2551Q", "2550Q", "1701", "2000"];

for (const colorScheme of ["light", "dark"] as const) {
  const name = (page: string) => `january-${page}-${WHEN}-wide-${colorScheme}`;
  const at = (entry: string, params: Record<string, unknown>) => open(entry, { width: 1280, height: 860, platform: "macos", colorScheme, host: { params } });
  const pages: [string, Record<string, unknown>, string][] = [
    ["1-list-only-2026", { taxYears: [2026] }, "id:calendar-list"],
    ["2-list-2026-and-2027", { taxYears: [2026, 2027] }, "id:calendar-list"],
    ["3-home-only-2026", { taxYears: [2026], start: "view=home" }, "id:home-tiles"],
  ];
  for (const [page, params, ready] of pages) {
    test(name(page), async () => {
      const app = await at("../CalendarDemo.tsx", { forms: FORMS, ...params });
      await app.waitFor(ready, { timeout: 60_000 });
      await app.wait(1200);
      await shoot(app, name(page));
      if (page.startsWith("3")) {
        await app.scroll("id:main-scroll", 900);
        await app.wait(600);
        await shoot(app, name("4-home-as-needed"));
      }
    }, 180_000);
  }

  test(name("5-new-return"), async () => {
    const app = await at("../CalendarDemo.tsx", { forms: FORMS, taxYears: [2026, 2027], start: "view=home" });
    await app.waitFor("id:sb-new", { timeout: 60_000 });
    await app.press("id:sb-new");
    await app.press("id:new-return-1601C");
    await app.press("id:new-return-period-trigger");
    await app.wait(1000);
    await shoot(app, name("5-new-return"));
  }, 180_000);

  test(name("6-new-tax-profile"), async () => {
    const app = await at("../TaxpayerDemo.tsx", { start: "view=new_taxpayer", demo: false });
    await app.waitFor("id:new-tp-card", { timeout: 60_000 });
    await app.press("id:new-tp-start-trigger");
    await app.press("text:Non-VAT professional");
    await app.waitFor("text:/^(Starts|Adds) 2027 with /", { timeout: 20_000 });
    await app.wait(1000);
    await shoot(app, name("6-new-tax-profile"));
  }, 180_000);
}
