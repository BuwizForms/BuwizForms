import { expect, test } from "nsh/test";
import type { ReturnDiffers, ReturnRow } from "../../bir";
import { asksPerson, differsText, pageLine } from "./differs";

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
