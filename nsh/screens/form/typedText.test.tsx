// What a filer types stays in the box while the return writes: an answer that gives every box the value it has, and a mark that
// changes beside it. One key at a time, with a write after each. Over typedText.fixture.tsx.
import { expect, open, test } from "nsh/test";
import type { App } from "nsh/test";

const ENTRY = "./typedText.fixture.tsx";
const SIZES = [
  { name: "phone", options: { width: 390, height: 1400 } },
  { name: "desktop", options: { width: 1000, height: 1400, platform: "macos" as const } },
] as const;
const MONTH = "id:fp-month#period";

/** Types `text` one key at a time; after each key the return writes. The box's text after each. */
async function typeUnderWrites(app: App, target: string, text: string): Promise<string[]> {
  const seen: string[] = [];
  for (const key of text) {
    await app.type(target, key);
    await app.press("id:tt-answer");
    await app.press("id:tt-mark");
    seen.push(app.value(target) ?? "");
  }
  return seen;
}

for (const size of SIZES) {
  for (const [k, typed, shown] of [
    ["name", " Cruz", ["Juana ", "Juana C", "Juana Cr", "Juana Cru", "Juana Cruz"]],
    ["email", "a@b", ["a", "a@", "a@b"]],
    ["phone", "09 1", ["0", "09", "09 ", "09 1"]],
  ] as const) {
    test(`${size.name}: the ${k} box keeps each key while the return writes`, async () => {
      const app = await open(ENTRY, size.options);
      expect(await typeUnderWrites(app, `id:fp-${k}`, typed)).toEqual([...shown]);
    });
  }

  for (const [k, typed, shown] of [
    ["count", "35", ["3", "35"]],
    ["rate", "12.5", ["1", "12", "12.", "12.5"]],
    ["amount", "45.5", ["4", "45", "45.", "45.5"]],
    ["day", "0102", ["0", "01", "010", "0102"]],
  ] as const) {
    test(`${size.name}: an emptied ${k} box keeps each key while the return writes`, async () => {
      const app = await open(ENTRY, size.options);
      await app.clear(`id:fp-${k}`);
      await app.press("id:tt-answer");
      await app.press("id:tt-mark");
      expect(app.value(`id:fp-${k}`)).toBe("");
      expect(await typeUnderWrites(app, `id:fp-${k}`, typed)).toEqual([...shown]);
    });
  }

  test(`${size.name}: a TIN keeps its digits while the return writes`, async () => {
    const app = await open(ENTRY, size.options);
    const seen = await typeUnderWrites(app, "id:fp-tin", "000123453");
    expect(seen.map((t) => t.replace(/\D/g, "").length)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9]);
  });

  test(`${size.name}: the month beside a locked year keeps a text that is no month yet, and takes the month it becomes`, async () => {
    const app = await open(ENTRY, size.options);
    expect(app.value(MONTH)).toBe("3");
    await app.clear(MONTH);
    await app.press("id:tt-answer");
    expect(app.value(MONTH)).toBe("");
    expect(app.texts()).toContain("Month: 03");
    expect(await typeUnderWrites(app, MONTH, "05")).toEqual(["0", "05"]);
    expect(app.texts()).toContain("Month: 05");
  });

  test(`${size.name}: the month beside a locked year follows a month picked elsewhere, also while it has the keys`, async () => {
    const app = await open(ENTRY, size.options);
    await app.press("id:tt-july");
    expect(app.value(MONTH)).toBe("7");
    await app.type(MONTH, "3");
    expect(app.value(MONTH)).toBe("73");
    await app.clear(MONTH);
    await app.type(MONTH, "1");
    expect(app.texts()).toContain("Month: 01");
    await app.press("id:tt-july");
    expect(app.value(MONTH)).toBe("7");
  });

  test(`${size.name}: leaving the month beside a locked year shows the month the return holds`, async () => {
    const app = await open(ENTRY, size.options);
    for (const typed of ["", "0", "13"]) {
      await app.clear(MONTH);
      if (typed) await app.type(MONTH, typed);
      await app.type("id:fp-name", "x");
      await app.waitUntil(() => !app.texts().includes("Month left: 0"));
      const held = app.texts().find((t) => t.startsWith("Month: "))!;
      expect(app.value(MONTH)).toBe(String(Number(held.slice(7))));
    }
  });
}
