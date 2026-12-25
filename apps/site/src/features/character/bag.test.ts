// The bag's logic (bag.ts): moving things between the bag, the hand and the belt, and what is sent.

import { describe, expect, test } from "bun:test";
import type { Bag, BagItem } from "../../api/types";
import { firstFree, layoutOf, move, sameLayout, worth } from "./bag";

const axe: BagItem = { id: "axe", name: "Axe", group: "tool", stack: 1, value: 30, count: 1 };
const bread: BagItem = { id: "bread", name: "Bread", group: "food", stack: 32, value: 5, count: 6 };
const bag: Bag = { coins: 100, slots: [axe, bread, null, null], hand: null, belt: [null, null, null, null], loose: [] };

describe("the bag", () => {
  test("a tool goes in the hand; food does not", () => {
    const r = move(bag, { in: "bag", at: 0 }, { in: "hand" });
    expect("bag" in r && r.bag.hand?.id).toBe("axe");
    expect("bag" in r && r.bag.slots[0]).toBeNull();
    const no = move(bag, { in: "bag", at: 1 }, { in: "hand" });
    expect("refused" in no && no.refused).toContain("not a tool");
  });

  test("moving onto something swaps the two", () => {
    const r = move(bag, { in: "bag", at: 0 }, { in: "bag", at: 1 });
    expect("bag" in r && r.bag.slots.map((x) => x?.id ?? null)).toEqual(["bread", "axe", null, null]);
  });

  test("the belt takes anything", () => {
    const r = move(bag, { in: "bag", at: 1 }, { in: "belt", at: 2 });
    expect("bag" in r && layoutOf(r.bag).belt).toEqual([null, null, "bread", null]);
  });

  test("the layout, the first free slot, sameness and worth", () => {
    expect(layoutOf(bag)).toEqual({ slots: ["axe", "bread", null, null], hand: null, belt: [null, null, null, null] });
    expect(firstFree(bag)).toBe(2);
    expect(sameLayout(bag, { ...bag })).toBe(true);
    expect(worth(bag)).toBe(30 + 30);
  });
});
