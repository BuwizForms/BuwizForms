// Who is offered this year: a taxpayer whose branch files last year's forms and lacks this year.
import { expect, test } from "nsh/test";
import type { Taxpayer } from "../bir";
import { missingYears } from "./yearsMissing";

const years: Record<string, Record<number, string[]>> = {
  A0: { 2026: ["1601C"] },
  A1: { 2026: ["1601C"], 2027: [] },
  B0: { 2025: ["1601C"] },
  C0: { 2026: [] },
  D0: { 2026: ["1601C"] },
  E0: { 2026: ["1601C"] },
  E1: { 2026: ["2551Q"] },
};
const tp = (root: string, archived = false) =>
  ({ tin_root: root, name: root, archived, branches: Object.keys(years).filter((t) => t.startsWith(root)).map((tin) => ({ tin })) }) as unknown as Taxpayer;

test("the branches with last year's forms and not this year, by taxpayer", () => {
  const found = missingYears(
    {
      taxpayers: () => [tp("A"), tp("B"), tp("C"), tp("D", true), tp("E")],
      taxYears: (tin) => Object.keys(years[tin]!).map(Number),
      yearlyForms: (tin, year) => years[tin]![year] ?? [],
    },
    2027,
  );
  expect(found.map((m) => [m.taxpayer.tin_root, m.year, m.tins])).toEqual([["A", 2027, ["A0"]], ["E", 2027, ["E0", "E1"]]]);
});
