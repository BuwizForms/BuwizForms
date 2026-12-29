// What the owner of a shared TIN shows, at phone and at desktop size: found from the tax profile, listed, and opened on the form page with
// nothing to change. The account is the fixture's (TaxpayerDemo.tsx, param "ownerReturns").
import { type App, expect, open, test } from "nsh/test";
import { SIZES } from "../settings/testing";
import { OWNER_RETURNS_LINE, OWNER_VIEW_LINE } from "./ownerReturnLines";

const show = (size: object, params: Record<string, unknown>): Promise<App> =>
  open("../../TaxpayerDemo.tsx", { ...size, host: { params: { tins: "share_view", start: "view=owner_returns", ...params } } });
const titles = (app: App): string[] => app.texts().filter((line) => /^(2551Q|1601C|1701) /.test(line));

for (const { name, size } of SIZES) {
  test(`${name}: the returns are listed, and one opens to be read and printed only`, async () => {
    const app = await show(size, { ownerReturns: "some" });
    await app.waitFor("id:owner-return-o-1", { timeout: 30_000 });
    expect(app.texts()).toContain(OWNER_RETURNS_LINE);
    expect(titles(app)).toEqual(["2551Q Q3 2026", "1601C Jul 2026", "2551Q Q2 2026", "1701 TY 2025"]);
    expect(app.shows("id:owner-returns-search")).toBe(false);
    await app.press("id:owner-return-o-1");
    await app.waitFor("id:fp-owner-view", { timeout: 30_000 });
    expect(app.texts()).toContain(OWNER_VIEW_LINE);
    expect(app.shows("id:fp-status >> text:Paid · read-only")).toBe(true);
    const changes = ["fp-check", "fp-queue", "fp-cancel-queue", "fp-save", "fp-paid", "fp-filed-original"];
    expect(changes.filter((id) => app.shows(`id:${id}`))).toEqual([]);
    expect(app.shows("id:fp-print")).toBe(true);
  }, 90_000);

  test(`${name}: a draft of the owner says that it is one, and nothing in it can be changed`, async () => {
    const app = await show(size, { ownerReturns: "some" });
    await app.waitFor("id:owner-return-o-2", { timeout: 30_000 });
    await app.press("id:owner-return-o-2");
    await app.waitFor("id:fp-owner-draft", { timeout: 30_000 });
    // Nothing is asked of the reader.
    expect(app.texts().filter((text) => /to do|attention|^Fix/.test(text))).toEqual([]);
    expect(["fp-check", "fp-queue", "fp-delete"].filter((id) => app.shows(`id:${id}`))).toEqual([]);
  }, 90_000);

  test(`${name}: a long list is shown in parts and can be searched`, async () => {
    const app = await show(size, { ownerReturns: "many" });
    await app.waitFor("id:owner-returns-search", { timeout: 30_000 });
    expect(titles(app).length).toBe(50);
    await app.press("id:owner-returns-more");
    await app.waitUntil(() => titles(app).length === 74, { timeout: 5_000 });
    await app.type("id:owner-returns-search", "2551q q3");
    await app.waitUntil(() => titles(app).length === 1, { timeout: 5_000 });
  }, 90_000);

  test(`${name}: once the owner took it back nothing is listed, and it can be read again`, async () => {
    const app = await show(size, { ownerReturns: "retry" });
    await app.waitFor("id:owner-returns-failed", { timeout: 30_000 });
    expect(titles(app)).toEqual([]);
    await app.press("id:owner-returns-retry");
    await app.waitFor("id:owner-return-o-1", { timeout: 5_000 });
    expect(app.shows("id:owner-returns-failed")).toBe(false);
  }, 60_000);

  test(`${name}: the tax profile leads to it only while the owner shows returns`, async () => {
    const without = await show(size, { start: "view=profile" });
    await without.waitFor("id:tp-sec-inbox", { timeout: 30_000 });
    expect(without.shows("id:tp-owner-returns")).toBe(false);
    const app = await show(size, { start: "view=profile", ownerReturns: "none" });
    await app.waitFor("id:tp-owner-returns-open", { timeout: 30_000 });
    await app.press("id:tp-owner-returns-open");
    await app.waitFor("id:owner-returns-empty", { timeout: 15_000 });
  }, 90_000);
}
