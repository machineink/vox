import { expect, test } from "bun:test";
import { alphaFrom } from "./SignIn";

test("an invite link's alpha code fills the field only when it looks like one", () => {
  expect(alphaFrom("?alpha=abcde-fghij-klmno-pqrst")).toBe("abcde-fghij-klmno-pqrst");
  expect(alphaFrom("?alpha=ABCDEFGHIJKLMNOPQRST")).toBe("ABCDEFGHIJKLMNOPQRST");
  for (const bad of ["", "?alpha=", "?alpha=short", "?alpha=<script>alert(1)</script>xx", "?other=abcde-fghij-klmno-pqrst", "?alpha=" + "a".repeat(40)]) {
    expect(alphaFrom(bad)).toBe("");
  }
});
