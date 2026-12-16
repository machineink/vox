//! Which shard (one vox-host process) holds a planet's tile. The same rules as vox-core's `shard`
//! module in Rust, checked against the same cases (data/shard_vectors.json). The landing tiles are
//! copied from data/shards.json: this package's tsconfig has no resolveJsonModule, so the table is
//! embedded, and shard.test.ts checks the copy against the file.

/** Each planet's landing tile, `[i, j]`, from data/shards.json. */
export const LANDING = new Map<string, readonly [number, number]>([
  ["home", [39, 154]],
  ["ember", [51, 25]],
  ["lumen", [29, 22]],
  ["moon", [0, 19]],
]);

/** World aliases and the planet each stands for, from data/shards.json (a planet's port and name). */
export const ALIASES = new Map<string, string>([
  ["7781", "home"],
  ["7782", "ember"],
  ["7785", "lumen"],
  ["7786", "moon"],
  ["home", "home"],
  ["ember", "ember"],
  ["lumen", "lumen"],
  ["moon", "moon"],
]);

const U32_MAX = 0xffffffff;

/**
 * The shard that holds the world `id`, out of `shards`, with regions `region` tiles on a side.
 *
 * Shard 0 when `shards <= 1`, and for anything that is neither a canonical tile id
 * (`atlas-<name>-<i>-<j>`) nor a planet's alias; an alias is placed as its planet's landing tile.
 * With `region` 0 a tile is placed by FNV-1a of its planet's name. Otherwise a tile whose region holds
 * its planet's landing tile is shard 0, and any other is the FNV-1a hash of `"<name>:<ri>:<rj>"`
 * modulo `shards`. A count or region outside u32 is shard 0 (the Rust function takes u32).
 */
export function shardOf(id: string, shards: number, region: number): number {
  if (!isU32(shards) || shards <= 1 || !isU32(region)) return 0;
  const planet = ALIASES.get(id);
  const at = planet === undefined ? undefined : LANDING.get(planet);
  if (planet !== undefined && at) return place(planet, at[0], at[1], shards, region);
  const tile = parseTile(id);
  if (!tile) return 0;
  return place(tile.name, tile.i, tile.j, shards, region);
}

function place(name: string, i: number, j: number, shards: number, region: number): number {
  if (region === 0) return fnv1a32(name) % shards;
  const here = regionOf(i, j, region);
  const landing = LANDING.get(name);
  if (landing) {
    const there = regionOf(landing[0], landing[1], region);
    if (there[0] === here[0] && there[1] === here[1]) return 0;
  }
  return fnv1a32(`${name}:${here[0]}:${here[1]}`) % shards;
}

/**
 * The shard for a request path: `/w/<seg>/...` names its world by `<seg>` (an alias such as `7781`
 * goes with its planet's landing tile). Any other path is shard 0.
 */
export function shardOfPath(path: string, shards: number, region: number): number {
  const m = /^\/w\/([^/]+)(?:\/|$)/.exec(path);
  return shardOf(m?.[1] ?? "", shards, region);
}

function isU32(n: number): boolean {
  return Number.isInteger(n) && n >= 0 && n <= U32_MAX;
}

/** The region of tile `(i, j)` (`region` is never 0 here). */
function regionOf(i: number, j: number, region: number): [number, number] {
  return [Math.floor(i / region), Math.floor(j / region)];
}

/** The name and `(i, j)` of a canonical tile id. The name is `[a-z0-9]+`; an index is decimal, no leading zero. */
function parseTile(id: string): { name: string; i: number; j: number } | undefined {
  const parts = id.split("-");
  if (parts.length !== 4 || parts[0] !== "atlas") return undefined;
  const [, name = "", a = "", b = ""] = parts;
  if (!/^[a-z0-9]+$/.test(name)) return undefined;
  const i = parseIndex(a);
  const j = parseIndex(b);
  if (i === undefined || j === undefined) return undefined;
  return { name, i, j };
}

function parseIndex(s: string): number | undefined {
  if (!/^(0|[1-9][0-9]*)$/.test(s)) return undefined;
  const n = Number(s);
  return n <= U32_MAX ? n : undefined;
}

/** FNV-1a, 32-bit, over the string's bytes (the names are ASCII, so its code units are the bytes). */
function fnv1a32(s: string): number {
  let h = 0x811c9dc5;
  for (let k = 0; k < s.length; k++) {
    h ^= s.charCodeAt(k);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}
