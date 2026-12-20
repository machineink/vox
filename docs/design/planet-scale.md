# Planet scale: Earth-size worlds, baking, placed content (proposed)

Decision record: [ADR 0024](../decisions/0024-planet-scale.md). Status: proposed, 2026-12-19.
Nothing here is built. Realms and identity: [realms-and-identity.md](realms-and-identity.md).
Measurements behind the rendering parts: [audit-2026-12-19-engine-rendering.md](audit-2026-12-19-engine-rendering.md).

The rule throughout: **the engine supports it; each realm chooses whether to use it.**

## 1. Where the planet is today

| Fact | Where |
| --- | --- |
| A tile is 1,024 blocks (256 m) across; blocks are 0.25 m | `crates/vox-core/src/terrain.rs:18`, `vox_core::BLOCK_M` |
| Home is 200 x 200 tiles (about 51 x 51 km), wrapping east to west | `data/worlds/home/world.ron:3`, `:184` |
| Each side is capped at 100,000 tiles | `crates/vox-core/src/planet/mod.rs:460` |
| One coarse map, at most about 2,048 cells a side, carries plates, erosion, rivers, lakes, climate | `planet/mod.rs:24-25`, `planet/map.rs` |
| Ground is generated on every open; only edits are stored | ADR 0008 |
| Each tile is one world on one thread; shards split regions of tiles across hosts | `bins/vox-host/src/shard.rs`, `vox_core::shard` |
| Settlements are planned per tile, each inside one tile, 32 blocks clear of its edge | `planet/settlements/mod.rs:27` |
| Positions on the wire and in meshes are tile-local `f32` | `vox-core::wire`, `vox-core::body` |

Earth is about 40,075 km round: about 156,500 tiles round and 78,000 from pole to pole, about 12
billion tiles. Map-block coordinates at Earth size (about 160 million blocks round) still fit
`i32`; "or larger" does not.

## 2. Coordinates

- Map-block coordinates in generation, addressing, tile ids and shards become `i64`.
- Bodies, the wire and meshes stay local to a tile or region, in `f32`. No whole-planet floats, ever.
- The size cap rises to what `i64` addressing and the tile id format allow; the tile id parser
  (`terrain.rs`, 6 digits a side today) widens.

## 3. Hierarchical generation

| Level | Cell | Carries | Built |
| --- | --- | --- | --- |
| Global map | about 20 km at Earth size (today's grid) | plates, continents, climate zones, great rivers | once, at start |
| Regional map | a few hundred metres | refined erosion, rivers, lakes, coasts, ranges; constrained at its edges by the global map's heights and flow so neighbours agree | on demand, cached |
| Tile layers | blocks | landforms, caves, cover, settlements, sites, placed content | per chunk, as now |

Integer-only and deterministic, as now. The planet `VERSION` rises once for this.

## 4. Regions as the server's unit

- A world thread owns a **region** (default 8 x 8 tiles, 2 km; configurable). Crossing a 256 m tile
  stays inside one thread; only region borders are crossings, about 64 times rarer.
- Neighbour links, edge ghosts and the warm ring (built) serve region borders.
- **Channels:** a crowded region runs parallel copies through the instance machinery
  (`vox-host --instances`); the realm assigns new arrivals.
- **Storage:** one SQLite database per region (edits, entities, world-scope state); cold regions
  stream to an S3-compatible store and sleep.
- **Shards:** the static region hash stays the default; a realm may keep a region-to-host table to
  move hot regions. Optional.

## 5. Ground sources

| Source | What the client gets | Use |
| --- | --- | --- |
| Client-generated | the zone's generator version and hash; its edits | default once the spike holds; least bandwidth and server CPU |
| Server-generated | chunks, as today | fallback; old clients; weak devices |
| Baked | stored zone blobs (`vox-format`) by hash | hand-shaped land, placed content, frozen worlds |

Stored zones (baked or edited) always win. A mismatch between a client's generated hash and the
server's falls back to sending the zone. Light: the server's light pass either runs on the client
too or light keeps streaming; the spike decides.

**The spike (first):** time chunk generation natively and in wasm on the reference machines;
check byte-identical output across x86-64, ARM64 and wasm32; measure what a join and a walk send
with client-side ground. Its numbers decide the default.

## 6. Baking

`vox-host --bake <world> [--region <bounds>] [--out <folder or s3 url>]`, or a `vox-bake` binary.

- **Estimate first:** tiles, CPU time and storage from a measured sample; refuses past a limit
  unless forced.
- **Region jobs:** idempotent, resumable, parallel across machines into one bucket.
- **Coarse far tiles separately:** a whole planet's horizon is cheap to bake even where full
  detail is not.
- **Freezing:** a baked zone ignores later generator versions.

Order of magnitude, from the repo's numbers (a far-tile column about 7 s of CPU,
`docs/design/load-performance.md`; a busy tile's far encodings 1 to 2.5 MB,
`bins/vox-server/src/far.rs:72`). Estimates until a bake of Home is measured:

| Planet | Tiles | CPU at 7 s a tile | Storage at 0.1 to 2.5 MB a tile |
| --- | --- | --- | --- |
| Home (51 x 51 km) | 40,000 | about 78 CPU-hours | 4 to 100 GB |
| A continent (2,000 x 2,000 km) | about 61 million | about 13 CPU-years | 6 to 150 TB |
| Earth | about 12 billion | about 2,700 CPU-years | 1 to 30 PB |

Guidance (not a rule): bake where people play; let the client generate the wilderness.

## 7. Placed content: cities and city-states

- **A template package** (a signed pack part): blocks as zone blobs; entities (NPCs, shops,
  portals, waypoints, quest givers, campaign entrances); laws and zones; a footprint and ground
  policy (pad height, blend, water routing); anchors (gates, road ends).
- **Made three ways, one output:** built by hand in a workshop world and saved; generated offline
  (the town layouts Grid, Radial, Organic grown into districts, walls and markets); generated then
  edited.
- **A placement manifest per planet:**

  ```
  cities: [
    (template: "pack:<hash>/capital", at: (tile: (1200, 3400), offset: (0, 0)), rotate: 90, seed: 7,
     state: "Ardent League"),
  ]
  ```

  Read at the regional level: flatten and blend, keep rivers out of walls, plan roads and
  waypoints between gates. The zones under a placement are served as baked.
- **Multi-tile sites:** lift the one-tile rule for placed templates.
- **City-states are territory:** a capital, the settlements in its area (the planner fills them
  in its banners and rules), its laws, factions, NPCs and economy.
- **Touched land:** a placement over stored edits refuses unless forced; forcing snapshots first.

## 8. Generated content

Sites from the seed per region: dungeon and campaign entrances, settlements, camps, resource
nodes, waypoint shrines, roads. Each has a density that can be 0. Identical on every host.

## 9. Rendering at planet scale

- Top-down: no far field; draw distance fitted to the zoom (measured: on Home's ground the far
  field takes a Diablo frame from 14.0 to 28.1 ms; audit section 4).
- First person: a coarse horizon from the client's own generator (and baked far tiles where
  edited), replacing the far-ring entities.
- Planet size does not change the client's cost; the view does.

## 10. Frozen

The orbit fall, the sky station, re-entry and orbit views, the far march and the 64-tree's GPU
use, ADR 0021's probes. Kept buildable; no new work.

## 11. Build order

1. The client-side generation spike; a measured bake of Home.
2. `i64` map coordinates; the wider size cap and tile ids.
3. Regions as the world thread's unit; region storage.
4. The regional generation layer.
5. Ground sources per zone and the hash check; client-side ground.
6. The bake tool.
7. Placed templates: multi-tile sites, the manifest, blending, roads.
8. City-states as territory.
9. Channels for hot regions.
