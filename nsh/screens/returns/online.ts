// The returns the Buwiz account keeps: the words of the question, the Settings card and "Delete this return". Pure, so the tests read them.
import type { ReturnsOnline, ReturnWaits } from "../../bir";

/** What the store answers while the account's server does not offer it, and in a taxpayer client's session. */
export const NOT_OFFERED: ReturnsOnline = { offered: false, on: false, can_start: true, ask: false, kept: 0, to_save: 0, waiting: [], facts_offered: false, facts: false, ask_facts: false };

export const QUESTION_TITLE = "Keep your returns on your account?";
const STORED = "Buwiz stores them encrypted and keeps them until you delete them. You can stop at any time in Settings, under Account.";

/** The question's lines. An account that can keep the years' tax facts too is told so before its yes. */
export function questionLines(state: ReturnsOnline): string[] {
  const facts = "So are the forms you file each year and that year's tax facts, such as your income type, 8% or graduated, and your EOPT tier.";
  return ["Your drafts and filed returns are then on all your devices.", ...(state.facts_offered ? [facts] : []), STORED];
}

export const FACTS_TITLE = "Keep each year's tax facts on your account too?";
/** Asked of an account that keeps its returns already. */
export const FACTS_LINES = [
  "The forms you file each year and that year's tax facts, such as your income type, 8% or graduated, and your EOPT tier, are then on all your devices. You answer them once.",
  STORED,
] as const;

/** The Settings line of the tax facts, under the one of the returns. */
export function factsLine(state: ReturnsOnline): string {
  return state.facts
    ? "On. The forms you file each year and its tax facts are the same on all your devices."
    : "Off. Each device asks for the forms and tax facts of a year by itself.";
}

const count = (n: number): string => (n === 1 ? "1 return" : `${n} returns`);

/** The card's line under its title. */
export function keptLine(state: ReturnsOnline): string {
  if (!state.on) return state.kept === 0 ? "Off. Your returns are only on this computer." : `Off. ${count(state.kept)} still on your account, without new changes.`;
  if (state.kept === 0) return "On. Your returns are saved to your account as you work.";
  return `On. ${count(state.kept)} on this computer and on your account.`;
}

const WAITS: Record<ReturnWaits, (n: number) => string> = {
  choose: (n) => `${count(n)} changed on two devices. Nothing was replaced.`,
  same_period: (n) => `${count(n)} made on two devices for the same period. Nothing was replaced.`,
  on_screen: (n) => `${count(n)} with a newer version, shown once you close the page.`,
  queued: (n) => `${count(n)} in the queue here with a newer version on your account.`,
  no_taxpayer: (n) => `${count(n)} of a taxpayer that is not on this computer yet.`,
  handed_over: (n) => `${count(n)} filed for you by another account, shown in Filings as the BIR has ${n === 1 ? "it" : "them"}.`,
  unreadable: (n) => `${count(n)} need a newer version of Buwiz Forms.`,
  not_stored: (n) => `${count(n)} no longer on your account. Still on this computer.`,
  tin_not_verified: (n) => `${count(n)} wait until their TIN is verified on your account.`,
  too_many: (n) => `${count(n)} do not fit: their TIN has as many as Buwiz keeps.`,
  full: (n) => `${count(n)} do not fit: your account is full.`,
  too_large: (n) => `${count(n)} too large to keep.`,
  refused: (n) => `${count(n)} could not be saved to your account. Update Buwiz Forms, then change the return.`,
};

/** On the page of a return that another account filed for the owner. */
export function filedForYouLine(notInFile: readonly string[]): string {
  const said = "Another account filed this return for you. It is the return the BIR received.";
  if (notInFile.length === 0) return said;
  const last = notInFile[notInFile.length - 1];
  const list = notInFile.length === 1 ? last : `${notInFile.slice(0, -1).join(", ")} and ${last}`;
  return `${said} The BIR's file does not hold ${list}: what you see there is what that account entered.`;
}

/** What is not the same here and on the account, one line for each reason. */
export function waitingLines(state: ReturnsOnline): string[] {
  const lines = state.waiting.map((w) => WAITS[w.why]?.(w.count) ?? `${count(w.count)} wait.`);
  if (state.on && state.to_save > 0) lines.unshift(`${count(state.to_save)} about to be saved to your account.`);
  return lines;
}

/** Added wherever a filed return would be deleted. */
export const BIR_KEEPS = "The BIR keeps what you filed: deleting it here does not take it back.";

/** The question before a return is deleted. `name`: "1701Q · Q1 2026". */
export function deleteLines(name: string, filed: boolean): string[] {
  const all = `${name} is deleted on all your devices. This cannot be undone.`;
  return filed ? [all, BIR_KEEPS] : [all];
}
