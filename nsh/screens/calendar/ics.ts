// The deadlines as one calendar file (.ics, RFC 5545) that Apple Calendar, Google Calendar and Outlook open. No UI and no host.
// Each deadline is an all-day event with one reminder. The file names no TIN and no amount: calendars are often shared.
import type { DeadlineRow } from "../../bir";
import { addDays, daysUntil, isoDate, MONTHS_LONG, shortDate } from "../../lib/dates";
import { byDue, isOpenStatus } from "./rows";

/** The one reminder: this many days before the due date, at this hour. */
export const REMINDER = { days: 3, hour: 9 } as const;

/** The deadlines worth a place in a calendar: still to file, due today or later, in date order. */
export function calendarFileRows(rows: readonly DeadlineRow[], now: Date): DeadlineRow[] {
  return rows.filter((d) => isOpenStatus(d) && daysUntil(d.due_date, now) >= 0).sort(byDue);
}

/** "BIR deadlines 2026.ics", or "BIR deadlines January 2026.ics" for one month (1-12). */
export const calendarFileName = (year: number, month = 0): string => `BIR deadlines ${month ? `${MONTHS_LONG[month - 1]} ` : ""}${year}.ics`;

/** A text value: backslash, semicolon, comma and line end are escaped. */
const text = (value: string): string => value.replace(/[\\;,]/g, (c) => `\\${c}`).replace(/\r\n|\r|\n/g, "\\n");

const utf8Length = (char: string): number => {
  const code = char.codePointAt(0)!;
  return code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4;
};

/** A line of more than 75 bytes goes on in lines that start with a space, never inside a character. */
function fold(line: string): string {
  let out = "";
  let used = 0;
  for (const char of line) {
    const size = utf8Length(char);
    if (used + size > 75) {
      out += "\r\n ";
      used = 1;
    }
    out += char;
    used += size;
  }
  return out;
}

/** 16 hexadecimal digits of a text (two 32-bit FNV-1a runs). */
function digest(value: string): string {
  const run = (start: number): string => {
    let h = start;
    for (let i = 0; i < value.length; i++) h = Math.imul(h ^ value.charCodeAt(i), 0x01000193);
    return (h >>> 0).toString(16).padStart(8, "0");
  };
  return run(0x811c9dc5) + run(0x1b873593);
}

const compact = (iso: string): string => iso.replace(/-/g, "");

/** The event of one deadline. `id` is the same each time the file is made, so a calendar that goes by it updates the event. */
function event(d: DeadlineRow, id: string, stamp: string): string[] {
  const title = `${d.form_code}, ${d.period_label}: ${d.taxpayer_name}`;
  const branch = d.branch_count > 1 ? `Branch: ${d.branch_name}. ` : "";
  const note = `${branch}Due ${shortDate(d.due_date)}. Dates come from the BIR tax calendar in Buwiz Forms; check there for changes.`;
  return [
    "BEGIN:VEVENT",
    `UID:${id}@buwiz-forms`,
    `DTSTAMP:${stamp}`,
    `DTSTART;VALUE=DATE:${compact(d.due_date)}`,
    `DTEND;VALUE=DATE:${compact(isoDate(addDays(new Date(`${d.due_date}T12:00:00`), 1)))}`,
    `SUMMARY:${text(title)}`,
    `DESCRIPTION:${text(note)}`,
    "TRANSP:TRANSPARENT",
    "BEGIN:VALARM",
    "ACTION:DISPLAY",
    `DESCRIPTION:${text(title)}`,
    // Counted from midnight at the start of the due date.
    `TRIGGER:-P${REMINDER.days - 1}DT${24 - REMINDER.hour}H`,
    "END:VALARM",
    "END:VEVENT",
  ];
}

/** The file's text for `rows`. */
export function calendarFile(rows: readonly DeadlineRow[], now: Date): string {
  const stamp = `${now.toISOString().slice(0, 19).replace(/[-:]/g, "")}Z`;
  const seen = new Map<string, number>();
  const events = rows.flatMap((d) => {
    // The taxpayer's name, never the TIN: a hash of nine digits can be counted back. Two of one name get a number.
    const id = digest([d.taxpayer_name, d.branch_code, d.form_code, d.taxable_year, d.period_label].join("|"));
    const n = (seen.get(id) ?? 0) + 1;
    seen.set(id, n);
    return event(d, n === 1 ? id : `${id}-${n}`, stamp);
  });
  return ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Buwiz//Buwiz Forms//EN", "CALSCALE:GREGORIAN", "METHOD:PUBLISH", ...events, "END:VCALENDAR", ""]
    .map(fold)
    .join("\r\n");
}
