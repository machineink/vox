import { describe, expect, test } from "bun:test";
import {
  DEFAULT_FIT,
  OUTFIT_JOINTS,
  bareTop,
  cleanBare,
  cleanFits,
  cleanShapes,
  fileOf,
  fitFor,
  headScale,
  outfitFile,
  placeFor,
  shapeFor,
  type HeadFit,
  type Worn,
} from "./placement";

const fit: HeadFit = { top: 0.6, width: 0.75, front: 0.306, eye_y: 0.25, mouth_y: 0.07 };
const hat: Worn = { slot: "hat", id: "crown", file: "props/wardrobe/crown.glb" };
const face = (id: string): Worn => ({ slot: "face", id, file: `props/wardrobe/${id}.glb` });

describe("where things sit", () => {
  test("a model's file name keys the tables", () => {
    expect(fileOf("models/cat_chef.glb")).toBe("cat_chef.glb");
    expect(fileOf("blue.glb")).toBe("blue.glb");
  });

  test("a character with no entry, or a broken one, gets the default fit", () => {
    expect(fitFor({}, "models/blue.glb")).toBe(DEFAULT_FIT);
    expect(fitFor({ "blue.glb": { ...fit, top: Number.NaN } }, "models/blue.glb")).toBe(DEFAULT_FIT);
    expect(fitFor({ "blue.glb": fit }, "models/blue.glb")).toBe(fit);
  });

  test("hats and faces scale with the head, within limits", () => {
    expect(headScale({ ...fit, width: 0.62 })).toBe(1);
    expect(headScale({ ...fit, width: 0.1 })).toBe(0.85);
    expect(headScale({ ...fit, width: 5 })).toBe(1.35);
  });

  test("a hat sits at the top of the head, or of the bare head under a cap", () => {
    expect(placeFor(hat, fit, undefined)).toEqual({ part: "head", position: [0, 0.59, 0], scale: headScale(fit) });
    expect(placeFor(hat, fit, 0.55).position).toEqual([0, 0.54, 0]);
  });

  test("a face piece sits at the eyes, a moustache over the mouth, a clown nose between", () => {
    expect(placeFor(face("shades"), fit, undefined).position).toEqual([0, 0.25, 0.311]);
    expect(placeFor(face("moustache"), fit, undefined).position[1]).toBeCloseTo(0.13);
    expect(placeFor(face("clown"), fit, undefined).position[1]).toBeCloseTo(0.16);
  });

  test("a held thing goes in the right hand, unscaled", () => {
    expect(placeFor({ slot: "hand", id: "x", file: "x" }, fit, undefined)).toEqual({ part: "hand", position: [0, -0.1, 0.05], scale: 1 });
  });

  test("the bare head shows only with a hat and only for a character that has one", () => {
    const bare = { "peanut.glb": 0.55 };
    expect(bareTop(bare, "models/peanut.glb", true)).toBe(0.55);
    expect(bareTop(bare, "models/peanut.glb", false)).toBeUndefined();
    expect(bareTop(bare, "models/blue.glb", true)).toBeUndefined();
  });

  test("a table with bad entries keeps only the good ones", () => {
    expect(cleanFits({ "a.glb": fit, "b.glb": { top: "x" }, "c.glb": null })).toEqual({ "a.glb": fit });
    expect(cleanFits(null)).toEqual({});
    expect(cleanFits("no")).toEqual({});
    expect(cleanBare({ "a.glb": 0.5, "b.glb": "x", "c.glb": Number.POSITIVE_INFINITY })).toEqual({ "a.glb": 0.5 });
    expect(cleanBare(undefined)).toEqual({});
  });
});

describe("which body shape a character has", () => {
  test("the outfit's scenes are in the rig's joint order, the head second", () => {
    expect(OUTFIT_JOINTS.length).toBe(15);
    expect(OUTFIT_JOINTS[0]).toBe("Hips");
    expect(OUTFIT_JOINTS[1]).toBe("Head");
    expect(OUTFIT_JOINTS[9]).toBe("LowerLeg_R");
    expect(OUTFIT_JOINTS[10]).toBe("Chest");
  });

  test("a model's shape comes from its file name, and anything unknown is standard", () => {
    const shapes = { "capybara.glb": "wide", "peanut.glb": "peanut" };
    expect(shapeFor(shapes, "models/capybara.glb")).toBe("wide");
    expect(shapeFor(shapes, "models/peanut.glb")).toBe("peanut");
    expect(shapeFor(shapes, "models/blue.glb")).toBe("standard");
    expect(shapeFor({ "blue.glb": "tall" }, "models/blue.glb")).toBe("standard");
    expect(shapeFor({}, "models/constructor.glb")).toBe("standard");
    expect(shapeFor({}, "models/__proto__")).toBe("standard");
  });

  test("a shapes table keeps only entries that name a shape", () => {
    expect(cleanShapes({ "a.glb": "wide", "b.glb": "tall", "c.glb": 3, "d.glb": "peanut" })).toEqual({
      "a.glb": "wide",
      "d.glb": "peanut",
    });
    expect(cleanShapes(null)).toEqual({});
    expect(cleanShapes("no")).toEqual({});
  });

  test("a fitted outfit's file is its shape's, else its standard, else the item's own", () => {
    const files = { standard: "s.glb", wide: "w.glb" };
    expect(outfitFile(files, "wide", "x.glb")).toBe("w.glb");
    expect(outfitFile(files, "peanut", "x.glb")).toBe("s.glb");
    expect(outfitFile({ wide: "w.glb" }, "peanut", "x.glb")).toBe("x.glb");
    expect(outfitFile(undefined, "wide", "x.glb")).toBe("x.glb");
  });
});
