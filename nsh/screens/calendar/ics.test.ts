// The calendar file: which deadlines go in, and the text calendar programs read.
import { expect, test } from "nsh/test";
import type { DeadlineRow } from "../../bir";
import { calendarFile, calendarFileName, calendarFileRows } from "./ics";

function row(over: Partial<DeadlineRow> = {}): DeadlineRow {
  return {
    tin: "00012345300000",
    tin_root: "000123453",
    branch_code: "00000",
    branch_name: "Head office",
    taxpayer_name: "Juana Santos",
    branch_count: 1,
    form_code: "1601C",
    form_name: "A form",
    frequency: "Monthly",
    taxable_year: 2026,
    period: 8,
    period_label: "August 2026",
    due_date: "2026-09-10",
    status: "Not started",
    submitted_dry_run: false,
    draft_id: null,
    return_key: null,
    ...over,
  };
}
const now = new Date("2026-09-01T08:00:00");
/** The lines as a calendar program reads them: folded lines joined again. */
const lines = (file: string): string[] => file.replace(/\r\n /g, "").split("\r\n");

test("the file holds what is still to file, from today on, in date order", () => {
  const rows = [
    row({ due_date: "2026-10-12" }),
    row({ due_date: "2026-09-01" }),
    row({ due_date: "2026-08-31" }),
    row({ due_date: "2026-09-20", status: "Submitted" }),
    row({ due_date: "2026-09-21", status: "Queued" }),
    row({ due_date: "2026-09-22", status: "Draft" }),
    row({ due_date: "2026-09-23", status: "Submitted", submitted_dry_run: true }),
  ];
  expect(calendarFileRows(rows, now).map((d) => d.due_date)).toEqual(["2026-09-01", "2026-09-22", "2026-09-23", "2026-10-12"]);
});

test("a deadline is an all-day event, free time, with one reminder three days before at nine", () => {
  const file = lines(calendarFile([row()], now));
  for (const line of [
    "SUMMARY:1601C\\, August 2026: Juana Santos",
    "DTSTART;VALUE=DATE:20260910",
    "DTEND;VALUE=DATE:20260911",
    "TRANSP:TRANSPARENT",
    "TRIGGER:-P2DT15H",
  ]) expect(file).toContain(line);
  expect(file.filter((line) => line === "BEGIN:VALARM").length).toBe(1);
  expect(file[0]).toBe("BEGIN:VCALENDAR");
  expect(file.slice(-2)).toEqual(["END:VCALENDAR", ""]);
});

test("the day after the last of the year is January 1", () => {
  expect(lines(calendarFile([row({ due_date: "2026-12-31" })], now))).toContain("DTEND;VALUE=DATE:20270101");
});

test("no TIN is in the file, and a second branch is named in the note", () => {
  const file = calendarFile([row({ branch_count: 2, branch_name: "Cebu", branch_code: "00001", tin: "00012345300001" })], now);
  expect(file.includes("000123453")).toBe(false);
  expect(file.includes("123-453")).toBe(false);
  expect(lines(file).some((line) => line.startsWith("DESCRIPTION:Branch: Cebu. Due "))).toBe(true);
});

test("an event keeps its id when the date moves, and no two events share one", () => {
  const ids = (rows: DeadlineRow[]) => lines(calendarFile(rows, now)).filter((line) => line.startsWith("UID:"));
  expect(ids([row()])).toEqual(ids([row({ due_date: "2026-09-14" })]));
  const all = ids([row(), row({ form_code: "0619E" }), row({ branch_code: "00001" }), row({ period_label: "September 2026" }), row({ taxpayer_name: "Pedro Cruz" }), row({ tin_root: "000111225" })]);
  expect(new Set(all).size).toBe(6);
});

test("special characters are escaped, and no line is longer than 75 bytes", () => {
  const name = `Peñaflor; Santos, \\ Sons ${"ñ".repeat(90)}`;
  const file = calendarFile([row({ taxpayer_name: name })], now);
  expect(lines(file)).toContain(`SUMMARY:1601C\\, August 2026: Peñaflor\\; Santos\\, \\\\ Sons ${"ñ".repeat(90)}`);
  for (const line of file.split("\r\n")) {
    const bytes = [...line].reduce((sum, c) => sum + (c.codePointAt(0)! < 0x80 ? 1 : 2), 0);
    expect(bytes <= 75).toBe(true);
  }
});

test("the file keeps the format's rules (RFC 5545): line ends, the head, and what each event must have", () => {
  const file = calendarFile([row(), row({ form_code: "0619E", due_date: "2026-09-15" })], now);
  expect(file.replace(/\r\n/g, "").match(/[\r\n]/)).toBeNull();
  expect(file.endsWith("END:VCALENDAR\r\n")).toBe(true);
  const all = lines(file);
  expect(all.slice(0, 3)).toEqual(["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Buwiz//Buwiz Forms//EN"]);
  const events = all.join("\n").split("BEGIN:VEVENT\n").slice(1).map((e) => e.split("\nEND:VEVENT")[0]!.split("\n"));
  expect(events.length).toBe(2);
  for (const event of events) {
    const once = (rule: RegExp) => expect(event.filter((line) => rule.test(line)).length).toBe(1);
    once(/^UID:[0-9a-f]{16}@buwiz-forms$/);
    once(/^DTSTAMP:\d{8}T\d{6}Z$/);
    once(/^DTSTART;VALUE=DATE:\d{8}$/);
    once(/^DTEND;VALUE=DATE:\d{8}$/);
    once(/^SUMMARY:/);
    once(/^BEGIN:VALARM$/);
    once(/^ACTION:DISPLAY$/);
    once(/^END:VALARM$/);
  }
});

test("the file's name says the year, and the month when one is shown", () => {
  expect(calendarFileName(2026)).toBe("BIR deadlines 2026.ics");
  expect(calendarFileName(2026, 1)).toBe("BIR deadlines January 2026.ics");
});
