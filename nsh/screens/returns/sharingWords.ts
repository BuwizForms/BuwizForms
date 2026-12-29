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

/** The form codes to choose from, each group by code: the ones this taxpayer files this year first, when there are any. */
export function formGroups(all: readonly string[], files: readonly string[]): { title: string; codes: string[] }[] {
  const codes = [...all].sort();
  const mine = codes.filter((code) => files.includes(code));
  if (mine.length === 0) return [{ title: "Forms", codes }];
  return [
    { title: "Your forms this year", codes: mine },
    { title: "Other forms", codes: codes.filter((code) => !files.includes(code)) },
  ].filter((group) => group.codes.length > 0);
}

/** `chosen` with `code` put in or taken out. */
export const toggled = (chosen: readonly string[], code: string): string[] =>
  chosen.includes(code) ? chosen.filter((c) => c !== code) : [...chosen, code];
