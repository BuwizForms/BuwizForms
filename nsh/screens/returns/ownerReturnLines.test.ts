import { expect, test } from "nsh/test";
import type { OwnerReturn } from "../../bir";
import { ownerReturnLines } from "./ownerReturnLines";

const CATALOG = [{ code: "1701Q", frequency: "Quarterly" }, { code: "1601C", frequency: "Monthly" }, { code: "1701", frequency: "Annual" }];
const one = (id: string, form: string, period: string, state: OwnerReturn["state"] = "filed"): OwnerReturn => ({ id, form, period, state, changed_at: 1786500000 });
const LIST = [one("a", "1701Q", "2026Q1"), one("b", "1601C", "072026", "draft"), one("c", "1701", "2025"), one("d", "1701Q", "122026Q2", "queued")];
const titles = (search: string) => ownerReturnLines(LIST, CATALOG, search).map((line) => line.title);

test("the newest period comes first, named as Filings names it", () => {
  expect(titles("")).toEqual(["1601C Jul 2026", "1701Q Q2 2026", "1701Q Q1 2026", "1701 TY 2025"]);
  expect(ownerReturnLines(LIST, CATALOG, "").map((line) => line.year)).toEqual([2026, 2026, 2026, 2025]);
});

test("a search holds every word, the state too", () => {
  expect(titles("1701q q1")).toEqual(["1701Q Q1 2026"]);
  expect(titles("draft")).toEqual(["1601C Jul 2026"]);
  expect(titles("2550")).toEqual([]);
});
