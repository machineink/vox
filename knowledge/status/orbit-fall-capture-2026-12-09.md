---
type: Status
title: "Orbit Fall Frame Log, 2026-12-09: Rings Missing Above 512 m, 11,500 Ring Entities"
description: "A frame-log capture of the orbit fall (main vs the fall handover changes) found the far rings are not planned above about 512 m, so the landmass pops in at about 550 m, and that about 11,500 ring entities hold the ground to about 30 fps."
tags: [status, performance, far-field, measurement, falling]
generated: { by: agent/mcp, at: "2026-12-10T12:20:44Z" }
status: stable
---

## How

`VOX_FRAME_LOG=<csv> VOX_FRAME_WARMUP=0 VOX_FRAME_FRAMES=9000 tools/dev/witness.sh <orbit-fall.witness with a long final wait>` on a 24-thread desktop, release build, no vsync. The frame log now has `y_m`, `vy_mps`, `far_stale` and `ring_covered` columns at the end of each row (`bins/vox-client/src/measure.rs`).

## Findings

- **The rings start at about 550 m.** From the arrival over the home tile (about 2000 m) down to 551 m `far_rings` is 0, in both builds: `rings::plan` cuts the planned height to `PLAN_Y_SPAN` (4096 blocks, plus or minus 512 m) round the camera. Then the rings go from 265 to about 2,500 before landing, with a backlog of about 11,700 at landing that takes about 30 s to drain. This is the landmass popping in while falling.
- **About 11,500 ring entities on the ground, 30 to 37 fps** (both builds), against 110 to 140 fps in the air with no rings. The renderer is CPU-bound, so the ring entity count is the main cost.
- **The handover and fall lead (bead vox-p5x) helped the slow frames.** In the 45 s after the rings appear: frames over 33 ms went from 658 to 361, p95 from 50.5 to 38.4 ms; the median was about the same (30.1 vs 29.0 ms).

## Follow-ups

Bead vox-cb6 (plan the rings from the ground, keep the tile map until they are meshed) and bead vox-9qu (fewer, merged ring meshes).


# Related Concepts
- [Chunks, streaming and draw distance](../architecture/chunk-streaming-design.md): the rings, full detail and the fog's reach.
- [Far field as an octree, the rings and the march](../decisions/far-field-svo-and-raymarch.md): the rings this changes.
- [Clear air and four rings](../decisions/clear-air-and-four-rings.md): the change measured here.
