---
type: Status
title: "Orbit Fall Frame Log, 2026-12-09: Rings Missing Above 512 m, 11,500 Ring Entities"
description: "A frame-log capture of the orbit fall (main vs the fall handover changes) found the far rings are not planned above about 512 m, so the landmass pops in at about 550 m, and that about 11,500 ring entities hold the ground to about 30 fps."
tags: [status, performance, far-field, measurement, falling]
generated: { by: agent/mcp, at: "2026-12-10T20:05:26Z" }
status: stable
---

## How

`VOX_FRAME_LOG=<csv> VOX_FRAME_WARMUP=0 VOX_FRAME_FRAMES=9000 tools/dev/witness.sh <orbit-fall.witness with a long final wait>` on a 24-thread desktop, release build, no vsync. The frame log has `y_m`, `vy_mps`, `far_stale`, `ring_covered`, `far_planned` and `far_missing` at the end of each row (`bins/vox-client/src/measure.rs`). The planet's clock follows the wall clock, so runs made at different hours differ in light and in GPU time; compare the ring columns, not the ground frame rate, across runs.

## Findings (first capture)

- **The rings started at about 550 m.** From the arrival over the home tile (about 2000 m) down to 551 m `far_rings` was 0: `rings::plan` cut the planned heights to `PLAN_Y_SPAN` (4096 blocks) round the camera. The rings then went from 265 to about 2,500 before landing, with a backlog of about 11,700 at landing that took about 30 s to drain. This was the landmass popping in while falling.
- **About 11,500 ring entities on the ground, 30 to 37 fps** (both builds), against 110 to 140 fps in the air with no rings. The renderer is CPU-bound, so the ring entity count is the main cost (bead vox-9qu).
- **The handover and fall lead (bead vox-p5x) helped the slow frames.** In the 45 s after the rings appear: frames over 33 ms went from 658 to 361, p95 from 50.5 to 38.4 ms; the median was about the same (30.1 vs 29.0 ms).

## vox-cb6, built and measured (2026-12-10)

- **Planned from the ground** (`rings::plan_window` with `FarStore::occupied_range`): the rings start at about 1,650 m instead of 551 m, first the coarsest level, and keep up (almost nothing missing) down to about 500 m. The finer levels only reach the ground in the last 500 m (their bands are by 3D distance), so most of the about 11,500 rings are still planned then: up to about 9,000 missing at landing.
- **The map held while rings are missing** (`outdoors::tile_map_weight_with`, `FarStats::missing`): the sky's planet map fills the holes until under a quarter of the planned rings are missing. Not yet looked at on screen.
- **Twice the ring jobs on the desktop** (`far_rings::ring_jobs_most`): jobs are collected once a frame, so at 30 fps the slots, not the 8 ms budget (about 1 ms used), limited the rings to about 20 a frame. With twice the jobs: all rings built 16 s after landing instead of 32 s, the map's hold ending at 10 s instead of 28 s; the p95 frame in the 30 s after landing rose from 41.8 to 51.5 ms (median the same, 31.5 ms).
- **Full detail is now the slower half:** about 5,000 chunks still wait to be meshed 20 s after landing, in both runs; the rings stand in for them (the handover).

## Follow-ups

Bead vox-9qu (fewer, merged ring meshes); the chunks' own meshing after a landing (the same once-a-frame collection limits it).

# Related Concepts
- [Chunks, streaming and draw distance](../architecture/chunk-streaming-design.md): the rings, full detail and the fog's reach.
- [Far field as an octree, the rings and the march](../decisions/far-field-svo-and-raymarch.md): the rings this changes.
- [Clear air and four rings](../decisions/clear-air-and-four-rings.md): the change measured here.
