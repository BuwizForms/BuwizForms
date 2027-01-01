// Home's row for the returns and the years that wait for a choice, at phone and at desktop size. What waits is the fixture's
// (FilingsDemo.tsx, params "differs" and "years"); the choice is made in Filings (screens/filings/paid.test.tsx).
import { type App, expect, open, test } from "nsh/test";

const SIZES = [
  { name: "phone", size: { width: 390, height: 844 } },
  { name: "desktop", size: { width: 1440, height: 900, platform: "macos" as const } },
] as const;
const home = async (size: object, params: Record<string, unknown>): Promise<App> => {
  const app = await open("../../FilingsDemo.tsx", { ...size, host: { params: { start: "view=home", ...params } } });
  await app.waitFor("id:home-dashboard", { timeout: 30_000 });
  return app;
};

for (const { name, size } of SIZES) {
  test(`${name}: Home says what waits for a choice and opens Filings, until it is made`, async () => {
    const app = await home(size, { differs: true, years: true });
    await app.waitFor("id:home-choices", { timeout: 5_000 });
    expect(app.texts()).toContain("2 returns and the tax facts of 2026 wait for your choice");
    await app.press("id:home-choices-open");
    await app.waitFor("id:filings-differs", { timeout: 10_000 });
    for (const id of ["changed", "two", "00012345300000-2026"]) {
      await app.press(`id:differs-${id}-choose`);
      await app.waitFor("id:differs-ask-here", { timeout: 5_000 });
      await app.press("id:differs-ask-here");
      await app.waitUntil(() => !app.shows(`id:differs-${id}`), { timeout: 5_000 });
    }
    await app.press(name === "desktop" ? "id:tb-back" : "id:tab-home");
    await app.waitFor("id:home-dashboard", { timeout: 10_000 });
    expect(app.shows("id:home-choices")).toBe(false);
  }, 90_000);

  test(`${name}: a year alone is named, and a taxpayer client is told nothing`, async () => {
    const app = await home(size, { years: true });
    await app.waitFor("id:home-choices", { timeout: 5_000 });
    expect(app.texts()).toContain("The tax facts of 2026 wait for your choice");
    const client = await home(size, { differs: true, years: true, taxpayerScope: "000123453" });
    await client.waitUntil(() => !client.shows("id:home-choices"), { timeout: 5_000 });
    const none = await home(size, {});
    expect(none.shows("id:home-choices")).toBe(false);
  }, 120_000);
}
