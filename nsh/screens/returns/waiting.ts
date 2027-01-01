// What waits for the person's choice, as Filings lists it: Home counts the same.
import type { ReturnDiffers, ReturnRow, YearDiffers } from "../../bir";
import { store } from "../../shell";
import { asksPerson } from "./differs";

/** The returns that wait, each with its row among `rows` (the saved and the filed ones). */
export function returnsToChoose(rows: readonly ReturnRow[]): { d: ReturnDiffers; row: ReturnRow }[] {
  return store.returnsThatDiffer().filter(asksPerson).flatMap((d) => {
    const row = rows.find((r) => r.id === d.draft_id);
    return row ? [{ d, row }] : [];
  });
}

/** The years whose tax facts wait, with the taxpayer and branch they are of. */
export function yearsToChoose(): { d: YearDiffers; who: string }[] {
  return store.yearsThatDiffer().flatMap((d) => {
    const taxpayer = store.taxpayers().find((t) => t.tin_root === d.tin.slice(0, 9));
    const branch = taxpayer?.branches.find((b) => b.code === d.tin.slice(9));
    if (!taxpayer || !branch) return [];
    return [{ d, who: taxpayer.branches.length > 1 ? `${taxpayer.name} · ${branch.name}` : taxpayer.name }];
  });
}
