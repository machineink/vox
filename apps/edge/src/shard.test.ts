import { describe, expect, test } from "bun:test";
import { ALIASES, LANDING, shardOf, shardOfPath } from "./shard";

const dataDir = new URL("../../../data/", import.meta.url);

type Vector = { id: string; shards: number; region: number; shard: number };

describe("shardOf", () => {
  test("every shared vector in data/shard_vectors.json holds", async () => {
    const cases = (await Bun.file(new URL("shard_vectors.json", dataDir)).json()) as Vector[];
    expect(cases.length).toBeGreaterThanOrEqual(20);
    for (const c of cases) {
      expect([c.id, shardOf(c.id, c.shards, c.region)]).toEqual([c.id, c.shard]);
    }
  });

  test("one shard, or no shards, is shard 0", () => {
    expect(shardOf("atlas-earth-3-7", 1, 16)).toBe(0);
    expect(shardOf("atlas-earth-3-7", 0, 16)).toBe(0);
  });

  test("the embedded landing table is the one in data/shards.json", async () => {
    const landing = (await Bun.file(new URL("shards.json", dataDir)).json()).landing as Record<string, number[]>;
    expect(Object.fromEntries(LANDING) as Record<string, readonly number[]>).toEqual(landing);
    const aliases = (await Bun.file(new URL("shards.json", dataDir)).json()).aliases as Record<string, string>;
    expect(Object.fromEntries(ALIASES)).toEqual(aliases);
  });

  test("a landing tile is shard 0 whatever the count", () => {
    expect(shardOf("atlas-home-39-154", 4, 16)).toBe(0);
    expect(shardOf("atlas-ember-51-25", 4, 16)).toBe(0);
  });

  test("malformed ids are shard 0", () => {
    for (const id of ["atlas-home-1", "atlas-home--1-2", "atlas-Home-1-2", "atlas-home-99999999999-1", "atlas-home-+1-0", "atlas-home-01-0", "7781", ""]) {
      expect(shardOf(id, 4, 16)).toBe(0);
    }
  });
});

describe("shardOfPath", () => {
  test("a world's path is its id's shard", () => {
    expect(shardOfPath("/w/atlas-earth-3-7/ws", 4, 16)).toBe(shardOf("atlas-earth-3-7", 4, 16));
    expect(shardOfPath("/w/atlas-moon-40-19", 4, 16)).toBe(1);
  });

  test("an alias and any other path are shard 0", () => {
    expect(shardOfPath("/w/7781/ws", 4, 16)).toBe(0);
    expect(shardOfPath("/api/worlds", 4, 16)).toBe(0);
    expect(shardOfPath("/", 4, 16)).toBe(0);
    expect(shardOfPath("/w//ws", 4, 16)).toBe(0);
  });
});
