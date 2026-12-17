// The Wardrobe page's logic, with no page in it: which things can be worn in each of the six places
// (the game's own and the installed collections'), what is worn now, and what is saved. Ids from
// a collection are `pack:item@hash`; the directory only accepts one for an approved pack, and a
// player's game draws it only if it has that exact pack (ADR 0022).

import type { Catalogue, LookParts, Slot } from "./api";
import { ALL_SLOTS, isPackId } from "./cast";

/** One thing that can be worn in a place. */
export interface Wearable {
  /** What is saved: a bare id for the game's own, `pack:item@hash` for a collection's. */
  id: string;
  label: string;
  /** The collection's name, or null for the game's own. */
  from: string | null;
}

/** A character a player can be: the game's own, or a collection's. */
export interface Being {
  model: string;
  label: string;
  from: string | null;
}

/** The worn id of a collection's item. */
export function packId(pack: string, item: string, hash: string): string {
  return `${pack}:${item}@${hash}`;
}

/** What can be worn in each place, the game's own first. */
export function wearables(catalogue: Catalogue, parts: readonly LookParts[]): Record<Slot, Wearable[]> {
  const out = Object.fromEntries(ALL_SLOTS.map(([slot]) => [slot, [] as Wearable[]])) as Record<Slot, Wearable[]>;
  for (const w of catalogue.wardrobe) {
    out[w.slot]?.push({ id: w.id, label: w.label.replace(/^(a|an|the|some) /, ""), from: null });
  }
  for (const p of parts) {
    for (const i of p.items) {
      const slot = i.slot as Slot;
      out[slot]?.push({ id: packId(p.id, i.id, p.hash), label: i.label.replace(/^(a|an|the|some) /, ""), from: p.name });
    }
  }
  return out;
}

/** The characters a player can pick: the catalogue's, then the collections'. */
export function beings(catalogue: Catalogue, parts: readonly LookParts[]): Being[] {
  return [
    ...catalogue.characters.map((c) => ({ model: c.model, label: c.name, from: null })),
    ...parts.flatMap((p) => p.characters.map((c) => ({ model: packId(p.id, c.id, p.hash), label: c.label, from: p.name }))),
  ];
}

/** The id worn in each place now; an id that fits no place this page knows is returned apart (it stays worn). */
export function worn(ids: readonly string[], options: Record<Slot, Wearable[]>): { bySlot: Partial<Record<Slot, string>>; unknown: string[] } {
  const bySlot: Partial<Record<Slot, string>> = {};
  const unknown: string[] = [];
  for (const id of ids) {
    const slot = ALL_SLOTS.map(([s]) => s).find((s) => options[s].some((o) => o.id === id));
    if (slot && !bySlot[slot]) bySlot[slot] = id;
    else unknown.push(id);
  }
  return { bySlot, unknown };
}

/** The body of `PUT /api/character`: in slot order, then what the page does not know. */
export function body(model: string, bySlot: Partial<Record<Slot, string>>, unknown: readonly string[]): { model: string; wear: string[] } {
  const wear = ALL_SLOTS.flatMap(([s]) => (bySlot[s] ? [bySlot[s] as string] : []));
  return { model, wear: [...wear, ...unknown] };
}

/**
 * A line saying who sees what, in plain words. Collections are drawn for players who have them;
 * everyone else sees the usual look. The web player has no collections.
 */
export function visibilityNote(wear: readonly string[], model: string): string | null {
  if (!wear.some(isPackId) && !isPackId(model)) return null;
  return "Players who have these collections see them on you. Everyone else sees your usual look, and players on the web see the built-in things only.";
}
