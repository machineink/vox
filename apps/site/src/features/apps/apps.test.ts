// What the apps page says each scope lets an app do.

import { expect, test } from "bun:test";
import { scopeSays } from "./apps";

test("known scopes are said plainly; others show as themselves", () => {
  expect(scopeSays("vox:profile")).toBe("See your Vox name and account");
  expect(scopeSays("vox:play")).toBe("Play in Vox worlds as you");
  expect(scopeSays("something:new")).toBe("something:new");
  // never a property of the lookup object itself
  expect(scopeSays("toString")).toBe("toString");
});
