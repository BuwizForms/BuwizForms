import { expect, test } from "nsh/test";
import { deleteLines, FACTS_LINES, factsLine, filedForYouLine, keptLine, NOT_OFFERED, questionLines, waitingLines } from "./online";

test("the card says how many are kept, and one line for each reason a return waits", () => {
  const on = { ...NOT_OFFERED, offered: true, on: true };
  expect(keptLine({ ...on, kept: 1 })).toBe("On. 1 return on this computer and on your account.");
  expect(keptLine({ ...on, on: false })).toBe("Off. Your returns are only on this computer.");
  expect(keptLine({ ...on, on: false, kept: 2 })).toBe("Off. 2 returns still on your account, without new changes.");
  expect(waitingLines(on)).toEqual([]);
  const waits = waitingLines({ ...on, to_save: 2, waiting: [{ why: "choose", count: 1 }, { why: "full", count: 3 }] });
  expect(waits).toEqual([
    "2 returns about to be saved to your account.",
    "1 return changed on two devices. Nothing was replaced.",
    "3 returns do not fit: your account is full.",
  ]);
  // Turned off, nothing is about to be saved.
  expect(waitingLines({ ...on, on: false, to_save: 2 })).toEqual([]);
});

test("the question names each year's tax facts only where the account can keep them", () => {
  const named = (lines: readonly string[]) => lines.some((line) => line.includes("tax facts") && line.includes("EOPT tier"));
  expect(named(questionLines(NOT_OFFERED))).toBe(false);
  expect(named(questionLines({ ...NOT_OFFERED, facts_offered: true }))).toBe(true);
  expect(named(FACTS_LINES)).toBe(true);
  expect(factsLine({ ...NOT_OFFERED, facts: true })).toContain("On. ");
  expect(factsLine(NOT_OFFERED)).toContain("Off. ");
});

test("the question names the return, all devices, and for a filed one the BIR", () => {
  expect(deleteLines("1701Q · Q1 2026", false)).toEqual(["1701Q · Q1 2026 is deleted on all your devices. This cannot be undone."]);
  expect(deleteLines("1701Q · Q1 2026", true)[1]).toContain("BIR");
});

test("a return another account filed says so, and what the BIR's file does not hold", () => {
  expect(filedForYouLine([])).toBe("Another account filed this return for you. It is the return the BIR received.");
  expect(filedForYouLine(["the payment details", "who signed", "the tax agent"])).toContain("does not hold the payment details, who signed and the tax agent: what");
});
