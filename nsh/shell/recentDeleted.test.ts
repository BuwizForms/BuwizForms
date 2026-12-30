// A return that another device deleted leaves Recent as soon as the lists no longer have it; one that was opened and never saved stays,
// and the deleted one, opened again, is listed again. Plain test (no window): the host's list_returns is faked, first-run setup off.
import { untracked } from "nsh";
import { expect, test } from "nsh/test";
import { bir, type ReturnRow } from "../bir";
import { createDemoTaxpayer, DEMO } from "../bir/testing";
import { app, boot } from "./app";
import { store } from "./store";

const row = (period: number): ReturnRow => ({
  id: 9200 + period, tin: DEMO.tin, tin_root: "000123453", branch_code: "00000", branch_name: "Head office", taxpayer_name: "Juana Santos", branch_count: 1,
  form_code: "1601C", taxable_year: 2026, period, period_label: "", status: "Draft", updated_at: "2026-11-14 09:30:00", return_key: null, submitted_via_relay: false, confirmation_owner_only: false, send: null, account_confirmation: null,
});
let saved: ReturnRow[] = [row(1), row(2)];
(bir as unknown as Record<string, unknown>).list_returns = (which: string) => (which === "saved" ? saved : []);

const listed = () => untracked(() => app.listedRecent()).map((r) => r.period);
const openReturn = (period: number) => app.openReturn({ tin: DEMO.tin, code: "1601C", year: 2026, period });
async function until(condition: () => boolean): Promise<void> {
  const end = Date.now() + 15_000;
  while (!condition()) {
    if (Date.now() > end) throw new Error("never happened");
    await new Promise<void>((done) => setTimeout(done, 5));
  }
}

test("a return deleted on another device leaves Recent; opened again, it is there again", async () => {
  await boot(undefined, { firstRun: false });
  const juana = createDemoTaxpayer();
  store.bump();
  app.selectTaxpayer(juana.tin_root, { quiet: true });
  for (const period of [1, 2, 3]) openReturn(period); // the third is never saved
  await until(() => app.recent().filter((r) => r.stored).length === 2);
  expect(listed()).toEqual([3, 2, 1]);

  saved = [row(1)];
  store.forget("returns:saved"); // the account brought news: the list is read again
  expect(listed()).toEqual([3, 1]);

  openReturn(2);
  expect(listed()).toEqual([2, 3, 1]);
  saved = [row(1), row(2)];
  store.forget("returns:saved");
  app.bumpRecent({ tin: DEMO.tin, code: "1601C", year: 2026, period: 2, returnKey: null });
  expect(listed()).toEqual([2, 3, 1]);
});
