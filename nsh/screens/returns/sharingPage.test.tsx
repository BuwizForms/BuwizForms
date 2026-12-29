// The sharing page at phone and at desktop size: opened from the taxpayer's page, what each account may view is chosen and saved, and
// nothing can be chosen while returns are not kept online. The account is the fixture's (TaxpayerDemo.tsx, param "sharing").
import { type App, expect, open, test } from "nsh/test";
import { SIZES } from "../settings/testing";
import { NOT_KEPT_LINE } from "./sharingWords";

const show = (size: object, params: Record<string, unknown>): Promise<App> =>
  open("../../TaxpayerDemo.tsx", { ...size, host: { params: { tins: "activated", start: "view=sharing", ...params } } });
const saves = (app: App): string[] => app.texts().filter((line) => line.startsWith("tins show ")).map((line) => line.slice(10).trim());

for (const { name, size } of SIZES) {
  test(`${name}: the owner chooses forms, everything or nothing for each account`, async () => {
    const app = await show(size, { sharing: "kept" });
    await app.waitFor("id:sharing-share-1", { timeout: 30_000 });
    const texts = app.texts();
    expect(texts).toContain("books@firm.example.com");
    expect(texts).toContain("1701Q, 2551Q");
    expect(texts.some((line) => line.startsWith("Can file for you"))).toBe(true);
    await app.press("id:sharing-share-1-change");
    await app.waitFor("id:sharing-form-1601C", { timeout: 5_000 });
    const headings = app.texts().filter((line) => line === "Your forms this year" || line === "Other forms");
    expect(headings).toEqual(["Your forms this year", "Other forms"]);
    await app.press("id:sharing-form-1601C");
    await app.press("id:sharing-form-1701Q");
    await app.press("id:sharing-forms-save");
    await app.waitUntil(() => app.texts().includes("1601C, 2551Q"), { timeout: 5_000 });
    expect(saves(app)).toEqual(["share-1 forms 2551Q,1601C"]);
    await app.press("id:sharing-share-2-view >> label:Everything");
    await app.waitUntil(() => saves(app).length === 2, { timeout: 5_000 });
    expect(saves(app)[1]).toBe("share-2 all");
  }, 60_000);

  test(`${name}: a taxpayer without forms this year has one list of forms`, async () => {
    const app = await show(size, { sharing: "kept", years: false });
    await app.waitFor("id:sharing-share-1", { timeout: 30_000 });
    await app.press("id:sharing-share-1-change");
    await app.waitFor("id:sharing-form-1601C", { timeout: 5_000 });
    expect(app.texts()).toContain("Forms");
    expect(app.texts()).not.toContain("Your forms this year");
  }, 60_000);

  test(`${name}: choosing forms saves nothing before Save, and never an empty list`, async () => {
    const app = await show(size, { sharing: "kept" });
    await app.waitFor("id:sharing-share-2", { timeout: 30_000 });
    await app.press("id:sharing-share-2-view >> label:Chosen forms");
    await app.waitFor("id:sharing-forms-save", { timeout: 5_000 });
    await app.press("id:sharing-forms-save").catch(() => {});
    expect(saves(app)).toEqual([]);
    expect(app.shows("id:sharing-forms-save")).toBe(true);
  }, 60_000);

  test(`${name}: while returns are not on the account there is nothing to choose`, async () => {
    const app = await show(size, { sharing: "off" });
    await app.waitFor("id:sharing-not-kept", { timeout: 30_000 });
    await app.waitFor("id:sharing-share-1", { timeout: 5_000 });
    expect(app.texts()).toContain(NOT_KEPT_LINE);
    expect(app.shows("id:sharing-share-1-view")).toBe(false);
    await app.press("id:sharing-settings");
    await app.waitFor("id:settings-returns", { timeout: 15_000 });
  }, 60_000);

  test(`${name}: a save that fails says so and shows what the account still has`, async () => {
    const app = await show(size, { sharing: "fail" });
    await app.waitFor("id:sharing-share-1", { timeout: 30_000 });
    await app.press("id:sharing-share-1-view >> label:Everything");
    await app.waitFor("id:sharing-failed", { timeout: 5_000 });
    expect(app.texts()).toContain("1701Q, 2551Q");
  }, 60_000);

  test(`${name}: the way there is on the taxpayer's page, only for a TIN of one's own that is verified`, async () => {
    const own = await show(size, { sharing: "nobody", start: "view=profile" });
    await own.waitFor("id:tp-sharing-open", { timeout: 30_000 });
    await own.press("id:tp-sharing-open");
    await own.waitFor("id:sharing-nobody", { timeout: 15_000 });
    for (const params of [{ sharing: "kept", tins: "share_full" }, { sharing: "kept", tins: "pending" }, {}]) {
      const other = await show(size, { start: "view=profile", ...params });
      await other.waitFor("id:tp-profile-tab", { timeout: 30_000 });
      await other.wait(500);
      expect(other.shows("id:tp-sharing")).toBe(false);
    }
  }, 120_000);

  test(`${name}: without a server that offers it the page does not open`, async () => {
    const app = await show(size, {});
    await app.waitFor("id:frame", { timeout: 30_000 });
    await app.wait(500);
    expect(app.shows("id:sharing")).toBe(false);
  }, 60_000);
}
