---
type: Architecture
title: "World Lighting and Post-Processing As Built (vox-client, 0.4.3)"
description: "What lights a world on screen today: one shadowed sun or moon to 70 m, twelve shadowless pooled point lights, authored ambient plus a CPU sky cube, vertex corner occlusion, exposure, grade, bloom and defocus, by quality level; light parts 0 and 1 built, part 2 (a sky and block light field) designed."
tags: [architecture, rendering, light, shaders, vox-world, vox-client, quality]
generated: { by: agent/mcp, at: "2026-12-06T03:16:57Z" }
status: draft
stale_after: 2027-02-04
---

# World Lighting and Post-Processing As Built

Read from code on 2026-12-05 (`main` at `f3912f87`); line numbers drift. The avatar app's studio light is a separate thing, in `architecture/rendering-and-output`.

## Lights
- **Key:** one directional sun or moon; illuminance and colour from the sky (`crates/vox-world/src/outdoors.rs:1653-1660`). Three cascades, first bound 7 m, maximum 70 m (`:1639-1645`). Full detail reaches 128 m, so 70 to 128 m and all far rings are unshadowed. No shadows at Low.
- **Local:** a pool of 12 point lights without shadows for the nearest fires, lamps and prop lights within 40 m, re-picked every 0.4 s (`outdoors.rs:1846-1883`). They pass through walls.
- **Ambient:** `GlobalAmbientLight` plus, on desktop only, a 64 px sky cube drawn on the CPU every 6 s as the environment map (`outdoors.rs:1754-1778`; `env_maps: !cfg!(wasm32)`, `bins/vox-client/src/lib.rs:294`). Authored values after light part 0: earth `250 + 550 * smooth(0, 0.5, altitude)`, sea 220, islands 350.
- **Baked:** vertex corner occlusion only (four levels, one block of reach, `crates/vox-world/src/blocks.rs:1282-1289`) and a sky-open-top bit. No sky light or block light field.

## Camera
TonyMcMapface; exposure follows the sky's fill within 2 EV; a colour grade per sky style; bloom above 1.6, additive; a gaussian near defocus (`bins/vox-client/src/lib.rs:538-566`, light part 1). Anti-aliasing is Bevy's default 4x MSAA at every level, because no `Msaa` is set. `DistanceFog` always; `VolumetricFog` with a baked 3D density at High and only when foggy.

## By level
- **Low:** no HDR, bloom, grade, defocus, shadows or bevel.
- **Medium:** no volumetric fog. The browser's default; so the browser does run HDR, bloom, grade and defocus, though comments at `lib.rs:586` say otherwise.
- **High:** the desktop default.
- **Browser:** no environment map, 64 m view, 256 px textures. **Mobile:** 32 m, 128 px, two rings.

## Materials
CC0 photo texture arrays at 512, 256 or 128 px with full mip chains, sampled with explicit gradients (`assets/shaders/block.wesl:262`); samplers are plain trilinear (no anisotropy). Parallax (14 steps), normal maps, relief and puddles in `block.wesl`; the far rings use the same material.

## Measured (quoted, not re-measured)
Islands on a Radeon 890M: 14.4 ms mean frame, 1.9 ms GPU opaque pass, so CPU-bound (`docs/design/teardown-look-and-light.md`).

## Designed, not built
Light part 2 (`docs/design/light.md`): a server-sent 4+4-bit sky and block light field at protocol 18, with a per-tick cell budget; beads under `vox-lo1`.

# Related Concepts
- [Rendering, Cameras and Outputs (Avatar App)](rendering-and-output.md): The avatar app's studio light, the better-lit counterpart.
- [Weather Simulation](weather-simulation.md): The sky and weather that set the sun, ambient and fog.
