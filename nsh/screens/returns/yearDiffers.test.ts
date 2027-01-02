import { expect, test } from "nsh/test";
import type { YearDiffers } from "../../bir";
import { choicesTitle, yearDiffersText, yearLine, yearsWaitLine } from "./yearDiffers";

const d: YearDiffers = {
  tin: "00012345300000", year: 2026, version: 4, facts: ["income_tax_election", "eopt_tier"], fixed: [],
  here: { income_tax_election: "EightPercent", eopt_tier: "Micro" }, other: { income_tax_election: "GraduatedUnspecified" },
};

test("both answers name every tax fact that differs, and one that is not set", () => {
  const text = yearDiffersText(d);
  expect(text.title).toBe("Which tax facts of 2026 do you keep?");
  expect(text.line).toContain("Income-tax rate, EOPT tier.");
  expect(text.here.hint).toBe("Income-tax rate: 8% · EOPT tier: Micro");
  expect(text.other?.hint).toBe("Income-tax rate: Graduated rates · EOPT tier: not set");
  expect(yearLine(2026)).toContain("2026");
});

test("what a sent or queued return carries is not offered from the other device", () => {
  const text = yearDiffersText({ ...d, fixed: ["income_tax_election"] });
  expect(text.body).toContain("Income-tax rate stays as it is on this computer");
  expect(text.other?.hint).toBe("EOPT tier: not set");
  expect(text.title).toBe("Which tax facts of 2026 do you keep?");
});

test("with one answer left, the question asks for that one", () => {
  const one = yearDiffersText({ ...d, facts: ["income_tax_election"], fixed: ["income_tax_election"] });
  expect(one.other).toBe(null);
  expect(one.title).toBe("Keep the tax facts of 2026 on this computer?");
  const two = yearDiffersText({ ...d, fixed: ["income_tax_election", "eopt_tier"] });
  expect(two.other).toBe(null);
  expect(two.body).toContain("Income-tax rate and EOPT tier stay as they are on this computer: a return you sent or queued carries them.");
});

test("the years that wait are named once each, in their order", () => {
  expect(yearsWaitLine([])).toBe(null);
  expect(yearsWaitLine([2026])).toContain("The tax facts of 2026 changed on two devices.");
  expect(yearsWaitLine([2026, 2024, 2026, 2025])).toContain("The tax facts of 2024, 2025 and 2026 changed");
});

test("Home says what waits for a choice, and nothing while nothing does", () => {
  expect(choicesTitle(0, [])).toBe(null);
  expect(choicesTitle(1, [])).toBe("1 return waits for your choice");
  expect(choicesTitle(3, [])).toBe("3 returns wait for your choice");
  expect(choicesTitle(0, [2026, 2025, 2026])).toBe("The tax facts of 2025 and 2026 wait for your choice");
  expect(choicesTitle(1, [2026])).toBe("1 return and the tax facts of 2026 wait for your choice");
});

test("a start date and a yes or no read in words", () => {
  const text = yearDiffersText({ ...d, facts: ["business_start_date", "is_government_withholding_entity"], here: { business_start_date: "2020-02-03", is_government_withholding_entity: false }, other: {} });
  expect(text.here.hint).toBe("Business start date: February 3, 2020 · Government withholding entity: No");
});
