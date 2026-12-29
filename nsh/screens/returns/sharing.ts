// What an account that a TIN is shared with may view of its returns: the words, and the order of the forms. Pure, so the tests read them.
import type { ReturnsView, TinShare } from "../../bir";

export const SHARING_LINE = "They can open and print the returns you choose, drafts too, and cannot change them.";
export const NOT_KEPT_LINE = "Your returns are not on your account, so nobody else can view them. Turn that on in Settings, under Account.";

export const VIEWS: readonly { value: ReturnsView; label: string }[] = [
  { value: "none", label: "Nothing" },
  { value: "forms", label: "Chosen forms" },
  { value: "all", label: "Everything" },
];

/** What the share allows besides viewing. */
export const roleLine = (share: TinShare): string => (share.role === "file" ? "Can file for you" : "Cannot file for you");

/** The form codes to choose from: the ones this taxpayer files first, each group by code. */
export function formsInOrder(all: readonly string[], files: readonly string[]): string[] {
  const mine = new Set(files);
  return [...all].sort((a, b) => Number(mine.has(b)) - Number(mine.has(a)) || (a < b ? -1 : a > b ? 1 : 0));
}

/** `chosen` with `code` put in or taken out. */
export const toggled = (chosen: readonly string[], code: string): string[] =>
  chosen.includes(code) ? chosen.filter((c) => c !== code) : [...chosen, code];
