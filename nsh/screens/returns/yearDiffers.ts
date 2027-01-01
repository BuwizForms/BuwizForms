// A year's tax facts that are not the same on this device and on the account: how the question about them reads. Pure (yearDiffers.test.ts).
import type { YearDiffers } from "../../bir";
import { shownDate } from "../../lib/dates";
import { FACT_LABELS, type FactName, factValue } from "../../lib/facts";
import type { DiffersText } from "./differs";

/** "EOPT tier: Small". The rate without its year: the title names it. */
function said(fact: FactName, facts: YearDiffers["here"], year: number): string {
  const value = fact === "business_start_date" && facts.business_start_date ? shownDate(facts.business_start_date) : factValue(fact, facts, year);
  return `${FACT_LABELS[fact]}: ${value === null ? "not set" : value.replace(` for ${year}`, "")}`;
}

/** What the question says; `other` is null where a sent or queued return carries every one of them. The caller puts "this computer" for a device. */
export function yearDiffersText(d: YearDiffers): Omit<DiffersText, "other"> & { other: DiffersText["other"] | null } {
  const facts = d.facts as FactName[];
  const fixed = d.fixed as FactName[];
  const free = facts.filter((fact) => !fixed.includes(fact));
  const list = (of: FactName[], where: YearDiffers["here"]) => of.map((fact) => said(fact, where, d.year)).join(" · ");
  const kept = fixed.length ? ` ${fixed.map((fact) => FACT_LABELS[fact]).join(" and ")} stays as it is on this computer: a return you sent or queued carries it.` : "";
  return {
    line: `Changed on this computer and on another device: ${facts.map((fact) => FACT_LABELS[fact]).join(", ")}.`,
    title: `Which tax facts of ${d.year} do you keep?`,
    body: `They are then the same on all your devices. Your filed returns stay as they are.${kept}`,
    here: { label: "Keep the ones on this computer", hint: list(facts, d.here) },
    other: free.length ? { label: "Keep the ones from the other device", hint: list(free, d.other) } : null,
  };
}

/** The Settings card's line: the years of every taxpayer that wait, each named once; none while nothing waits. */
export function yearsWaitLine(years: readonly number[]): string | null {
  const each = [...new Set(years)].sort((a, b) => a - b);
  if (each.length === 0) return null;
  const list = each.length === 1 ? each[0] : `${each.slice(0, -1).join(", ")} and ${each[each.length - 1]}`;
  return `The tax facts of ${list} changed on two devices. Nothing was replaced. Choose which ones to keep in Filings.`;
}

/** The line in the Tax profile's facts of a year that waits for a choice. */
export const yearLine = (year: number): string => `The tax facts of ${year} are not the same on your other devices. Choose which ones to keep in Filings.`;
