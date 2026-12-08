import { expect, test } from "bun:test";
import { codeFrom } from "./EmailForm";

test("the code field takes six digits, spaces ignored", () => {
  expect(codeFrom("123456")).toBe("123456");
  expect(codeFrom(" 123 456 ")).toBe("123456");
  for (const bad of ["", "12345", "1234567", "12345a", "abcdef"]) expect(codeFrom(bad)).toBeUndefined();
});
