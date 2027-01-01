// F8-14: the session tells the frame of a return's first save even when nothing was typed (an amendment saved as it is), so the
// frame's history and Recent hear of it from the one place that knows (no watch on the save state). Through the real door
// (scratch database, the demo taxpayer Juana Santos).
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createDemoTaxpayer, DEMO, warmForms } from "../../bir/testing";
import { FormSession, type FormTarget, type SessionHooks } from "./session";

// The first form call of a process builds every form's schema (the host does it lazily, once per process); a test's JS call has 2 s on the
// headless runner, a file's load 10 s.
warmForms();

const FILED: FormTarget = { tin: DEMO.tin, formCode: "2550Q", year: 2025, period: 2, mode: "return" };

/** A filed 2550Q: saved through a session, then stored as Submitted (the draft with the new status, which is what amend checks). */
async function seedFiled() {
  createDemoTaxpayer();
  const s = new FormSession(FILED);
  expect(await s.open()).toBe(null);
  await s.idle();
  s.edit("txtDateCovered30", "04/01/2025");
  s.edit("txtDateCovered3To0", "06/30/2025");
  s.edit("txtNameWithHoldingAgent30", "Agent One");
  s.edit("txtIncomePayment30", "1000");
  await s.flushNow();
  s.dispose();
  const draft = bir.get_form_draft(DEMO.tin, "2550Q", 2025, 2);
  if (!draft) throw new Error("the 2550Q was not saved");
  bir.save_form_draft(DEMO.tin, "2550Q", 2025, 2, "Submitted", { ...draft, status: "Submitted" });
}

function hooks() {
  const saved: FormTarget[] = [];
  const h: SessionHooks = { toast: () => "t", onSaved: (target) => saved.push(target) };
  return { h, saved };
}

test("an amendment saved with nothing typed is reported to the frame once; saving it again as it is is not news", async () => {
  await seedFiled();
  const { h, saved } = hooks();
  const s = new FormSession({ ...FILED, mode: "amend" }, h);
  expect(await s.open()).toBe(null);
  await s.idle();
  expect(s.saveState().state).not.toBe("saved");
  s.saveNow();
  await s.idle();
  expect(s.saveState().state).toBe("saved");
  expect(saved.length).toBe(1);
  expect(saved[0].formCode).toBe("2550Q");
  expect(saved[0].period).toBe(2);
  // Nothing changed since: another save says nothing to the frame (Recent does not move).
  s.saveNow();
  await s.idle();
  expect(saved.length).toBe(1);
  s.dispose();
});

test("an edit of a stored return is reported as before", async () => {
  const { h, saved } = hooks();
  const s = new FormSession({ ...FILED, period: 2, mode: "return" }, h);
  expect(await s.open()).toBe(null);
  await s.idle();
  expect(saved.length).toBe(0);
  s.edit("txtNameWithHoldingAgent30", "Agent Two");
  await s.flushNow();
  expect(saved.length).toBe(1);
  s.dispose();
});

test("a return stays held until the last page that shows it has gone", async () => {
  const held = new Set<number>();
  const door = bir as unknown as { return_on_screen: typeof bir.return_on_screen };
  const real = door.return_on_screen;
  door.return_on_screen = (id, open) => {
    if (open) held.add(id);
    else held.delete(id);
    return real(id, open);
  };
  const [first, second] = [new FormSession(FILED), new FormSession(FILED)];
  try {
    for (const s of [first, second]) {
      expect(await s.open()).toBe(null);
      await s.idle();
    }
    expect(held.size).toBe(1);
    first.dispose();
    expect(held.size).toBe(1);
    second.dispose();
    expect(held.size).toBe(0);
  } finally {
    first.dispose();
    second.dispose();
    door.return_on_screen = real;
  }
});

test("a hold the host refused is asked for again at the next save, and the page can still delete its return", async () => {
  const asked: [number, boolean][] = [];
  let refuses = true;
  const door = bir as unknown as { return_on_screen: typeof bir.return_on_screen };
  const real = door.return_on_screen;
  door.return_on_screen = (id, open) => {
    asked.push([id, open]);
    if (refuses) throw new Error("locked");
    return real(id, open);
  };
  const s = new FormSession({ ...FILED, period: 2, mode: "return" });
  try {
    expect(await s.open()).toBe(null);
    await s.idle();
    const id = s.storedId()!;
    expect(id).not.toBe(null);
    expect(asked).toEqual([[id, true]]);
    expect(s.canDelete()).toBe(true);
    refuses = false;
    s.edit("txtNameWithHoldingAgent30", "Agent Three");
    await s.flushNow();
    expect(asked).toEqual([[id, true], [id, true]]);
    s.edit("txtNameWithHoldingAgent30", "Agent Four");
    await s.flushNow();
    expect(asked.length).toBe(2);
    s.dispose();
    expect(asked[2]).toEqual([id, false]);
  } finally {
    s.dispose();
    door.return_on_screen = real;
  }
});
