// "Mark as paid" on a confirmed return's card and page, and the group of returns that wait for a choice, at desktop and at phone size. The
// mark is the real host's, in a scratch database; the account's other versions are the fixture's (FilingsDemo.tsx, param "differs").
import { type App, expect, open, test } from "nsh/test";

const ENTRY = "../../FilingsDemo.tsx";
const SIZES = [
  { name: "desktop", size: { width: 1440, height: 900, platform: "macos" as const } },
  { name: "phone", size: { width: 390, height: 844 } },
] as const;
const start = (size: object, params: Record<string, unknown> = {}): Promise<App> => open(ENTRY, { ...size, host: { params } });
/** The seeded returns that are confirmed and paid; the rest are drafts, queued or sent. */
const [CONFIRMED, PAID, OTHERS] = [4, 5, [1, 2, 3, 6, 7]];

for (const { name, size } of SIZES) {
  test(`${name}: only a confirmed return has Mark as paid; marked, it says Paid and can be unmarked`, async () => {
    const app = await start(size);
    await app.waitFor(`id:return-${CONFIRMED}-paid`, { timeout: 30_000 });
    for (const id of OTHERS) expect(app.shows(`id:return-${id}-paid`)).toBe(false);
    expect(app.shows(`id:return-${CONFIRMED}-paid >> text:Mark as paid`)).toBe(true);
    expect(app.shows(`id:return-${PAID}-paid >> text:Mark as unpaid`)).toBe(true);
    await app.press(`id:return-${CONFIRMED}-paid`);
    await app.waitFor(`id:return-${CONFIRMED}-paid >> text:Mark as unpaid`, { timeout: 10_000 });
    expect(app.shows(`id:return-${CONFIRMED}-status >> text:Paid`)).toBe(true);
    // The press marks; it does not open the return under it.
    expect(app.shows("id:filings")).toBe(true);
    await app.press(`id:return-${CONFIRMED}-paid`);
    await app.waitFor(`id:return-${CONFIRMED}-paid >> text:Mark as paid`, { timeout: 10_000 });
  }, 90_000);

  test(`${name}: the page of a confirmed return has the button, and no way to send it again`, async () => {
    const app = await start(size, { opens: true });
    await app.waitFor(`id:return-${CONFIRMED}-paid`, { timeout: 30_000 });
    await app.press(`id:return-${CONFIRMED}`);
    await app.waitFor("id:fp-paid", { timeout: 30_000 });
    const sendButtons = () => ["fp-check", "fp-queue", "fp-cancel-queue"].filter((id) => app.shows(`id:${id}`));
    expect(sendButtons()).toEqual([]);
    expect(app.shows("id:fp-status >> text:Confirmed · read-only")).toBe(true);
    await app.press("id:fp-paid");
    await app.waitFor("id:fp-status >> text:Paid · read-only", { timeout: 10_000 });
    expect(app.shows("id:fp-paid >> text:Mark as unpaid")).toBe(true);
    // The buttons stay inside the page's head: what follows it is not drawn over them.
    const [head, button] = [app.layout("id:fp-header")!, app.layout("id:fp-paid")!];
    expect(button.y + button.height).toBeLessThanOrEqual(head.y + head.height + 0.5);
    expect(sendButtons()).toEqual([]);
    await app.press("id:fp-paid");
    await app.waitFor("id:fp-status >> text:Confirmed · read-only", { timeout: 10_000 });
  }, 90_000);

  test(`${name}: a return changed on two devices asks which one to keep`, async () => {
    const app = await start(size, { differs: true });
    await app.waitFor("id:filings-differs", { timeout: 30_000 });
    expect(app.shows("id:filings-differs-count >> text:2")).toBe(true);
    await app.press("id:differs-changed-choose");
    await app.waitFor("id:differs-ask-here", { timeout: 5_000 });
    const texts = app.texts();
    expect(texts).toContain("Which version of 2551Q Q3 2026 do you keep?");
    expect(texts.some((line) => line.startsWith("Filed · changed") && line.endsWith("₱1,750.50"))).toBe(true);
    await app.press("id:differs-ask-cancel");
    await app.waitUntil(() => !app.texts().includes("Which version of 2551Q Q3 2026 do you keep?"), { timeout: 5_000 });
    expect(app.shows("id:differs-changed")).toBe(true);
    await app.press("id:differs-changed-choose");
    await app.waitFor("id:differs-ask-other", { timeout: 5_000 });
    await app.press("id:differs-ask-other");
    await app.waitUntil(() => !app.shows("id:differs-changed"), { timeout: 5_000 });
    expect(app.shows("id:differs-two")).toBe(true);
  }, 90_000);

  test(`${name}: tax facts of a year changed on two devices ask which ones to keep`, async () => {
    const app = await start(size, { years: true });
    await app.waitFor("id:filings-differs", { timeout: 30_000 });
    const id = "differs-00012345300000-2026-choose";
    await app.press(`id:${id}`);
    await app.waitFor("id:differs-ask-other", { timeout: 5_000 });
    expect(app.texts()).toContain("Which tax facts of 2026 do you keep?");
    expect(app.texts()).toContain("Income-tax rate: Graduated rates · EOPT tier: Small");
    await app.press("id:differs-ask-other");
    await app.waitUntil(() => !app.shows("id:filings-differs"), { timeout: 5_000 });
    const kept = await start(size, { years: "kept" });
    await kept.waitFor("id:filings-differs", { timeout: 30_000 });
    await kept.press(`id:${id}`);
    await kept.waitFor("id:differs-ask-here", { timeout: 5_000 });
    expect(kept.shows("id:differs-ask-other")).toBe(false);
  }, 90_000);
}

test("the form page says that there is a choice, and a taxpayer client marks nothing", async () => {
  const app = await start(SIZES[0].size, { differs: true });
  await app.waitFor("id:return-1", { timeout: 30_000 });
  await app.press("id:return-1");
  await app.waitFor("id:fp-differs", { timeout: 30_000 });
  const client = await start(SIZES[0].size, { differs: true, taxpayerScope: "000123453" });
  await client.waitFor(`id:return-${CONFIRMED}`, { timeout: 30_000 });
  expect(client.shows(`id:return-${CONFIRMED}-paid`)).toBe(false);
  expect(client.shows("id:filings-differs")).toBe(false);
}, 90_000);
