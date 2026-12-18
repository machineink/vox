// The Wardrobe's logic: what can be worn where, what is saved, and that ids the page does not know survive.

import { describe, expect, test } from "bun:test";
import type { Catalogue, LookParts } from "./api";
import { beings, body, packId, visibilityNote, wearables, worn } from "./dress";

const hash = "a".repeat(64);
const catalogue = {
  characters: [{ model: "models/blue.glb", name: "Blue" }],
  wardrobe: [{ id: "cowboy", slot: "hat", label: "a cowboy hat", file: "x.glb" }],
} as unknown as Catalogue;
const parts: LookParts[] = [
  {
    hash,
    id: "vox-christmas",
    name: "Christmas",
    items: [{ id: "santa-hat", label: "a red hat", slot: "hat" }, { id: "scarf", label: "a scarf", slot: "neck" }],
    characters: [{ id: "elf", label: "Elf" }],
    emotes: [],
  },
];

describe("wardrobe logic", () => {
  test("a collection's items join the game's own, in their places", () => {
    const o = wearables(catalogue, parts);
    expect(o.hat.map((w) => w.id)).toEqual(["cowboy", packId("vox-christmas", "santa-hat", hash)]);
    expect(o.neck[0]?.from).toBe("Christmas");
    expect(o.hat[0]?.label).toBe("cowboy hat");
  });

  test("characters from a collection are named by pack, item and hash", () => {
    expect(beings(catalogue, parts).map((b) => b.model)).toEqual(["models/blue.glb", `vox-christmas:elf@${hash}`]);
  });

  test("an id the page does not know stays on save", () => {
    const o = wearables(catalogue, parts);
    const w = worn(["cowboy", "mystery:thing@" + hash], o);
    expect(w.unknown).toEqual(["mystery:thing@" + hash]);
    expect(body("models/blue.glb", w.bySlot, w.unknown).wear).toEqual(["cowboy", "mystery:thing@" + hash]);
  });

  test("the visibility note appears only when a collection is worn", () => {
    expect(visibilityNote(["cowboy"], "models/blue.glb")).toBeNull();
    expect(visibilityNote([packId("vox-christmas", "scarf", hash)], "models/blue.glb")).toContain("web");
  });
});
