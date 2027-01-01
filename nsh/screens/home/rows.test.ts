// Home's row helpers: the chip kind of a status, who a row belongs to, a deadline row's key.
import { expect, test } from "nsh/test";
import { statusWord } from "../../lib/statusWord";
import type { AsNeededForm } from "../../bir";
import { asNeededEntries, deadlineKey, statusKind, whoLine } from "./rows";

test("a status becomes the chip kind the row shows", () => {
  expect(statusKind("Draft")).toBe("draft");
  expect(statusKind("Queued")).toBe("queued");
  for (const filed of ["Submitted", "Confirmed", "Paid"]) expect(statusKind(filed)).toBe("filed");
  expect(statusKind("Not started")).toBe("not_started");
  // A chip passes the shown word (statusWord): a simulated send's "Test send: not filed" is its own chip.
  expect(statusKind(statusWord({ status: "Submitted", submitted_dry_run: true }))).toBe("dry_run");
  expect(statusKind(statusWord({ status: "Submitted", submitted_dry_run: false }))).toBe("filed");
  expect(statusKind("anything else")).toBe("not_started");
});

test("a row names the branch only when the taxpayer has several", () => {
  expect(whoLine({ branch_count: 1, taxpayer_name: "Juana Santos", branch_name: "Head office" })).toBe("Juana Santos");
  expect(whoLine({ branch_count: 2, taxpayer_name: "Juana Santos", branch_name: "Cebu branch" })).toBe("Juana Santos · Cebu branch");
});

test("an as-needed deadline is keyed by its saved return, so two in one period stay two rows", () => {
  const monthly = { tin: "00012345300000", form_code: "1601C", taxable_year: 2026, period: 3, frequency: "Monthly" as const, draft_id: 7 };
  expect(deadlineKey(monthly)).toBe("due-00012345300000-1601C-2026-3");
  const asNeeded = { ...monthly, form_code: "2200M", frequency: "As needed" as const };
  expect(deadlineKey(asNeeded)).toBe("due-00012345300000-2200M-2026-3-7");
  expect(deadlineKey({ ...asNeeded, draft_id: 8 })).not.toBe(deadlineKey(asNeeded));
});

test("the as-needed list: this year's forms, last year's returns still to file, and last year's forms until this year is there", () => {
  const ret = (draft_id: number, status = "Draft", submitted_dry_run = false) => ({ draft_id, period: 1, return_key: null, status, submitted_dry_run, updated_at: "2026-12-01 08:00:00" });
  const form = (form_code: string, taxable_year: number, undated: AsNeededForm["undated"] = []): AsNeededForm => ({
    tin: "00012345300000", tin_root: "000123453", branch_code: "00000", branch_name: "Head office", taxpayer_name: "Juana Santos", branch_count: 1,
    form_code, form_name: "A form", taxable_year, trigger: null, due_rule: "Upon the transaction", undated,
  });
  const shown = (now: AsNeededForm[], before: AsNeededForm[], has: boolean) =>
    asNeededEntries(now, before, () => has).map((e) => `${e.form.form_code} ${e.form.taxable_year}${e.undated ? ` #${e.undated.draft_id}` : ""}`);
  const before = [form("2000", 2026, [ret(1), ret(2, "Submitted"), ret(3, "Submitted", true)]), form("1706", 2026)];
  expect(shown([], before, false)).toEqual(["2000 2026", "2000 2026 #1", "2000 2026 #3", "1706 2026"]);
  expect(shown([form("2000", 2027, [ret(4)])], before, true)).toEqual(["2000 2027", "2000 2027 #4", "2000 2026 #1", "2000 2026 #3"]);
  expect(shown([form("1706", 2027)], before, true)).toEqual(["1706 2027", "2000 2026", "2000 2026 #1", "2000 2026 #3"]);
});
