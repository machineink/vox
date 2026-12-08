import { expect, test } from "bun:test";
import { mayChange, mayRead, numberFrom } from "./admin";

test("who sees and who changes", () => {
  expect(mayRead(undefined)).toBe(false);
  expect(mayRead(["moderator"])).toBe(false);
  expect(mayRead(["staff"])).toBe(true);
  expect(mayChange(["staff"])).toBe(false);
  expect(mayChange(["staff", "site_admin"])).toBe(true);
});

test("a number is typed whole and inside its bounds", () => {
  const s = { least: 0, most: 1000 };
  expect(numberFrom("12", s)).toBe(12);
  expect(numberFrom(" 0 ", s)).toBe(0);
  for (const bad of ["", "-1", "1.5", "1001", "1e3", "abc", "9999999999"]) expect(numberFrom(bad, s)).toBeUndefined();
});
