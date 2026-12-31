// Tests for the outfit's body shape: which model is which shape, and which outfit file it wears.

import { describe, expect, test } from "bun:test";
import { OUTFIT_JOINTS, outfitFile, shapeFor } from "./outfit";

describe("shapeFor", () => {
  const shapes = { "capybara.glb": "wide", "cat_peanut.glb": "peanut", "cat.glb": "standard" };

  test("reads the shape by the model's file name", () => {
    expect(shapeFor(shapes, "models/capybara.glb")).toBe("wide");
    expect(shapeFor(shapes, "cat_peanut.glb")).toBe("peanut");
    expect(shapeFor(shapes, "models/cat.glb")).toBe("standard");
  });

  test("a model not listed, or a shape it does not know, is standard", () => {
    expect(shapeFor(shapes, "models/dog.glb")).toBe("standard");
    expect(shapeFor({ "dog.glb": "tall" }, "dog.glb")).toBe("standard");
    expect(shapeFor({}, "dog.glb")).toBe("standard");
  });
});

describe("outfitFile", () => {
  const files = { standard: "props/outfits/chef/standard.glb", wide: "props/outfits/chef/wide.glb" };

  test("the file for the shape", () => {
    expect(outfitFile(files, "wide", "x.glb")).toBe("props/outfits/chef/wide.glb");
    expect(outfitFile(files, "standard", "x.glb")).toBe("props/outfits/chef/standard.glb");
  });

  test("a shape the item does not list falls back to its standard file", () => {
    expect(outfitFile(files, "peanut", "x.glb")).toBe("props/outfits/chef/standard.glb");
  });

  test("no files at all: the item's own file", () => {
    expect(outfitFile(undefined, "wide", "props/outfits/x/standard.glb")).toBe("props/outfits/x/standard.glb");
    expect(outfitFile({}, "peanut", "props/outfits/x/standard.glb")).toBe("props/outfits/x/standard.glb");
  });
});

describe("OUTFIT_JOINTS", () => {
  test("the bones in the order of an outfit's scenes", () => {
    expect(OUTFIT_JOINTS.length).toBe(15);
    expect(OUTFIT_JOINTS[0]).toBe("Hips");
    expect(OUTFIT_JOINTS[1]).toBe("Head");
    expect(OUTFIT_JOINTS[9]).toBe("LowerLeg_R");
    expect(OUTFIT_JOINTS[10]).toBe("Chest");
  });
});
