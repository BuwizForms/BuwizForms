// The list of an owner's returns as pure rules, tested without a window (ownerReturnLines.test.ts).
import type { OwnerReturn } from "../../bir";
import { splitPeriod } from "../filings/elsewhere";
import { type CatalogLine, catalogFrequency, legacyPeriodLabel, legacyRank, parseLegacyPeriod } from "../filings/legacy";
import { unixShortDate } from "../filings/model";

export const OWNER_RETURNS_LINE = "The owner of this TIN lets you open and print these returns. Only the owner can change them.";
export const OWNER_VIEW_LINE = "This return is on its owner's account. You can open and print it. Only the owner can change it.";

export interface OwnerReturnLine {
  id: string;
  form: string;
  year: number;
  /** Month, quarter, or 0 for a year or a day. */
  period: number;
  /** "1701Q Q1 2026". */
  title: string;
  chip: { label: string; tone: "neutral" | "accent" | "success" };
  meta: string;
}

const CHIPS: Readonly<Record<OwnerReturn["state"], OwnerReturnLine["chip"]>> = {
  draft: { label: "Draft", tone: "neutral" },
  queued: { label: "Queued", tone: "accent" },
  filed: { label: "Filed", tone: "success" },
};

function periodNumber(text: string): number {
  const period = parseLegacyPeriod(text);
  return period === null || period.day !== null ? 0 : (period.quarter ?? period.month ?? 0);
}

/** The lines that hold every word of `search`, the newest period first. */
export function ownerReturnLines(returns: readonly OwnerReturn[], catalog: readonly CatalogLine[], search: string): OwnerReturnLine[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  return returns
    .map((one) => ({ one, ...splitPeriod(one.period) }))
    .sort((a, b) => legacyRank(b.period) - legacyRank(a.period) || a.one.form.localeCompare(b.one.form) || b.one.changed_at - a.one.changed_at)
    .map(({ one, period, extra }) => ({
      id: one.id,
      form: one.form,
      year: parseLegacyPeriod(period)?.year ?? 0,
      period: periodNumber(period),
      title: [one.form, legacyPeriodLabel(period, catalogFrequency(catalog, one.form)), extra].filter(Boolean).join(" "),
      chip: CHIPS[one.state],
      meta: `Changed ${unixShortDate(one.changed_at)}`,
    }))
    .filter((line) => words.every((word) => `${line.title} ${line.chip.label}`.toLowerCase().includes(word)));
}
