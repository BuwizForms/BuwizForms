// "Filed on another device" on Filings, on a desktop and a phone, against the fixture's answers (FilingsDemo.tsx, `elsewhere: "rows"`). The
// host's own answer is tested in Rust.
import { expect, open, test } from "nsh/test";

const ENTRY = "../../FilingsDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };
const WITH = { host: { params: { elsewhere: "rows" } } };
const TITLES = ["1601C Oct 2026", "1601C Jul 2026", "1701Q Q2 2026"];
const titles = (texts: string[]) => texts.filter((text) => TITLES.includes(text));

for (const [name, size] of [["desktop", WIDE], ["phone", {}]] as const) {
  test(`${name}: what other devices filed is listed, and a send that broke off can be marked as not arrived`, async () => {
    const app = await open(ENTRY, { ...size, ...WITH });
    await app.waitFor("id:filings-elsewhere", { timeout: 20000 });
    expect(titles(app.texts())).toEqual(TITLES);
    expect(app.shows("id:elsewhere-f-1-clear")).toBe(true);
    expect(app.shows("id:elsewhere-f-2-clear")).toBe(false);
    expect(app.texts()).toContain("By the TIN's owner, Aug 12, 2026");

    expect(app.shows("id:elsewhere-f-2-file")).toBe(false);
    await app.press("id:elsewhere-f-3-file");
    await app.waitFor("text:14 Total Amount of Compensation");
    expect(app.texts()).toContain("1601C Jul 2026, as the BIR has it");
    await app.press("label:Close");

    await app.press("id:elsewhere-f-1-clear");
    await app.waitFor("id:elsewhere-ask-yes");
    await app.press("id:elsewhere-ask-cancel");
    expect(titles(app.texts())).toEqual(TITLES);
    await app.press("id:elsewhere-f-1-clear");
    await app.waitFor("id:elsewhere-ask-yes");
    await app.press("id:elsewhere-ask-yes");
    await app.waitFor("text:Marked as not arrived. You can file the return again.");
    expect(titles(app.texts())).toEqual(TITLES.slice(1));
  });
}

test("nothing is drawn when Buwiz has nothing on record", async () => {
  const app = await open(ENTRY, WIDE);
  await app.waitFor("id:filings-board", { timeout: 20000 });
  expect(app.shows("id:filings-elsewhere")).toBe(false);
});

test("the card and the page of a return that another account filed say so", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { opens: true, forYou: true } } });
  await app.waitFor("text:Filed for you by another account", { timeout: 30000 });
  await app.press("id:return-4");
  await app.waitFor("id:fp-filed-for-you", { timeout: 30000 });
  expect(app.texts().some((text) => text.includes("does not hold the payment details, who signed and the tax agent"))).toBe(true);
}, 90000);
