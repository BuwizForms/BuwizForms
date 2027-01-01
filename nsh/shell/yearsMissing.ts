// The branches that have an earlier year and not yet this one: nothing of this year shows for them until it is added. Home and the
// Calendar offer it in one press (MissingYear.tsx); nothing is added by itself.
import type { Taxpayer } from "../bir";

/** What `missingYears` reads (the store's reads). */
export interface YearReads {
  taxpayers(): readonly Taxpayer[];
  taxYears(tin: string): number[];
  yearlyForms(tin: string, year: number): string[];
}

/** A taxpayer with branches that file an earlier year's forms and have no list for `year`. */
export interface MissingYear {
  taxpayer: Taxpayer;
  year: number;
  /** Those branches' TINs, in the taxpayer's order. */
  tins: string[];
  /** The years their forms come from, each branch's latest one, oldest first. */
  from: number[];
}

/** `putAway`: the taxpayers that said "Not now", with the year they said it of. */
export function missingYears(reads: YearReads, year: number, putAway: Readonly<Record<string, number>> = {}): MissingYear[] {
  const out: MissingYear[] = [];
  for (const taxpayer of reads.taxpayers()) {
    if (taxpayer.archived || putAway[taxpayer.tin_root] === year) continue;
    const tins: string[] = [];
    const from = new Set<number>();
    for (const { tin } of taxpayer.branches) {
      // The host copies the forms of the branch's latest year.
      const latest = Math.max(0, ...reads.taxYears(tin));
      if (latest === 0 || latest >= year || reads.yearlyForms(tin, latest).length === 0) continue;
      tins.push(tin);
      from.add(latest);
    }
    if (tins.length) out.push({ taxpayer, year, tins, from: [...from].sort((a, b) => a - b) });
  }
  return out;
}
