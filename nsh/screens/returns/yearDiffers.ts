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
  const names = fixed.map((fact) => FACT_LABELS[fact]).join(" and ");
  const kept = fixed.length ? ` ${names} ${fixed.length === 1 ? "stays as it is" : "stay as they are"} on this computer: a return you sent or queued carries ${fixed.length === 1 ? "it" : "them"}.` : "";
  return {
    line: `Changed on this computer and on another device: ${facts.map((fact) => FACT_LABELS[fact]).join(", ")}.`,
    title: free.length ? `Which tax facts of ${d.year} do you keep?` : `Keep the tax facts of ${d.year} on this computer?`,
    body: `They are then the same on all your devices. Your filed returns stay as they are.${kept}`,
    here: { label: "Keep the ones on this computer", hint: list(facts, d.here) },
    other: free.length ? { label: "Keep the ones from the other device", hint: list(free, d.other) } : null,
  };
}

/** "2024, 2025 and 2026": each year named once, in their order; "" of none. */
function yearList(years: readonly number[]): string {
  const each = [...new Set(years)].sort((a, b) => a - b);
  return each.length < 2 ? each.join("") : `${each.slice(0, -1).join(", ")} and ${each[each.length - 1]}`;
}

/** Home's row: how many returns, and the tax facts of which years, wait for the person; none while nothing waits. */
export function choicesTitle(returns: number, years: readonly number[]): string | null {
  const some = returns === 1 ? "1 return" : `${returns} returns`;
  const facts = `tax facts of ${yearList(years)}`;
  if (years.length === 0) return returns === 0 ? null : `${some} ${returns === 1 ? "waits" : "wait"} for your choice`;
  return returns === 0 ? `The ${facts} wait for your choice` : `${some} and the ${facts} wait for your choice`;
}

/** The Settings card's line: the years of every taxpayer that wait; none while nothing waits. */
export function yearsWaitLine(years: readonly number[]): string | null {
  if (years.length === 0) return null;
  return `The tax facts of ${yearList(years)} changed on two devices. Nothing was replaced. Choose which ones to keep in Filings.`;
}

/** The line in the Tax profile's facts of a year that waits for a choice. */
export const yearLine = (year: number): string => `The tax facts of ${year} are not the same on your other devices. Choose which ones to keep in Filings.`;
