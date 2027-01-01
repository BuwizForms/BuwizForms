// January: the returns of the year before fall due now, so the List of this year holds them, the late ones too, whether or not the taxpayer has this
// tax year already. Days of January 2027; the host's dates are of the tax years asked for, so the real date does not matter.
import { expect, open, test } from "nsh/test";
import { isoDate } from "../../lib/dates";

const ENTRY = "../../CalendarDemo.tsx";
const SIZES = { computer: { width: 1440, height: 900, platform: "macos" }, tablet: { width: 1180, height: 820, platform: "ios" }, phone: { width: 390, height: 844, platform: "ios" } } as const;
const FORMS = ["1601C", "2551Q", "2550Q", "1701"];
const DUE = ["1601C · December 2026", "2551Q · Q4 2026", "2550Q · Q4 2026", "1701 · TY 2026"];

/** The List's row of 1601C of November 2026, due December 10. */
const NOVEMBER = "id:calendar-row-00012345300000-1601C-2026-11";

const january = (size: keyof typeof SIZES, day: number, params: Record<string, unknown>, month = 0) => {
  const now = new Date(2027, month, day, 12);
  return open(ENTRY, { ...SIZES[size], host: { params: { forms: FORMS, now: isoDate(now), ...params } }, clock: { time: now.getTime() } });
};

test("computer: with only tax year 2026, the List of January 2027 holds what is due of it", async () => {
  for (const day of [1, 10, 25]) {
    const app = await january("computer", day, { taxYears: [2026] });
    await app.waitFor(`text:${DUE[0]}`);
    for (const line of DUE) expect(app.texts()).toContain(line);
    // The whole of 2026 is still to file: twelve months, twice four quarters and the annual return. November's is late.
    expect(app.texts()).toContain("21 deadlines · 1 taxpayer · returns of 2026 still to file");
    expect(app.shows(`${NOVEMBER} >> text:${day + 21} days overdue`)).toBe(true);
    expect(app.shows("id:calendar-clear")).toBe(false);
  }
}, 90_000);

test("computer: with 2026 and 2027, both are there", async () => {
  for (const day of [1, 10, 25]) {
    const app = await january("computer", day, { taxYears: [2026, 2027] });
    await app.waitFor(`text:${DUE[0]}`);
    for (const line of [...DUE, "1601C · January 2027"]) expect(app.texts()).toContain(line);
    expect(app.texts().some((t) => t.endsWith("· 2027 returns and 21 of 2026 still to file"))).toBe(true);
  }
}, 90_000);

test("tablet and phone: Upcoming holds them, with and without tax year 2027", async () => {
  for (const size of ["tablet", "phone"] as const)
    for (const taxYears of [[2026], [2026, 2027]])
      for (const day of [1, 10, 25]) {
        const app = await january(size, day, { taxYears });
        await app.waitFor(`text:${DUE[0]}`);
        // The annual return is due in April: later than Upcoming reaches.
        for (const line of DUE.slice(0, 3)) expect(app.texts()).toContain(line);
      }
}, 90_000);

test("a filed return of the year before is not in this year's List; its own year keeps it", async () => {
  const app = await january("computer", 25, { taxYears: [2026], sent: "real" });
  await app.waitFor(`text:${DUE[3]}`);
  expect(app.texts()).not.toContain(DUE[0]);
  expect(app.texts()).toContain("18 deadlines · 1 taxpayer · returns of 2026 still to file");
  await app.press("id:calendar-year-prev");
  await app.waitFor(`text:${DUE[0]}`);
  expect(app.texts().some((t) => t.endsWith("· 2026 returns"))).toBe(true);
}, 90_000);

test("nothing left to file: the List says of which year, and has nothing to clear", async () => {
  const only = await january("computer", 25, { taxYears: [2026], sent: "all" });
  await only.waitFor("text:Nothing of 2026 is left to file.");
  expect(only.shows("id:missing-year-000123453-add")).toBe(true);
  expect(only.shows("id:calendar-clear")).toBe(false);
  const both = await january("computer", 25, { taxYears: [2026, 2027], forms: ["1601C"], sent: "all" });
  await both.waitFor("id:calendar-count");
  expect(both.texts().some((t) => t.endsWith("· 2027 returns"))).toBe(true);
}, 90_000);

test("Home of January 2027 holds them too, with and without tax year 2027", async () => {
  for (const taxYears of [[2026], [2026, 2027]])
    for (const day of [1, 10, 25]) {
      const app = await january("computer", day, { taxYears, start: "view=home" });
      await app.waitFor(`text:${DUE[1]}`);
      expect(app.texts()).toContain(DUE[2]);
      // December's return is due on the 15th: after that it is under Overdue.
      if (day > 15) await app.press("id:home-tile-overdue");
      await app.waitFor(`text:${DUE[0]}`);
    }
}, 90_000);

test("New return in January starts on last year's return, and opens it", async () => {
  for (const taxYears of [[2026], [2026, 2027]])
    for (const [code, label] of [["1601C", "December 2026"], ["2551Q", "Q4 2026"], ["1701", "TY 2026"]]) {
      const app = await january("computer", 10, { taxYears, start: "view=home" });
      await app.waitFor("id:sb-new");
      await app.press("id:sb-new");
      await app.press(`id:new-return-${code}`);
      await app.waitFor(`id:new-return-period >> text:${label}`);
      await app.press("id:new-return-open");
      await app.waitFor("id:form-page", { timeout: 20000 });
      // The return that opened is on the Recent list: "1601C Dec 2026 · Juana Santos".
      await app.waitUntil(() => app.texts().some((t) => t.startsWith(code!) && t.includes(label!.replace("December", "Dec")) && t.endsWith("Juana Santos")), { timeout: 20000 });
    }
}, 120_000);

test("New return offers a form of last year's list alone while its return is due, on last year's period", async () => {
  // 2551Q last year, VAT this year: the fourth quarter's 2551Q is due January 25.
  for (const day of [1, 10, 25, 26]) {
    const app = await january("computer", day, { taxYears: [2026, 2027], formsOf: { 2026: ["1601C", "2551Q"], 2027: ["1601C", "2550Q"] }, start: "view=home" });
    await app.waitFor("id:sb-new");
    await app.press("id:sb-new");
    await app.waitFor("id:new-return-2550Q");
    expect(app.shows("id:new-return-2551Q")).toBe(day < 26);
    if (day === 26) continue;
    await app.press("id:new-return-2551Q");
    await app.waitFor("id:new-return-period >> text:Q4 2026");
    await app.press("id:new-return-period-trigger");
    expect(app.texts()).not.toContain("Q1 2027");
    await app.press("id:new-return-period-opt-2026-4");
    await app.press("id:new-return-open");
    await app.waitFor("id:form-page", { timeout: 20000 });
    await app.waitUntil(() => app.texts().some((t) => t.startsWith("2551Q") && t.includes("Q4 2026") && t.endsWith("Juana Santos")), { timeout: 20000 });
  }
}, 120_000);

test("the year that is not added: a taxpayer whose latest year is older is offered it too, and Not now puts the row away", async () => {
  const app = await january("computer", 1, { taxYears: [2025], start: "view=home" });
  await app.waitFor("text:Juana Santos · with the forms of 2025");
  await app.press("id:missing-year-000123453-later");
  await app.waitFor("id:missing-year", { state: "gone" });
  const added = await january("computer", 1, { taxYears: [2025], start: "view=home" });
  await added.press("id:missing-year-000123453-add");
  await added.waitFor("text:2027 added with 4 forms from 2025.");
}, 90_000);

test("Home says this year is not added yet; one press adds it with last year's forms", async () => {
  for (const day of [1, 10, 25]) {
    const app = await january("computer", day, { taxYears: [2026], start: "view=home" });
    await app.waitFor("text:Tax year 2027 is not added yet");
    await app.press("id:missing-year-000123453-add");
    await app.waitFor("text:2027 added with 4 forms from 2026.");
    await app.waitFor("id:missing-year", { state: "gone" });
  }
  const both = await january("computer", 1, { taxYears: [2026, 2027], start: "view=home" });
  await both.waitFor("id:home-tiles");
  expect(both.shows("id:missing-year")).toBe(false);
}, 90_000);

test("the Calendar offers it while it has nothing of this year, on a computer and on a phone", async () => {
  const wide = await january("computer", 1, { taxYears: [2026] });
  await wide.waitFor("id:missing-year-000123453-add");
  await wide.press("id:missing-year-000123453-add");
  await wide.waitFor("text:1601C · January 2027");
  expect(wide.shows("id:missing-year")).toBe(false);
  const phone = await january("phone", 25, { taxYears: [2026], forms: ["1701"] });
  await phone.waitFor("text:Nothing to do in the next 60 days.");
  await phone.press("id:missing-year-000123453-add");
  await phone.waitFor("text:2027 added with 1 form from 2026.");
  expect(phone.shows("id:missing-year")).toBe(false);
}, 90_000);

test("Home keeps the as-needed forms of last year until this year is added", async () => {
  for (const [day, month] of [[1, 0], [10, 0], [25, 0], [16, 3]] as const) {
    const app = await january("computer", day, { taxYears: [2026], forms: ["1601C", "2000"], start: "view=home" }, month);
    await app.waitFor("id:as-needed-00012345300000-2000");
    await app.press("id:missing-year-000123453-add");
    await app.waitFor("id:missing-year", { state: "gone" });
    expect(app.count("id:as-needed-00012345300000-2000")).toBe(1);
  }
}, 90_000);

test("on a phone the row has its words whole and both buttons on the screen, also with the largest text", async () => {
  const row = "id:missing-year-000123453";
  const now = new Date(2027, 0, 1, 12);
  for (const textScale of [1, 3.12]) {
    const app = await open(ENTRY, {
      ...SIZES.phone, modules: { nsh: { fontScale: textScale } }, clock: { time: now.getTime() },
      host: { params: { forms: FORMS, taxYears: [2026], start: "view=home", now: isoDate(now), textScale } },
    });
    await app.waitFor(`${row}-add`);
    const [title, later, add] = ["-title", "-later", "-add"].map((part) => app.layout(`${row}${part}`)!);
    // One line at the usual size, and the buttons under it.
    if (textScale === 1) expect(title!.height).toBeLessThan(30);
    expect(title!.clipped).toBe(false);
    for (const box of [title!, later!, add!]) {
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(390);
    }
    expect(Math.min(later!.y, add!.y)).toBeGreaterThanOrEqual(title!.y + title!.height);
    // The largest text makes the row taller than what is left of the screen: the page scrolls to its buttons.
    if (textScale > 1) await app.scroll("id:main-scroll", 300);
    for (const part of ["-later", "-add"]) expect(app.layout(`${row}${part}`)!.clipped).toBe(false);
  }
}, 90_000);

test("a client's session is not offered a year", async () => {
  const app = await january("computer", 1, { taxYears: [2026], client: true });
  await app.waitFor(`text:${DUE[0]}`);
  await app.waitFor("id:missing-year", { state: "gone" });
}, 90_000);
