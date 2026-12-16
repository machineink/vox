// Tests for the generator preview's address and its words for the host's answers.

import { describe, expect, test } from "bun:test";
import { previewProblem, previewUrl } from "./GeneratorPreview";

describe("generator preview", () => {
  test("the address names the world, the step and a nonce, and escapes the name", () => {
    expect(previewUrl("town", 4, 2)).toBe("/w/town/preview.png?step=4&n=2");
    expect(previewUrl("a/b", 4.9, 0)).toBe("/w/a%2Fb/preview.png?step=4&n=0");
  });
  test("each answer has its own sentence", () => {
    expect(previewProblem(404)).toContain("no generator");
    expect(previewProblem(429)).toContain("Try again");
    expect(previewProblem(500)).toContain("500");
  });
});
