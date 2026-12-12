// The character editor's logic, with no page in it: the catalogue grouped for the picker, the worn
// items as one per slot, what is sent to the directory, and the wizard's steps. The directory
// checks the same rules again (one item per slot, a known model); these keep the page honest.

import type { CastMember, Catalogue, Slot, WardrobeItem } from "./api";

/** The groups the catalogue's characters are in, in the order the picker shows them. */
export const GROUPS: [string, string][] = [
  ["Main", "Vox's own"],
  ["Cast", "The cast"],
  ["Animals", "Animals"],
];

/** The wardrobe's slots, in the order they are saved and shown. */
export const SLOTS: [Slot, string][] = [
  ["hat", "On your head"],
  ["face", "On your face"],
  ["hand", "In your hand"],
];

export type Wear = Partial<Record<Slot, string>>;

/** What is being edited: the character's model and one item (or none) per slot. */
export interface Pick {
  model: string;
  wear: Wear;
}

/** Characters grouped by family, in catalogue order: a character without one is a family of one. */
export type Family = [CastMember, ...CastMember[]];

export function familiesOf(characters: CastMember[]): Family[] {
  const by = new Map<string, Family>();
  for (const c of characters) {
    const key = c.family ?? c.model;
    const family = by.get(key);
    if (family) family.push(c);
    else by.set(key, [c]);
  }
  return [...by.values()];
}

/** The family a model is in, if the catalogue has it. */
export function familyOf(catalogue: Catalogue, model: string): Family | undefined {
  return familiesOf(catalogue.characters).find((f) => f.some((c) => c.model === model));
}

/** The worn items as one per slot; an id the wardrobe lacks is dropped, a second in a slot too. */
export function wearFromIds(ids: readonly string[], wardrobe: readonly WardrobeItem[]): Wear {
  const wear: Wear = {};
  for (const id of ids) {
    const item = wardrobe.find((w) => w.id === id);
    if (item && !wear[item.slot]) wear[item.slot] = id;
  }
  return wear;
}

/** The ids to send: in slot order, none for an empty slot. */
export function wearIds(wear: Wear): string[] {
  return SLOTS.flatMap(([slot]) => (wear[slot] ? [wear[slot] as string] : []));
}

/** The body of `PUT /api/character`. */
export function saveBody(pick: Pick): { model: string; wear: string[] } {
  return { model: pick.model, wear: wearIds(pick.wear) };
}

/** What the account holds as a pick, or the first character of the catalogue with nothing worn. */
export function startingPick(
  catalogue: Catalogue,
  saved: { model: string; wear: readonly string[] } | null,
): Pick | null {
  if (saved && catalogue.characters.some((c) => c.model === saved.model)) {
    return { model: saved.model, wear: wearFromIds(saved.wear, catalogue.wardrobe) };
  }
  const first = catalogue.characters[0];
  return first ? { model: first.model, wear: {} } : null;
}

/** Whether two picks are the same character wearing the same things. */
export function samePick(a: Pick, b: Pick): boolean {
  return a.model === b.model && wearIds(a.wear).join() === wearIds(b.wear).join();
}

/** The steps of the new-character wizard. "outfit" is left out for a character with one outfit. */
export type Step = "who" | "outfit" | "wear" | "review";

export function stepsFor(catalogue: Catalogue, model: string): Step[] {
  const outfits = (familyOf(catalogue, model)?.length ?? 1) > 1;
  return outfits ? ["who", "outfit", "wear", "review"] : ["who", "wear", "review"];
}

/** The step after or before `step` for this pick; the ends stay where they are. */
export function moveStep(catalogue: Catalogue, model: string, step: Step, by: 1 | -1): Step {
  const steps = stepsFor(catalogue, model);
  const at = steps.indexOf(step);
  if (at < 0) return "who";
  return steps[Math.min(steps.length - 1, Math.max(0, at + by))] ?? "who";
}

/** The wardrobe's label without its article: "a cowboy hat" is "cowboy hat". */
export function itemName(item: WardrobeItem): string {
  return item.label.replace(/^(a|an|the|some) /, "");
}
