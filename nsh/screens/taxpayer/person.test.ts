// The name in parts: the proposed registered name, what the boxes save, and the note about the comma.
import { expect, test } from "nsh/test";
import { personBoxes, personFrom, personIsEmpty, personIsWhole, proposedName, registeredNameNote, samePerson, shownPersonValue } from "./person";

const ANA = { first_name: " Ana Marie ", middle_name: "Reyes", last_name: "Santos", name_suffix: "none", gender: "female" };

test("the registered name is proposed in the BIR's order, once the first and last names are there", () => {
  expect(proposedName(personFrom(ANA))).toBe("Santos, Ana Marie Reyes");
  expect(proposedName(personFrom({ ...ANA, no_middle_name: "yes" }))).toBe("Santos, Ana Marie");
  expect(proposedName(personFrom({ ...ANA, last_name: " " }))).toBe("");
});

test("the boxes and the stored details say the same, and none ends a middle name", () => {
  const person = personFrom(ANA);
  expect(person.first_name).toBe("Ana Marie");
  expect(samePerson(personFrom(personBoxes(person)), person)).toBe(true);
  expect(personIsWhole(person)).toBe(true);
  const none = personFrom({ ...ANA, no_middle_name: "yes" });
  expect(none.middle_name).toBeNull();
  expect(personIsWhole(none)).toBe(true);
  expect(personIsWhole(personFrom({ ...ANA, middle_name: "" }))).toBe(false);
  expect(personIsWhole(personFrom({ ...ANA, name_suffix: "" }))).toBe(false);
  expect(personIsEmpty(personFrom({ first_name: "  " }))).toBe(true);
});

test("a registered name without the last name and a comma first gets the note", () => {
  for (const [name, last] of [["SANTOS, ANA REYES", null], ["Santos , Ana", "santos"], ["", "Santos"]] as const) {
    expect(registeredNameNote(name, last)).toBeNull();
  }
  for (const [name, last] of [["ANA REYES SANTOS", null], [", ANA", null], ["REYES, ANA", "Santos"]] as const) {
    expect(registeredNameNote(name, last)).toContain("Start with the last name and a comma");
  }
});

test("a stored code reads as its label", () => {
  expect(shownPersonValue("name_suffix", "jr")).toBe("Jr.");
  expect(shownPersonValue("gender", "male")).toBe("Male");
  expect(shownPersonValue("first_name", "jr")).toBe("jr");
});
