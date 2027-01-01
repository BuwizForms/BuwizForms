// Who is offered this year: a taxpayer whose branch files an earlier year's forms and lacks this year.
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
  E1: { 2024: ["1601C"], 2025: ["2551Q"] },
  F0: { 2026: ["1601C"], 2028: ["1601C"] },
  G0: {},
};
const tp = (root: string, archived = false) =>
  ({ tin_root: root, name: root, archived, branches: Object.keys(years).filter((t) => t.startsWith(root)).map((tin) => ({ tin })) }) as unknown as Taxpayer;

test("the branches with an earlier year's forms and not this year, by taxpayer, until it is put away for the year", () => {
  const reads = {
    taxpayers: () => [tp("A"), tp("B"), tp("C"), tp("D", true), tp("E"), tp("F"), tp("G")],
    taxYears: (tin: string) => Object.keys(years[tin]!).map(Number),
    yearlyForms: (tin: string, year: number) => years[tin]![year] ?? [],
  };
  const offered = (year: number, putAway?: Record<string, number>) => missingYears(reads, year, putAway).map((m) => [m.taxpayer.tin_root, m.tins, m.from]);
  expect(offered(2027)).toEqual([["A", ["A0"], [2026]], ["B", ["B0"], [2025]], ["E", ["E0", "E1"], [2025, 2026]]]);
  expect(offered(2027, { A: 2027, B: 2026 }).map(([root]) => root)).toEqual(["B", "E"]);
});
