// The year before a new tax profile's first one, through the real door (scratch database): which forms it gets.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { store } from "../../shell";
import { startFromChoice, startYearBefore } from "./actions";

const person = (root: string, name: string) =>
  bir.create_taxpayer({ tin_root: root, name, taxpayer_type: "Individual", head_office: { rdo_code: "050", registered_address: "Makati City", zip_code: "1226" } }).branches[0].tin;
const forms = (tin: string, year: number) => [...bir.yearly_forms(tin, year)].sort();

test("a copy takes the source's own forms of the year before, else this year's forms, never an empty year", () => {
  const source = person("000-111-233", "Sample Person");
  bir.add_tax_year(source, 2027, false);
  bir.set_yearly_forms(source, 2027, ["1701Q", "2551Q"]);

  const without = person("000-111-258", "Sample Copy");
  startFromChoice("copy", without, 2027, { from: source, label: "Same as Sample Person" });
  expect(bir.list_tax_years(without)).toEqual([2027]);
  startYearBefore("copy", without, 2026, { from: source });
  store.bump();
  expect([...bir.list_tax_years(without)].sort()).toEqual([2026, 2027]);
  expect(forms(without, 2026)).toEqual(["1701Q", "2551Q"]);

  bir.add_tax_year(source, 2026, false);
  bir.set_yearly_forms(source, 2026, ["1601C", "1701Q"]);
  store.bump();
  const withLast = person("000-111-266", "Sample Second Copy");
  startFromChoice("copy", withLast, 2027, { from: source, label: "Same as Sample Person" });
  startYearBefore("copy", withLast, 2026, { from: source });
  expect(forms(withLast, 2026)).toEqual(["1601C", "1701Q"]);
  expect(forms(withLast, 2027)).toEqual(["1701Q", "2551Q"]);
});
