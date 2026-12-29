import { expect, test } from "nsh/test";
import { formsInOrder, toggled } from "./sharingWords";

test("the forms that the taxpayer files stand first, each group by code", () => {
  expect(formsInOrder(["2551Q", "0605", "1701Q", "1601C"], ["2551Q", "1601C", "2307"])).toEqual(["1601C", "2551Q", "0605", "1701Q"]);
});

test("a press puts a form in, and the next one takes it out", () => {
  expect(toggled(["1701Q"], "2551Q")).toEqual(["1701Q", "2551Q"]);
  expect(toggled(["1701Q", "2551Q"], "1701Q")).toEqual(["2551Q"]);
});
