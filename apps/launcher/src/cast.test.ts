import { describe, expect, test } from "bun:test";
import type { Catalogue } from "./api";
import { familiesOf, moveStep, samePick, saveBody, startingPick, stepsFor, wearFromIds, wearIds } from "./cast";
import { limiter } from "./portraits";

const cat: Catalogue = {
  characters: [
    { model: "models/blue.glb", name: "Blue", group: "Main", portrait: "portraits/blue.png" },
    { model: "models/cat.glb", name: "Cat", group: "Animals", portrait: "portraits/cat.png", family: "cat", family_name: "Cat", outfit: "Plain" },
    { model: "models/cat_chef.glb", name: "Cat chef", group: "Animals", portrait: "portraits/cat_chef.png", family: "cat", family_name: "Cat", outfit: "Chef" },
  ],
  wardrobe: [
    { id: "crown", slot: "hat", label: "a crown", file: "props/wardrobe/crown.glb" },
    { id: "cowboy", slot: "hat", label: "a cowboy hat", file: "props/wardrobe/cowboy.glb" },
    { id: "glasses", slot: "face", label: "some glasses", file: "props/wardrobe/glasses.glb" },
  ],
};

describe("the character editor's logic", () => {
  test("outfits of one character are one family, in catalogue order", () => {
    const f = familiesOf(cat.characters);
    expect(f.map((x) => x.length)).toEqual([1, 2]);
    expect(f[1]?.[1]?.outfit).toBe("Chef");
  });

  test("worn items are one per slot; unknown ids and a second hat are dropped", () => {
    expect(wearFromIds(["crown", "cowboy", "nope", "glasses"], cat.wardrobe)).toEqual({ hat: "crown", face: "glasses" });
  });

  test("the save body lists the worn ids in slot order, none for an empty slot", () => {
    expect(wearIds({ face: "glasses", hat: "crown", hand: undefined })).toEqual(["crown", "glasses"]);
    expect(saveBody({ model: "models/blue.glb", wear: {} })).toEqual({ model: "models/blue.glb", wear: [] });
  });

  test("the editor starts from the saved character, or the first one", () => {
    expect(startingPick(cat, { model: "models/cat_chef.glb", wear: ["crown"] })).toEqual({ model: "models/cat_chef.glb", wear: { hat: "crown" } });
    expect(startingPick(cat, null)?.model).toBe("models/blue.glb");
    // a model the catalogue no longer has falls back to the first
    expect(startingPick(cat, { model: "models/gone.glb", wear: [] })?.model).toBe("models/blue.glb");
    expect(startingPick({ characters: [], wardrobe: [] }, null)).toBeNull();
  });

  test("two picks are the same when the model and what is worn match", () => {
    const a = { model: "models/blue.glb", wear: { hat: "crown" } };
    expect(samePick(a, { model: "models/blue.glb", wear: { hat: "crown", face: undefined } })).toBe(true);
    expect(samePick(a, { model: "models/blue.glb", wear: {} })).toBe(false);
    expect(samePick(a, { model: "models/cat.glb", wear: { hat: "crown" } })).toBe(false);
  });

  test("the wizard has an outfit step only for a character with outfits", () => {
    expect(stepsFor(cat, "models/blue.glb")).toEqual(["who", "wear", "review"]);
    expect(stepsFor(cat, "models/cat.glb")).toEqual(["who", "outfit", "wear", "review"]);
    expect(moveStep(cat, "models/blue.glb", "who", 1)).toBe("wear");
    expect(moveStep(cat, "models/cat.glb", "who", 1)).toBe("outfit");
    expect(moveStep(cat, "models/cat.glb", "review", 1)).toBe("review");
    expect(moveStep(cat, "models/cat.glb", "who", -1)).toBe("who");
  });
});

describe("the portrait queue", () => {
  test("never runs more than the limit at once, and runs everything", async () => {
    const run = limiter(2);
    let now = 0;
    let most = 0;
    const done: number[] = [];
    await Promise.all(
      [1, 2, 3, 4, 5].map((n) =>
        run(async () => {
          now += 1;
          most = Math.max(most, now);
          await new Promise((r) => setTimeout(r, 5));
          now -= 1;
          done.push(n);
        }),
      ),
    );
    expect(most).toBe(2);
    expect(done.sort()).toEqual([1, 2, 3, 4, 5]);
  });

  test("a failing task frees its place", async () => {
    const run = limiter(1);
    await expect(run(() => Promise.reject(new Error("x")))).rejects.toThrow("x");
    expect(await run(async () => 7)).toBe(7);
  });
});
