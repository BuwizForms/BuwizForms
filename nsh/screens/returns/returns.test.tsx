// The returns the account keeps, at phone and at desktop size: the question at Home, the card in Settings, "Delete this return" on the form
// page. The account is the fixture's (SettingsDemo.tsx, param "returns"); the return is deleted by the real host in a scratch database.
import { type App, expect, open, test } from "nsh/test";
import { calls, ENTRY, expectTexts, openSettings, SIZES, state } from "../settings/testing";
import { FACTS_LINES, FACTS_TITLE, NOT_OFFERED, QUESTION_TITLE, questionLines } from "./online";

const start = (size: object, params: Record<string, unknown>): Promise<App> => open(ENTRY, { ...size, host: { params: { readout: true, noise: true, solo: true, ...params } } });

/** To the foot of the form page: its rows are measured as they come, so the page grows on the way. */
async function toFoot(app: App): Promise<void> {
  for (let i = 0; i < 8; i++) await app.scroll("id:form-scroll", 1500).catch(() => {});
  await app.wait(300);
}

for (const { name, size } of SIZES) {
  test(`${name}: Home asks once, and "Not now" shows Home`, async () => {
    const app = await start(size, { returns: "ask" });
    await app.waitFor("id:returns-question", { timeout: 30_000 });
    expectTexts(app, [QUESTION_TITLE, ...questionLines(NOT_OFFERED), "Yes, keep them", "Not now"]);
    expect(app.shows("id:frame")).toBe(false);
    await app.press("id:returns-question-not-now");
    await app.waitFor("id:frame", { timeout: 15_000 });
    expect(app.shows("id:returns-question")).toBe(false);
    expect(calls(app)).toContain("returns_online_not_now");
    expect(calls(app).some((call) => call.startsWith("keep_returns_online"))).toBe(false);
  }, 60_000);

  test(`${name}: Yes turns it on`, async () => {
    const app = await start(size, { returns: "ask" });
    await app.waitFor("id:returns-question", { timeout: 30_000 });
    await app.press("id:returns-question-yes");
    await app.waitFor("id:frame", { timeout: 15_000 });
    expect(calls(app)).toContain("keep_returns_online true false");
  }, 60_000);

  test(`${name}: where the account can keep each year's tax facts, the question names them and Yes is for both`, async () => {
    const app = await start(size, { returns: "ask", facts: "no" });
    await app.waitFor("id:returns-question", { timeout: 30_000 });
    expectTexts(app, [QUESTION_TITLE, ...questionLines({ ...NOT_OFFERED, facts_offered: true })]);
    await app.press("id:returns-question-yes");
    await app.waitFor("id:frame", { timeout: 15_000 });
    expect(calls(app)).toContain("keep_returns_online true false true");
  }, 60_000);

  test(`${name}: an account that keeps its returns is asked once for the tax facts alone`, async () => {
    const app = await start(size, { returns: "on", facts: "no" });
    await app.waitFor("id:returns-question", { timeout: 30_000 });
    expectTexts(app, [FACTS_TITLE, ...FACTS_LINES, "Yes, keep them", "Not now"]);
    await app.press("id:returns-question-not-now");
    await app.waitFor("id:frame", { timeout: 15_000 });
    expect(calls(app)).toContain("returns_online_not_now");
    expect(calls(app).some((call) => call.startsWith("keep_returns_online"))).toBe(false);
  }, 60_000);

  test(`${name}: Settings turns each year's tax facts on and off by themselves`, async () => {
    const app = await openSettings(size, { solo: true, returns: "on", facts: "yes" }, "account");
    await app.waitFor("id:settings-years-switch", { timeout: 15_000 });
    await app.press("id:settings-years-switch");
    await app.waitUntil(() => calls(app).includes("keep_returns_online true false false"), { timeout: 5_000 });
    await app.waitUntil(() => app.texts().some((line) => line.startsWith("Off. Each device asks")), { timeout: 5_000 });
    await app.press("id:settings-years-switch");
    await app.waitUntil(() => calls(app).includes("keep_returns_online true false true"), { timeout: 5_000 });
    await app.press("id:settings-returns-switch");
    await app.waitFor("id:settings-returns-stop-facts", { timeout: 5_000 });
  }, 60_000);

  test(`${name}: Settings says that a year's tax facts wait for a choice, and where`, async () => {
    const app = await openSettings(size, { solo: true, returns: "on", facts: "differ" }, "account");
    await app.waitFor("id:settings-returns-waiting", { timeout: 15_000 });
    expect(app.texts()).toContain("The tax facts of 2026 changed on two devices. Nothing was replaced. Choose which ones to keep in Filings.");
  }, 60_000);

  test(`${name}: Settings says how many are kept and what waits, and stopping asks first`, async () => {
    const app = await openSettings(size, { solo: true, returns: "waits" }, "account");
    await app.waitFor("id:settings-returns", { timeout: 15_000 });
    const texts = app.texts().join("\n");
    expect(texts).toContain("12 returns on this");
    expect(texts).toContain("1 return changed on two devices.");
    expect(texts).toContain("2 returns wait until their TIN is verified");
    await app.press("id:settings-returns-switch");
    await app.waitFor("id:settings-returns-stop-leave", { timeout: 5_000 });
    expect(calls(app).some((call) => call.startsWith("keep_returns_online"))).toBe(false);
    await app.press("id:settings-returns-stop-leave");
    await app.waitUntil(() => calls(app).includes("keep_returns_online false false"), { timeout: 5_000 });
    await app.waitUntil(() => app.texts().includes("Off. 12 returns still on your account, without new changes."), { timeout: 5_000 });
    await app.press("id:settings-returns-left-delete");
    await app.waitFor("id:settings-returns-delete-yes", { timeout: 5_000 });
    await app.press("id:settings-returns-delete-yes");
    await app.waitUntil(() => calls(app).includes("keep_returns_online false true"), { timeout: 5_000 });
    await app.waitUntil(() => app.texts().some((line) => line.startsWith("Off. Your returns are only on")), { timeout: 5_000 });
    expect(app.shows("id:settings-returns-left")).toBe(false);
  }, 60_000);

  test(`${name}: an account that cannot turn it on is not asked, and can delete what is left there`, async () => {
    const home = await start(size, { returns: "closed" });
    await home.waitFor("id:frame", { timeout: 30_000 });
    expect(home.shows("id:returns-question")).toBe(false);
    const app = await openSettings(size, { solo: true, returns: "closed" }, "account");
    await app.waitFor("id:settings-returns-switch", { timeout: 15_000 });
    expectTexts(app, ["Off. 12 returns still on your account, without new changes."]);
    expect(String(await app.press("id:settings-returns-switch").then(() => "pressed", (e) => e))).toContain("is disabled");
    await app.press("id:settings-returns-left-delete");
    await app.waitFor("id:settings-returns-delete-yes", { timeout: 5_000 });
    await app.press("id:settings-returns-delete-yes");
    await app.waitUntil(() => calls(app).includes("keep_returns_online false true"), { timeout: 5_000 });
    expect(calls(app).some((call) => call.startsWith("keep_returns_online true"))).toBe(false);
  }, 90_000);

  test(`${name}: a saved return is deleted after a question that names it`, async () => {
    const app = await start(size, { returns: "on", saved: true });
    await app.waitFor("id:fp-delete", { timeout: 30_000 });
    await toFoot(app);
    await app.press("id:fp-delete");
    await app.waitFor("id:fp-delete-yes", { timeout: 5_000 });
    const year = new Date().getFullYear() - 1;
    expectTexts(app, [`2551Q · Q1 ${year} is deleted on all your devices. This cannot be undone.`]);
    await app.waitUntil(() => state(app).includes("saved=1"), { timeout: 5_000 });
    await app.press("id:fp-delete-yes");
    await app.waitUntil(() => state(app).includes("view=filings"), { timeout: 15_000 });
    expectTexts(app, ["Return deleted."]);
    await app.waitUntil(() => !app.texts().some((line) => line.includes("Delete on all my devices")), { timeout: 5_000 });
    // The page that went saved nothing on its way out: two more counts of the database.
    await app.wait(300);
    expect(state(app)).toContain("saved=0");
  }, 90_000);
}

test("nothing of it shows where the account's server does not offer it", async () => {
  const home = await start({}, {});
  await home.waitFor("id:frame", { timeout: 30_000 });
  expect(home.shows("id:returns-question")).toBe(false);
  const settings = await openSettings({}, { solo: true }, "account");
  await settings.waitFor("id:settings-security", { timeout: 15_000 });
  expect(settings.shows("id:settings-returns")).toBe(false);
  const form = await start({}, { saved: true });
  await form.waitFor("id:fp-pager-clearance", { timeout: 30_000 });
  expect(form.shows("id:fp-delete")).toBe(false);
}, 120_000);

test("an account that cannot be reached says so, and the question stays", async () => {
  const app = await openSettings({}, { solo: true, returns: "fail" }, "account");
  await app.waitFor("id:settings-returns-switch", { timeout: 15_000 });
  await app.press("id:settings-returns-switch");
  await app.waitFor("id:settings-returns-stop-leave", { timeout: 5_000 });
  await app.press("id:settings-returns-stop-leave");
  await app.waitFor("id:settings-returns-failed", { timeout: 5_000 });
  expectTexts(app, ["Buwiz is busy or could not be reached. Try again in a minute."]);
}, 60_000);
