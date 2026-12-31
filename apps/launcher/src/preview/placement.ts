// Where a hat, a face piece and a held thing sit on a character, as numbers with no three.js in
// them, so the rules can be tested. They are the game's (data/head_fit.json, data/bare_heads.json)
// and the site's turntable's (apps/site/src/features/character/preview.ts): the same values, so the
// launcher shows what the game and the website show.

import type { Slot } from "../api";

/** One character's head, in its own units (data/head_fit.json). */
export interface HeadFit {
  top: number;
  width: number;
  front: number;
  eye_y: number;
  mouth_y: number;
}

/** What a character without an entry in the table gets. */
export const DEFAULT_FIT: HeadFit = { top: 0.62, width: 0.7, front: 0.31, eye_y: 0.25, mouth_y: 0.07 };

/** The joints of an outfit GLB, one scene each, in this order (tools/assets/humanoid/carry.py ORDER). */
export const OUTFIT_JOINTS = ["Hips", "Head", "UpperArm_L", "LowerArm_L", "UpperArm_R", "LowerArm_R", "UpperLeg_L", "LowerLeg_L", "UpperLeg_R", "LowerLeg_R", "Chest", "Hand_L", "Hand_R", "Foot_L", "Foot_R"] as const;

/** Where something worn on a joint hangs: the model's `Fit_<joint>`, which is shaped to stretch what fits the
 * standard body to this one (tools/assets/build_races.py), or the joint itself on a character without one. */
export function hangsOn<T>(body: { getObjectByName(name: string): T | undefined }, joint: string): T | undefined {
  return body.getObjectByName(`Fit_${joint}`) ?? body.getObjectByName(joint);
}

/** A body shape: the rig's three builds (data/body_fit.json). */
export type Shape = "standard" | "wide" | "peanut";

const SHAPES: readonly Shape[] = ["standard", "wide", "peanut"];

/** One worn thing: where it goes (`slot`), which it is (`id`), its model's path, and for a fitted body item its file per shape. */
export interface Worn {
  slot: Slot;
  id: string;
  file: string;
  files?: Partial<Record<Shape, string>>;
}

/** The file name of a model path: `models/cat.glb` is `cat.glb`, the key of both tables. */
export function fileOf(model: string): string {
  return model.split("/").pop() ?? model;
}

/** The body shape of a model, from its file name's entry in the table; anything else is standard. */
export function shapeFor(shapes: Record<string, string>, model: string): Shape {
  const f = fileOf(model);
  const s = Object.prototype.hasOwnProperty.call(shapes, f) ? shapes[f] : undefined;
  return SHAPES.find((x) => x === s) ?? "standard";
}

/** The fit for a model, or the default; a table entry with a bad number is not used. */
export function fitFor(fits: Record<string, HeadFit>, model: string): HeadFit {
  const f = fits[fileOf(model)];
  const ok = f && [f.top, f.width, f.front, f.eye_y, f.mouth_y].every((n) => Number.isFinite(n));
  return ok ? f : DEFAULT_FIT;
}

/** How much a hat or a face piece grows or shrinks for this head: 0.85 to 1.35 times. */
export function headScale(fit: HeadFit): number {
  return Math.min(1.35, Math.max(0.85, fit.width / 0.62));
}

/**
 * A character with its own cap has a bare head under it (`Head_bare`) that shows when a hat is
 * worn; `bare` has the bare head's top for those. Returns that top, or undefined when the bare head
 * stays hidden (no hat, or no bare top for this model).
 */
export function bareTop(bare: Record<string, number>, model: string, hasHat: boolean): number | undefined {
  const top = bare[fileOf(model)];
  return hasHat && typeof top === "number" && Number.isFinite(top) ? top : undefined;
}

/** A thing's place: its position in the part it is added to, and its scale. */
export interface Place {
  part: "head" | "hand";
  position: [number, number, number];
  scale: number;
}

/** The place for a worn thing; `bare` is `bareTop`'s answer for this character. */
export function placeFor(item: Worn, fit: HeadFit, bare: number | undefined): Place {
  const scale = headScale(fit);
  switch (item.slot) {
    case "hat":
      // a hair's breadth into the head, so there is no gap
      return { part: "head", position: [0, (bare ?? fit.top) - 0.01, 0], scale };
    case "face": {
      // a moustache sits over the mouth, a clown's nose between the eyes and the mouth
      const y =
        item.id === "moustache"
          ? fit.mouth_y + 0.06
          : item.id === "clown"
            ? (fit.eye_y + fit.mouth_y) / 2
            : fit.eye_y;
      return { part: "head", position: [0, y, fit.front + 0.005], scale };
    }
    case "hand":
      return { part: "hand", position: [0, -0.1, 0.05], scale: 1 };
    default:
      // body, back and neck have no tuned place yet: just under the mouth, on the head's frame
      return { part: "head", position: [0, fit.mouth_y - 0.1, 0], scale };
  }
}

/** The tables as the page reads them: only entries with numbers in them, so a bad file is no table. */
export function cleanFits(raw: unknown): Record<string, HeadFit> {
  const out: Record<string, HeadFit> = {};
  if (!raw || typeof raw !== "object") return out;
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    const f = v as Partial<HeadFit> | null;
    if (f && [f.top, f.width, f.front, f.eye_y, f.mouth_y].every((n) => typeof n === "number" && Number.isFinite(n))) {
      out[k] = f as HeadFit;
    }
  }
  return out;
}

/** The shapes table as the page reads it: only entries naming a known shape are kept. */
export function cleanShapes(raw: unknown): Record<string, Shape> {
  const out: Record<string, Shape> = {};
  if (!raw || typeof raw !== "object") return out;
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    const s = SHAPES.find((x) => x === v);
    if (s) out[k] = s;
  }
  return out;
}

/** The file of a fitted body item for `shape`, or its standard file, or the item's own file. */
export function outfitFile(files: Partial<Record<Shape, string>> | undefined, shape: Shape, fallback: string): string {
  return files?.[shape] ?? files?.standard ?? fallback;
}

export function cleanBare(raw: unknown): Record<string, number> {
  const out: Record<string, number> = {};
  if (!raw || typeof raw !== "object") return out;
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === "number" && Number.isFinite(v)) out[k] = v;
  }
  return out;
}
