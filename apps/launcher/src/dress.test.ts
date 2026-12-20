// The collection ids the Character page saves, and the note that says who sees them.

import { describe, expect, test } from "bun:test";
import { packId, visibilityNote } from "./dress";

const hash = "a".repeat(64);

describe("collection ids and their note", () => {
  test("a collection's id is its pack, item and hash", () => {
    expect(packId("vox-christmas", "scarf", hash)).toBe(`vox-christmas:scarf@${hash}`);
  });

  test("the visibility note appears only when a collection is worn or is the character", () => {
    expect(visibilityNote(["cowboy"], "models/blue.glb")).toBeNull();
    expect(visibilityNote([packId("vox-christmas", "scarf", hash)], "models/blue.glb")).toContain("web");
    expect(visibilityNote([], packId("vox-christmas", "elf", hash))).toContain("web");
  });
});
