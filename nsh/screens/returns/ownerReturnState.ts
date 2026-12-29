// What the owner of a shared TIN shows to this account, as last read. It is kept in memory alone, under the row's id, which belongs to one
// account: nothing of it is saved on this device.
import { signal } from "nsh";
import type { OwnerReturn, TinStatusRow } from "../../bir";
import { bir } from "../../bir";
import { errorText } from "../../lib/errors";
import { app } from "../../shell/app";
import { tinRow } from "../taxpayer/tins";

const lists = signal<Record<string, OwnerReturn[]>>({});
const failures = signal<Record<string, string>>({});

/** The open TIN's row when its owner shows returns to this account; else null. */
export function ownerReturnsRow(): (TinStatusRow & { profile_id: string }) | null {
  const taxpayer = app.taxpayer();
  const branch = app.branch();
  const row = taxpayer && branch ? tinRow(taxpayer.tin_root, branch.code) : null;
  return row?.profile_id && row.shared?.shows_returns ? { ...row, profile_id: row.profile_id } : null;
}

export const ownerReturnsOf = (profileId: string): OwnerReturn[] | null => lists()[profileId] ?? null;
export const ownerReturnsError = (profileId: string): string => failures()[profileId] ?? "";

/** Reads the list. When that fails, what was read before is not shown: the owner may have taken it back. */
export async function loadOwnerReturns(profileId: string): Promise<void> {
  failures.set({ ...failures(), [profileId]: "" });
  const { [profileId]: _, ...others } = lists();
  try {
    lists.set({ ...lists(), [profileId]: await bir.owner_returns(profileId) });
  } catch (error) {
    lists.set(others);
    failures.set({ ...failures(), [profileId]: errorText(error) });
  }
}
