// The bag's logic, with no page in it (the Character page's Inventory tab, Loadout.tsx): where a
// thing can go, moving it there, and the arrangement sent back. The world's host checks the same
// rules again (vox-server's bag.rs): the hand takes only a tool, an item is in one place.

import type { Bag, BagItem } from "../../api/types";

/** A place in the bag: a bag slot, the hand, or a belt slot. */
export type Place = { in: "bag"; at: number } | { in: "hand" } | { in: "belt"; at: number };

/** What sits at a place. */
export function at(bag: Bag, p: Place): BagItem | null {
  if (p.in === "hand") return bag.hand;
  return (p.in === "bag" ? bag.slots[p.at] : bag.belt[p.at]) ?? null;
}

function put(bag: Bag, p: Place, v: BagItem | null): Bag {
  if (p.in === "hand") return { ...bag, hand: v };
  if (p.in === "bag") return { ...bag, slots: bag.slots.map((x, i) => (i === p.at ? v : x)) };
  return { ...bag, belt: bag.belt.map((x, i) => (i === p.at ? v : x)) };
}

export function samePlace(a: Place | null, b: Place | null): boolean {
  return !!a && !!b && a.in === b.in && (a.in === "hand" || a.at === (b as { at: number }).at);
}

/**
 * Swaps what is at two places. Refused, with the reason, when a thing that is not a tool would go
 * in the hand; nothing to move is no change.
 */
export function move(bag: Bag, from: Place, to: Place): { bag: Bag } | { refused: string } {
  const a = at(bag, from);
  const b = at(bag, to);
  if (!a || samePlace(from, to)) return { bag };
  if (to.in === "hand" && a.group !== "tool") return { refused: `${a.name} is not a tool: put it on the belt instead.` };
  if (from.in === "hand" && b && b.group !== "tool") return { refused: `${b.name} is not a tool, so it can't go in your hand.` };
  return { bag: put(put(bag, from, b), to, a) };
}

/** The first empty bag slot, or -1. */
export function firstFree(bag: Bag): number {
  return bag.slots.findIndex((x) => x === null);
}

/** What `PUT /api/inventory/bag` takes: item ids by place. */
export function layoutOf(bag: Bag): { slots: (string | null)[]; hand: string | null; belt: (string | null)[] } {
  return { slots: bag.slots.map((x) => x?.id ?? null), hand: bag.hand?.id ?? null, belt: bag.belt.map((x) => x?.id ?? null) };
}

/** Whether two bags are arranged the same. */
export function sameLayout(a: Bag, b: Bag): boolean {
  return JSON.stringify(layoutOf(a)) === JSON.stringify(layoutOf(b));
}

/** What everything in the bag is worth, in copper coins. */
export function worth(bag: Bag): number {
  return [...bag.slots, ...bag.belt, bag.hand, ...bag.loose].reduce((s, x) => s + (x ? x.count * x.value : 0), 0);
}
