// The accounts that the open TIN is shared with, as last read. Asked when the sharing page opens and changed by what the owner chooses;
// without a connection the last list stays on screen and nothing is saved.
import { signal } from "nsh";
import type { ReturnsView, TinShare, TinStatusRow } from "../../bir";
import { bir } from "../../bir";
import { errorText } from "../../lib/errors";
import { app } from "../../shell/app";
import { store } from "../../shell/store";
import { tinRow } from "../taxpayer/tins";

interface Shares {
  shares: TinShare[];
  forms: string[];
}

/** By the row's id, which belongs to one account: another account never reads them. */
const lists = signal<Record<string, Shares>>({});
const failures = signal<Record<string, string>>({});
/** The share that is being saved. */
const saving = signal<string | null>(null);

/** The open TIN's row when it is the person's own and verified, and the account can keep its returns; else null. */
export function sharingRow(): (TinStatusRow & { profile_id: string }) | null {
  const taxpayer = app.taxpayer();
  const branch = app.branch();
  if (!store.returnsOnline().offered || !taxpayer || !branch) return null;
  const row = tinRow(taxpayer.tin_root, branch.code);
  return row?.profile_id && row.server_status === "approved" && !row.shared && !row.test_only ? { ...row, profile_id: row.profile_id } : null;
}

export const sharesOf = (profileId: string): Shares | null => lists()[profileId] ?? null;
export const sharesError = (profileId: string): string => failures()[profileId] ?? "";
export const sharesSaving = (): string | null => saving();

const setFailure = (profileId: string, text: string) => failures.set({ ...failures(), [profileId]: text });

export async function loadShares(profileId: string): Promise<void> {
  try {
    const read = await bir.tin_shares(profileId);
    lists.set({ ...lists(), [profileId]: read });
    setFailure(profileId, "");
  } catch (error) {
    setFailure(profileId, errorText(error));
  }
}

/** Saves the owner's choice. The page shows what the account answered, never what was only asked. */
export async function saveView(profileId: string, share: TinShare, view: ReturnsView, forms: string[]): Promise<void> {
  if (saving()) return;
  saving.set(share.id);
  try {
    await bir.show_returns(profileId, share.id, view, forms);
    await loadShares(profileId);
  } catch (error) {
    const why = errorText(error);
    await loadShares(profileId);
    setFailure(profileId, why);
  }
  saving.set(null);
}
