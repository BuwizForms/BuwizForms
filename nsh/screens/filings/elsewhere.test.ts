// The lines of "Filed on another device" (elsewhere.ts).
import { expect, test } from "nsh/test";
import type { AccountFiling } from "../../bir";
import { elsewhereLines, splitPeriod } from "./elsewhere";

const row = (id: string, form: string, period: string, extra: Partial<AccountFiling> = {}): AccountFiling => ({
  id, form, form_name: "", period, amended: false, state: "filed", by: "you", filed_at: null, file: false, ...extra,
});
const CATALOG = [
  { code: "1701Q", frequency: "Quarterly" },
  { code: "1701", frequency: "Annual" },
  { code: "0619F", frequency: "Monthly" },
  { code: "1706", frequency: "OpenEnded" },
];
const lines = (...rows: AccountFiling[]) => elsewhereLines(rows.map((r) => ({ row: r, branch: "" })), CATALOG);

test("a return is named by its form and period, newest period first", () => {
  const titles = lines(
    row("a", "1701", "122025"), row("b", "1701Q", "2026Q1"), row("c", "0619F", "062026WB"), row("d", "1706", "09302026_T123"), row("e", "1701Q", "odd"),
  ).map((l) => l.title);
  expect(titles).toEqual(["1706 Sep 30, 2026 T123", "0619F Jun 2026 WB", "1701Q Q1 2026", "1701 TY 2025", "1701Q odd"]);
  expect(splitPeriod("2026Q1")).toEqual({ period: "2026Q1", extra: "" });
});

test("only the account that sent a return that broke off may say that it never arrived", () => {
  const [mine, owners, sent] = lines(
    row("a", "1701Q", "2026Q3", { state: "maybe_filed" }),
    row("b", "1701Q", "2026Q2", { state: "maybe_filed", by: "owner" }),
    row("c", "1701Q", "2026Q1", { state: "confirmed", amended: true }),
  );
  expect([mine.canClear, owners.canClear, sent.canClear]).toEqual([true, false, false]);
  expect(mine.chip.label).toBe("May have been filed");
  expect([sent.chip.label, sent.note, sent.amended]).toEqual(["Confirmed", "", true]);
  expect(owners.meta).toBe("By the TIN's owner");
});

test("a state this app does not know is never shown as filed or not filed", () => {
  const [line] = lines(row("a", "1701Q", "2026Q1", { state: "looked_at" as AccountFiling["state"] }));
  expect(line.chip.label).toBe("Check with the BIR");
  expect(line.canClear).toBe(false);
});

test("a return whose boxes are not what the BIR has says so and shows the BIR's copy", () => {
  const [line] = lines(row("a", "1701Q", "2026Q1", { by: "another_account", file: true }));
  expect(line.file).toBe(true);
  expect(line.note).toContain("does not match");
});
