import { expect, test } from "nsh/test";
import type { ReturnDiffers, ReturnRow } from "../../bir";
import { asksPerson, differsText, pageLine } from "./differs";
import { BIR_KEEPS } from "./online";

const row = { status: "Draft", updated_at: "2026-12-10 02:00:00" } as ReturnRow;
const differs: ReturnDiffers = { return_id: "a", why: "choose", draft_id: 1, total: 1500, version: 2, online: { changed_at: Date.UTC(2026, 11, 12, 4) / 1000, filed: true, total: null } };

test("both versions are named by their state, their day and their total", () => {
  const text = differsText(differs, row, "2551Q Q3 2026");
  expect(text.title).toBe("Which version of 2551Q Q3 2026 do you keep?");
  expect(text.here.hint).toBe("Draft · changed Dec 10, 2026 · ₱1,500.00");
  expect(text.other.hint).toBe("Filed · changed Dec 12, 2026");
  expect(text.body).toContain("deleted on all your devices");
  expect(differsText({ ...differs, why: "same_period" }, row, "2551Q Q3 2026").title).toBe("Which 2551Q Q3 2026 do you keep?");
});

test("an overpayment has its sign before the peso sign", () => {
  const text = differsText({ ...differs, total: -2000, online: { ...differs.online!, total: -1234.5 } }, row, "2551Q Q3 2026");
  expect([text.here.hint, text.other.hint]).toEqual(["Draft · changed Dec 10, 2026 · -₱2,000.00", "Filed · changed Dec 12, 2026 · -₱1,234.50"]);
});

test("only a sent return is called filed", () => {
  const hint = (status: string, stage?: string) => differsText(differs, { ...row, status, send: stage ? { stage } : null } as ReturnRow, "2551Q Q3 2026").here.hint.split(" · ")[0];
  expect(["Draft", "Queued", "Submitted", "Confirmed", "Paid"].map((status) => hint(status))).toEqual(["Draft", "Queued", "Filed", "Filed", "Filed"]);
  expect(hint("Submitted", "test_sent")).toBe("Test send: not filed");
});

test("where a filed one may go, the question says that the BIR keeps it", () => {
  const says = (status: string, online: ReturnDiffers["online"]) => differsText({ ...differs, online }, { ...row, status }, "2551Q Q3 2026").body.endsWith(BIR_KEEPS);
  const draft = { ...differs.online!, filed: false };
  expect([says("Draft", draft), says("Queued", draft), says("Draft", null)]).toEqual([false, false, false]);
  expect([says("Submitted", draft), says("Draft", differs.online), says("Confirmed", null)]).toEqual([true, true, true]);
});

test("one that is gone on the account is kept, or deleted here too", () => {
  const deleted = differsText({ ...differs, online: null }, row, "2551Q Q3 2026");
  expect(deleted.title).toContain("was deleted on another device");
  const lost = differsText({ ...differs, why: "not_stored", online: null }, row, "2551Q Q3 2026");
  expect(lost.line).toContain("only copy");
  expect([deleted.here.label, lost.other.label]).toEqual(["Keep it", "Delete it here too"]);
});

test("the form page speaks of a newer version and of a choice, and of nothing else", () => {
  expect(pageLine(undefined)).toBe("");
  expect(pageLine({ ...differs, why: "on_screen" })).toContain("once you close this page");
  expect(pageLine(differs)).toContain("Filings");
  expect(pageLine({ ...differs, why: "queued" })).toBe("");
  expect(asksPerson({ ...differs, why: "queued" })).toBe(false);
});
