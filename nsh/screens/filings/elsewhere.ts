// The group "Filed on another device" on Filings, as pure rules: what Buwiz has on record of a TIN that this device did not send
// (bir.list_account_filings) turned into the lines a person reads. No signals and no host calls, so every rule is tested without a window
// (elsewhere.test.ts).
import type { AccountFiling } from "../../bir";
import { unixShortDate } from "./model";
import { type CatalogLine, catalogFrequency, legacyPeriodLabel, legacyRank } from "./legacy";

/** One filing and the branch it was filed for ("" for the head office). */
export interface ElsewhereEntry {
  row: AccountFiling;
  branch: string;
}

/** A line of the group. */
export interface ElsewhereLine {
  id: string;
  /** "1701Q Q1 2026". */
  title: string;
  amended: boolean;
  chip: { label: string; tone: "neutral" | "warning" | "success" };
  /** Who sent it and when: "By the TIN's owner, Mar 3, 2026". */
  meta: string;
  /** What the person can do about it, or "". */
  note: string;
  /** The boxes of the file that was sent can be shown. */
  file: boolean;
  /** The person may say that it never arrived. */
  canClear: boolean;
  branch: string;
}

/** The kind of tax (0619F) or the title number (1606, 1706) a file name adds to the period, taken off it. */
export function splitPeriod(text: string): { period: string; extra: string } {
  const kind = /^(\d{6})(WB|WF)$/.exec(text);
  if (kind) return { period: kind[1], extra: kind[2] };
  const title = /^(\d{8})_(.+)$/.exec(text);
  return title ? { period: title[1], extra: title[2] } : { period: text, extra: "" };
}

const CHIPS: Readonly<Record<AccountFiling["state"], ElsewhereLine["chip"]>> = {
  confirmed: { label: "Confirmed", tone: "success" },
  filed: { label: "Submitted", tone: "neutral" },
  being_filed: { label: "Being filed", tone: "neutral" },
  maybe_filed: { label: "May have been filed", tone: "warning" },
  unknown: { label: "Check with the BIR", tone: "warning" },
};

const NOTES: Readonly<Partial<Record<AccountFiling["state"], string>>> = {
  maybe_filed: "This send broke off, so the BIR may have it. Look for the BIR's confirmation email first.",
  unknown: "Buwiz has news of this return that this version of the app cannot read.",
};

const DOES_NOT_MATCH = "The return that account sent you does not match what the BIR received, so only the BIR's copy is shown.";

const WHO: Readonly<Record<AccountFiling["by"], string>> = {
  you: "From your account",
  owner: "By the TIN's owner",
  another_account: "By another account",
};

/** The group's lines, newest period first; of one period in the order the host gave (the newest change first). */
export function elsewhereLines(entries: readonly ElsewhereEntry[], catalog: readonly CatalogLine[]): ElsewhereLine[] {
  return entries
    .map((entry, at) => ({ entry, at, ...splitPeriod(entry.row.period) }))
    .sort((a, b) => legacyRank(b.period) - legacyRank(a.period) || a.at - b.at)
    .map(({ entry: { row, branch }, period, extra }) => ({
      id: row.id,
      title: [row.form, legacyPeriodLabel(period, catalogFrequency(catalog, row.form)), extra].filter(Boolean).join(" "),
      amended: row.amended === true,
      chip: CHIPS[row.state] ?? CHIPS.unknown,
      meta: row.filed_at === null ? WHO[row.by] : `${WHO[row.by]}, ${unixShortDate(row.filed_at)}`,
      note: row.file ? DOES_NOT_MATCH : (NOTES[row.state] ?? ""),
      file: row.file,
      canClear: row.state === "maybe_filed" && row.by === "you",
      branch,
    }));
}
