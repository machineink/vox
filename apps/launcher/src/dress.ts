// The collection ids the Character page saves, and the note on who sees a look that wears one.
// Ids from a collection are `pack:item@hash`; the directory only accepts one for an approved pack,
// and a player's game draws it only if it has that exact pack (ADR 0022). What can be worn where,
// and the saved pick, are in cast.ts and Character.tsx.

import { isPackId } from "./cast";

/** The worn id of a collection's item. */
export function packId(pack: string, item: string, hash: string): string {
  return `${pack}:${item}@${hash}`;
}

/**
 * A line saying who sees what, in plain words. Collections are drawn for players who have them;
 * everyone else sees the usual look. The web player has no collections.
 */
export function visibilityNote(wear: readonly string[], model: string): string | null {
  if (!wear.some(isPackId) && !isPackId(model)) return null;
  return "Players who have these collections see them on you. Everyone else sees your usual look, and players on the web see the built-in things only.";
}
