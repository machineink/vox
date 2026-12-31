// The Character page's logic, with no page in it: the catalogue grouped for the picker, the worn
// items as one per place, and what is sent to the directory. The directory
// checks the same rules again (one item per slot, a known model); these keep the page honest.

import type { CastMember, Catalogue, Slot, WardrobeItem } from "./api";

/** The groups the catalogue's characters are in, in the order the picker shows them. */
export const GROUPS: [string, string][] = [
  ["Main", "Vox's own"],
  ["Folk", "Folk of the realms"],
  ["Cast", "The cast"],
  ["Animals", "Animals"],
];

/** The six places something is worn, in the order they are saved and shown (ADR 0022). */
export const SLOTS: [Slot, string][] = [
  ["body", "Outfit"],
  ["hat", "Head"],
  ["face", "Face"],
  ["neck", "Neck"],
  ["back", "Back"],
  ["hand", "Hand"],
];

/** What each place holds, in a few words (the Wardrobe tab). */
export const SLOT_HINTS: Record<Slot, string> = {
  body: "Clothes on the body, arms and legs, cut to whoever wears them",
  hat: "Hats and helmets",
  face: "Glasses, masks, patches",
  neck: "Scarves, ties, collars",
  back: "Capes and packs",
  hand: "Something to hold",
};

export type Wear = Partial<Record<Slot, string>>;

/** What is being edited: the character's model and one item (or none) per slot. */
export interface Pick {
  model: string;
  wear: Wear;
  /**
   * Worn ids this editor does not know (a collection's items, as `pack:item@hash`). They stay worn
   * and are sent back as they were, so editing the rest never takes them off.
   */
  kept?: string[];
}

/** Whether an id is a collection's (`pack:item@hash`), not one of the game's own. */
export function isPackId(id: string): boolean {
  return id.includes("@");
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

/** The body of `PUT /api/character`: what is picked, then what the editor kept. */
export function saveBody(pick: Pick): { model: string; wear: string[] } {
  return { model: pick.model, wear: [...wearIds(pick.wear), ...(pick.kept ?? [])] };
}

/** What the account holds as a pick, or the first character of the catalogue with nothing worn. */
export function startingPick(
  catalogue: Catalogue,
  saved: { model: string; wear: readonly string[] } | null,
): Pick | null {
  // a collection's character is kept as it is; the catalogue does not list it
  if (saved && (catalogue.characters.some((c) => c.model === saved.model) || isPackId(saved.model))) {
    const known = new Set(catalogue.wardrobe.map((w) => w.id));
    const wear = wearFromIds(saved.wear, catalogue.wardrobe);
    // an id the editor does not know stays worn, and so does a second item in a slot it already filled
    const kept = saved.wear.filter((id) => !known.has(id));
    return kept.length > 0 ? { model: saved.model, wear, kept } : { model: saved.model, wear };
  }
  const first = catalogue.characters[0];
  return first ? { model: first.model, wear: {} } : null;
}

/** Whether two picks are the same character wearing the same things. */
export function samePick(a: Pick, b: Pick): boolean {
  return a.model === b.model && wearIds(a.wear).join() === wearIds(b.wear).join() && (a.kept ?? []).join() === (b.kept ?? []).join();
}

/** The wardrobe's label without its article: "a cowboy hat" is "cowboy hat". */
export function itemName(item: WardrobeItem): string {
  return item.label.replace(/^(a|an|the|some) /, "");
}
