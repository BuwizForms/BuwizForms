// What marks a taxpayer whose TIN another account shares with this one: two words on its row and in the title bar, and a line on its
// pages that says what the owner allows. The person whose profile it is sees none of it when they sign in on this device.
import { View } from "nsh";
import type { TinStatusRow } from "../../bir";
import { app } from "../../shell/app";
import { Banner, Chip, Text } from "../../ui";
import { tinRow, tinsList } from "./tins";

export const SHARED = "Shared with you";

const ALLOWS: Partial<Record<TinStatusRow["share"], string>> = {
  view: "You can prepare and print its returns, but not send them.",
  full: "You can prepare, print and send its returns.",
  held: "You can file for it, but sending is not available right now. Try again later.",
};

/** Whether the taxpayer is another account's, shared with this one: a TIN with a verified row of one's own is not. */
export function isShared(tinRoot: string | undefined): boolean {
  if (!tinRoot || app.isClientSession()) return false;
  const rows = (tinsList()?.rows ?? []).filter((row) => row.tin_root === tinRoot);
  return rows.some((row) => row.shared) && !rows.some((row) => !row.shared && row.server_status === "approved");
}

/** What the owner allows for the branch, or null when it is not shared. */
export function sharedWords(tinRoot: string | undefined, branch: string | undefined): string | null {
  if (!tinRoot || !branch || app.isClientSession()) return null;
  const row = tinRow(tinRoot, branch);
  const allows = row?.shared ? ALLOWS[row.share] : undefined;
  return allows ? `Shared with you by its owner. ${allows}` : null;
}

export function SharedChip(props: { tinRoot: string; testID?: string }) {
  return (
    <If when={isShared(props.tinRoot)}>
      <Chip testID={props.testID} label={SHARED} tone="accent" />
    </If>
  );
}

/** The line at the top of a shared taxpayer's page. From the list the app keeps: it asks for nothing itself. */
export function SharedLine(props: { tinRoot?: string; branch?: string }) {
  const words = () => sharedWords(props.tinRoot, props.branch);
  return (
    <If when={words()}>
      <Banner testID="shared-line">
        <Text variant="meta" class="min-w-0 flex-1">{words()}</Text>
      </Banner>
    </If>
  );
}
