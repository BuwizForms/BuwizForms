import { expect, test } from "nsh/test";
import { formGroups, toggled } from "./sharingWords";

test("the forms the taxpayer files this year stand first under a heading, each group by code", () => {
  expect(formGroups(["2551Q", "0605", "1701Q", "1601C"], ["2551Q", "1601C", "2307"])).toEqual([
    { title: "Your forms this year", codes: ["1601C", "2551Q"] },
    { title: "Other forms", codes: ["0605", "1701Q"] },
  ]);
});

test("a taxpayer without forms this year has one list", () => {
  expect(formGroups(["2551Q", "0605"], [])).toEqual([{ title: "Forms", codes: ["0605", "2551Q"] }]);
});

test("a press puts a form in, and the next one takes it out", () => {
  expect(toggled(["1701Q"], "2551Q")).toEqual(["1701Q", "2551Q"]);
  expect(toggled(["1701Q", "2551Q"], "1701Q")).toEqual(["2551Q"]);
});
