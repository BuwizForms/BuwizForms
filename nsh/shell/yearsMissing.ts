// The branches that have last year and not yet this one: nothing of this year shows for them until it is added. Home and the Calendar
// offer it in one press (MissingYear.tsx); nothing is added by itself.
import type { Taxpayer } from "../bir";

/** What `missingYears` reads (the store's reads). */
export interface YearReads {
  taxpayers(): readonly Taxpayer[];
  taxYears(tin: string): number[];
  yearlyForms(tin: string, year: number): string[];
}

/** A taxpayer with branches that file last year's forms and have no list for `year`. */
export interface MissingYear {
  taxpayer: Taxpayer;
  year: number;
  /** Those branches' TINs, in the taxpayer's order. */
  tins: string[];
}

export function missingYears(reads: YearReads, year: number): MissingYear[] {
  const out: MissingYear[] = [];
  for (const taxpayer of reads.taxpayers()) {
    if (taxpayer.archived) continue;
    const tins = taxpayer.branches
      .map((b) => b.tin)
      .filter((tin) => {
        const years = reads.taxYears(tin);
        return years.includes(year - 1) && !years.includes(year) && reads.yearlyForms(tin, year - 1).length > 0;
      });
    if (tins.length) out.push({ taxpayer, year, tins });
  }
  return out;
}
