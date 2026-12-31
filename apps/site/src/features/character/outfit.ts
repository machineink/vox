// Outfits on any body: which GLB of an outfit fits a character's body shape, and the order of
// its scenes. No three.js here, so the rules can be tested on their own.

/** The bones an outfit GLB's scenes sit under, in the scenes' order (tools/assets/build_animals.py JOINTS). */
export const OUTFIT_JOINTS = [
  "Hips",
  "Head",
  "UpperArm_L",
  "LowerArm_L",
  "UpperArm_R",
  "LowerArm_R",
  "UpperLeg_L",
  "LowerLeg_L",
  "UpperLeg_R",
  "LowerLeg_R",
  "Chest",
  "Hand_L",
  "Hand_R",
  "Foot_L",
  "Foot_R",
] as const;

/** Where something worn on a joint hangs: the model's `Fit_<joint>`, which is shaped to stretch what fits the
 * standard body to this one (tools/assets/build_races.py), or the joint itself on a character without one. */
export function hangsOn<T>(body: { getObjectByName(name: string): T | undefined }, joint: string): T | undefined {
  return body.getObjectByName(`Fit_${joint}`) ?? body.getObjectByName(joint);
}

export type Shape = "standard" | "wide" | "peanut";

/** A model's body shape, from data/body_fit.json by the model's file name. A model it does not list is standard. */
export function shapeFor(shapes: Record<string, string>, model: string): Shape {
  const file = model.split("/").pop() ?? model;
  const s = shapes[file];
  return s === "wide" || s === "peanut" ? s : "standard";
}

/** The outfit file for a body shape; one the item does not list falls back to its standard file. */
export function outfitFile(files: Partial<Record<Shape, string>> | undefined, shape: Shape, fallback: string): string {
  return files?.[shape] ?? files?.standard ?? fallback;
}
