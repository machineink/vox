---
type: Decision
title: "Decision: Vox's Light in Three Parts, and Lighting by View Rather Than by World"
description: "All three parts of Vox's light ship in 0.5.0 (authored values, exposure and grade, and the sky and block light field). The field lights the columns players can see after a whole-world pass measured 17,453 chunks, 5.7 GB and no finish in seven minutes on a planet tile; it costs about 1 ms a frame."
tags: [decision, light, rendering, vox-core, protocol, performance]
generated: { by: agent/mcp, at: "2026-12-06T16:04:58Z" }
status: stable
---

## What was decided

Vox's light ships in three parts, all of them in **0.5.0**: the authored values, the grading and framing pass, and the sky and block light field. The field's **shape changed once, on a measurement**, and that is the part worth remembering.

### Part 0, the authored values (PR #101)

The islands' ambient fill 1600 -> 350 and the sea's 900 -> 220; the planet's fill becomes `250 + 550 * smooth(0, 0.5, alt)` (800 at noon, 294 at 5 degrees, 250 at night); the yard's hour 16.5 -> 17.6 with cloud 0.45 -> 0.25; a bluer noon zenith and a warmer horizon; biome fog tints x1.25. An art-director review found the nominally dark worlds were filled brighter than a sunny afternoon.

### Part 1, grading and framing (PRs #102, #104, #106)

`outdoors::exposure_ev100` per sky (noon keeps Bevy's default, dusk and night stopped down, +/-2 stops, Limbo exempt); `ColorGrading` per `Style`; bloom confined to emissive materials; a near defocus. 39 colour tints and 13 glass and ice tiles pulled 15% towards their own luminance; the anchors the design wanted already existed (`obsidian_dark` 0.011, `tile_white` 0.939).

### Part 2, the light field (PR #118)

Each cell keeps a sky level and a block level. The server computes them, sends them with the chunks (`ToClient::ChunkLight`, protocol 18, appended), the mesher packs them into the vertex and `block.wesl` draws `max(sky * daylight, block)`. Zones go to format 3 (1 and 2 still read).

**The lit set is the players' view, not the world.** The first build lit every chunk a world holds, and a planet tile defeated it: 17,453 chunks against a `LIGHT_MAX_CHUNKS` cap of 8,192, so it refused to run at all; with the cap raised it reached 5.7 GB without finishing in seven minutes. The unit of work is now a **column of chunks** (sky light needs what is above), queued nearest first from the streaming radius, evicted with the chunk under `interest::KEEP_BEYOND` hysteresis, and lit on a worker thread. A column lists its already-lit neighbours for `spread` only — never for the passes, which reset the levels of what they are given and would erase a third column's contribution.

Measured, release, Radeon 890M iGPU:

| | before | after |
| --- | --- | --- |
| one planet column | 15.1 ms | 9.2 ms |
| a 128 m view radius (1,089 columns) | 16.4 s | 9.0 s |

| | main | with light |
| --- | --- | --- |
| frame, islands, 600 frames | 15.37 ms | 16.39 ms (+1.02) |
| GPU main opaque | 2.41 ms | 2.88 ms |
| server RSS, planet tile, 1 player | 1,226 MB | 1,137 MB (no measurable change) |
| cold start, Limbo seed | 0.85 s | 0.81 s |

### Rules that came out of it

- **Nothing about light runs on the world thread.** Columns are lit on a worker; the per-tick cell budget (`LIGHT_CELLS_PER_TICK` 4,096) is for edits; a settled fill's light sends are paced at `LIGHT_SENDS_PER_TICK` (16) chunks a tick. The two outages of 2026-12-04 were unbounded world-thread work and this feature twice came close to repeating it.
- **A face takes the light of the air in front of it**, not its own cell: light stops at a blocking cell, so a wall lit from itself draws black.
- **A block's `glow` is not a light level.** It says how brightly a face burns (fire, the brightest, is 8); it is scaled by `LIGHT_PER_GLOW` = 15/8 so the brightest block fills the nibble.
- **A settled fill sends whole chunks, not cell batches.** A chunk's light blob is 1,354-2,580 bytes and a `LightChange` is at most 11, so a chunk is worth 120-230 changed cells, and `vox_core::light` reports moved chunks rather than cells anyway. `ToClient::Light` stays in the protocol, unused by the server.
- **Old worlds are not lit on read**: an unlit chunk is served open (sky 15, block 0), which reads as slightly too bright and settling rather than dark and brightening.

### The practice lesson, which is the important one

Every bead of part 2 passed a sonnet review and the whole workspace was green **while the feature did nothing**: the server refused to light a planet tile, so a cave looked exactly as before. Nothing tested the join of the pieces. `tools/test/light_test.py` now runs a real server and the real client against a level with two sealed rooms and judges the pixels; it fails on main and passes with light. Measured both ways: a sealed room is 66.6 on main and 38.7 with light; the same room with a lamp is 93.7 and 79.0. The sealed room is the discriminating case, because the lamp's own face glows whatever the light field does.

Rejected: raising the chunk cap (5.7 GB, does not finish); lighting per zone as zones load (a zone is up to 2,048 chunks, still too large for one job); computing light on the client (faces merge on light, so a drifting client value would re-mesh walls).

# Related Concepts
- [vox-world: Drawing a World (Blocks, Sky, Portals, Players)](../architecture/vox-world.md): where the light reaches the vertex and the shader
- [Render Hot Path](../status/render-hot-path.md): the measured meshing costs this adds a millisecond to
- [Design: Chunk Streaming](../architecture/chunk-streaming-design.md): the streaming radius that now decides which columns are lit
- [Current State of main](../status/current-state.md): the release this lands in
