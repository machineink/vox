import { describe, expect, test } from "bun:test";
import { normalCode, shownCode } from "./pair";

describe("pairing codes", () => {
  test("typed loosely, read strictly", () => {
    expect(normalCode("bcdf-ghjk")).toBe("BCDFGHJK");
    expect(normalCode(" BCDF GHJK ")).toBe("BCDFGHJK");
    expect(normalCode("BCDFGHJ")).toBeUndefined();
    expect(normalCode("BCDFGHJA")).toBeUndefined();
    expect(normalCode("BCDFGHJK1")).toBeUndefined();
  });
  test("shown in two groups", () => {
    expect(shownCode("BCDFGHJK")).toBe("BCDF-GHJK");
  });
});
