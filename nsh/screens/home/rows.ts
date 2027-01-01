// Home's row helpers, pure (no UI): how a row names its owner, its list key and its status chip.
import type { AsNeededForm, AsNeededReturn, DeadlineRow } from "../../bir";
import { DRY_RUN_WORD, isOpenDeadline } from "../../lib/statusWord";

/**
 * The chip kind of a return's status: Draft, Queued, filed (Submitted, Confirmed, Paid) or not started. A chip passes the shown word
 * (`statusWord`), so a simulated send's "Test send: not filed" is its own chip; what a filed return offers reads the stored status.
 */
export function statusKind(status: string): "draft" | "queued" | "dry_run" | "filed" | "not_started" {
  if (status === DRY_RUN_WORD) return "dry_run";
  if (status === "Draft") return "draft";
  if (status === "Queued") return "queued";
  if (status === "Submitted" || status === "Confirmed" || status === "Paid") return "filed";
  return "not_started";
}

/** Who a row belongs to: the taxpayer, plus the branch when it has several. */
export function whoLine(row: { branch_count: number; taxpayer_name: string; branch_name: string }): string {
  return row.branch_count > 1 ? `${row.taxpayer_name} · ${row.branch_name}` : row.taxpayer_name;
}

/**
 * A deadline row's id (also its list key). An as-needed row is keyed by its saved return as well: for the 2200 family a month
 * holds one return, but other as-needed forms can hold several that share a year and period, and the return keeps them apart.
 */
export function deadlineKey(d: Pick<DeadlineRow, "tin" | "form_code" | "taxable_year" | "period" | "frequency" | "draft_id">): string {
  return `due-${d.tin}-${d.form_code}-${d.taxable_year}-${d.period}${d.frequency === "As needed" ? `-${d.draft_id}` : ""}`;
}

/** A row of the as-needed list: a form's own row, or one of its returns that holds no trigger date yet. */
export interface AsNeededEntry {
  key: string;
  form: AsNeededForm;
  undated: AsNeededReturn | null;
}

/**
 * Home's "As needed" list: this year's forms, each with its returns that hold no date yet, this year's and last year's still to file.
 * Of last year's forms that are not on this year's list, one stays while it has such a return, and all of them stay for a branch that
 * does not have this year (`hasThisYear`).
 */
export function asNeededEntries(now: readonly AsNeededForm[], before: readonly AsNeededForm[], hasThisYear: (tin: string) => boolean): AsNeededEntry[] {
  const id = (f: AsNeededForm) => `as-needed-${f.tin}-${f.form_code}`;
  const returnsOf = (f: AsNeededForm, list: AsNeededReturn[]): AsNeededEntry[] => list.map((r) => ({ key: `${id(f)}-${r.draft_id}`, form: f, undated: r }));
  const open = (f: AsNeededForm) => f.undated.filter((r) => isOpenDeadline(r));
  const earlier = new Map(before.map((f) => [id(f), f]));
  const out: AsNeededEntry[] = [];
  for (const form of now) {
    out.push({ key: id(form), form, undated: null }, ...returnsOf(form, form.undated));
    const old = earlier.get(id(form));
    if (old) out.push(...returnsOf(old, open(old)));
    earlier.delete(id(form));
  }
  for (const old of earlier.values()) {
    if (!hasThisYear(old.tin) || open(old).length) out.push({ key: id(old), form: old, undated: null }, ...returnsOf(old, open(old)));
  }
  return out;
}
