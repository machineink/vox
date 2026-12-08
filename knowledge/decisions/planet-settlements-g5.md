---
type: Decision
title: "Decision: Generated Settlements on the Planet, v1 (0.5.7, G5)"
description: "G5 (0.5.7): farmsteads, cabins and ruins generated per tile from the seed on levelled pads (vox_core::planet::settlements), switched by Params.settlement_permille (no planet VERSION bump, which would break 0.5.x clients), skipped on tiles made before through a runtime list vox-host keeps; the yard door raised to 2 m."
tags: [decision, planet, procgen, settlements, vox-core, vox-host, g5]
generated: { by: agent/mcp, at: "2026-12-08T08:01:14Z" }
status: stable
---

# Generated settlements, v1 (G5)

Design `docs/design/planet-settlements.md` (opus gate GO WITH CHANGES), epic `vox-2gt`, notes `docs/releases/0.5.7.md`, pictures `docs/screenshots/settlements/`.

## Decisions
- **v1 kinds**: farmstead (house and well), cabin, ruin; villages, paths, fields, barns and towers are v2. Density at `settlement_permille` 1000: about 70% of land tiles get a farmstead.
- **No planet VERSION bump.** The server rewrites tile settings to the current VERSION and 0.5.x clients refuse another (biome.rs planet_source/planet_below), silently losing biomes, plants, the clock and sky. The switch is `Params.settlement_permille` (serde default 0, byte-identical ground), on in `data/worlds/home/planet.ron`. Pads and buildings exist only in `chunk_column`/stamping, which the server runs; clients get chunks.
- **Already-made tiles**: `vox-host` writes a `settlement_skip` table in `atlas-<id>.db` on its first start (every tile made before), passes it as `Params.settlement_skip` (cap 256; above it settlements go off with a warning). New tiles get sites before anyone edits them.
- **Cross-tile**: a chunk takes the sites of every tile its columns touch, so borrowed chunks and the far field show a neighbour's buildings and the shared far cache stays deterministic (the first D3c review FAILED on this).
- **Cost**: built cells cached per site (thread-local LRU); 36-51 ms added to a 3 s tile fill.
- **Owner defaults (may veto)**: lightning and fire may burn generated buildings (a burnt building becomes stored edits and is not regenerated); players break them as ground; the yard door raised to 8 blocks (done).

## Related
- [The playtest's plan](playtest-2026-12-06-plan.md)
- [Movement feel (G4)](movement-feel-g4.md)
