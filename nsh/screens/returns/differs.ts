// A return that is not the same on this device and on the account: how the question about it reads. Pure (differs.test.ts).
import type { ReturnDiffers, ReturnRow } from "../../bir";
import { shortDate } from "../../lib/dates";
import { formatMoney } from "../../lib/money";
import { countsAsFiled, statusWord } from "../../lib/statusWord";
import { BIR_KEEPS } from "./online";

/** What the question says. `here` and `other` are the two answers, each with its hint. */
export interface DiffersText {
  line: string;
  title: string;
  body: string;
  here: { label: string; hint: string };
  other: { label: string; hint: string };
}

/** The reasons that wait for the person. */
export const asksPerson = (d: ReturnDiffers): boolean => d.why === "choose" || d.why === "same_period" || d.why === "not_stored";

/** "₱1,500.00"; an overpayment has its sign first, "-₱2,000.00". */
const pesos = (total: number): string => `${total < 0 ? "-" : ""}₱${formatMoney(Math.abs(total))}`;

const facts = (state: string, day: string, total: number | null): string =>
  [state, `changed ${day}`, ...(total === null ? [] : [pesos(total)])].join(" · ");

/** `name`: the return as Filings names it. The caller puts "this computer" for a device where that fits. */
export function differsText(d: ReturnDiffers, row: ReturnRow, name: string): DiffersText {
  const filed = countsAsFiled(row);
  const here = facts(filed ? "Filed" : statusWord(row), shortDate(row.updated_at), d.total);
  const body = (said: string, anyFiled: boolean) => (anyFiled ? `${said} ${BIR_KEEPS}` : said);
  if (d.online === null) {
    const deleted = d.why === "choose";
    return {
      line: deleted ? "Deleted on another device, and changed on this computer since." : "No longer on your account. This may be the only copy.",
      title: deleted ? `${name} was deleted on another device` : `${name} is no longer on your account`,
      body: body("Keep it to have it on all your devices again.", filed),
      here: { label: "Keep it", hint: here },
      other: { label: "Delete it here too", hint: "This cannot be undone." },
    };
  }
  const online = facts(d.online.filed ? "Filed" : "Draft", shortDate(new Date(d.online.changed_at * 1000).toISOString()), d.online.total);
  const two = d.why === "same_period";
  return {
    line: two ? "Two of your devices each have one for this period." : "Changed on this computer and on another device.",
    title: two ? `Which ${name} do you keep?` : `Which version of ${name} do you keep?`,
    body: body("The other one is deleted on all your devices. This cannot be undone.", filed || d.online.filed),
    here: { label: "Keep the one on this computer", hint: here },
    other: { label: "Keep the one from the other device", hint: online },
  };
}

/** The form page's line about its return, or "". */
export function pageLine(d: ReturnDiffers | undefined): string {
  if (!d) return "";
  if (d.why === "on_screen") return "A newer version from another device is there. It shows once you close this page.";
  return asksPerson(d) ? "This return is not the same on your other devices. Choose which one to keep in Filings." : "";
}
