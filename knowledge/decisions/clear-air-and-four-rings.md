---
type: Decision
title: "Clear Air Over the Planet, a Haze Setting, and Four Far Rings"
description: "After a playtest found the draw distance short, the planet's exponential haze became clear air with fog only over the far field's last 40 per cent (Detail::haze brings the haze back, thinned), and desktop clients and worlds went to four far rings (2 km)."
tags: [decision, fog, far-field, draw-distance, vox-world, vox-server]
generated: { by: agent/mcp, at: "2026-12-10T12:20:44Z" }
status: stable
---

## Context

A playtest found the draw distance short on a laptop. The planet tile size (256 m) is not the limit: on a planet, far tiles are wanted across the whole map (`vox-server` `far_bounds`). The limit was the haze: Earth's look had visibility 520 m by day and 260 m at night with `FogFalloff::from_visibility` (exponential, about 68 per cent fog at 200 m), times the biome's haze factor, under the far field's reach (1024 m desktop, 512 m browser).

## Decision

- `Detail::haze` (`--far-haze`, `VOX_FAR_HAZE`, settings.toml `[graphics.far] haze`, the launcher's Haze switch), off by default. Off: `outdoors::earth_falloff` draws linear fog from `EDGE_START` (0.6) of the visibility to the visibility, so the air is clear and the fog only hides the far field's edge and its coarsest cells. On: the old exponential haze.
- In the game (a `Detail` present) the Earth look's visibility is multiplied by `EARTH_HAZE_THIN` (6) before the reach cap. The avatar app (no `Detail`) keeps the authored haze.
- The reach cap (`fog_visibility`) uses the view the world granted (`WorldClient::view_now`), not the device's own numbers, so a world granting fewer rings does not show the far field's edge.
- Storm and blizzard visibility (`visibility_factor`) applies after the cap, and in clear-air mode also pulls the fog's start in, so bad weather still reads as murky air. Under water the exponential fog stays.
- Desktop and High profiles ask for four rings (`lod_rings: 4`; 2048 m at 128 m); `vox-server`'s `view_rings` default is 4. Browser stays at 3 and phone at 2.

## Costs and open points

- The fourth ring is most of the far tiles a planet tile builds per player; builds past a world's bounds are seconds of CPU each (`far::builds_at_once`), so watch the container's CPU after deploy and lower `--view-rings` if needed.
- Clearer air makes the far-ring popping seen while falling more visible (LOD bands by 3D distance, ring-1 cells dropped before their chunks arrive, `hide_far_chunks` switching at once).
- Not yet looked at on screen: the change was checked by tests only.


# Related Concepts
- [Chunks, streaming and draw distance](../architecture/chunk-streaming-design.md): the rings, full detail and the fog's reach.
- [Far field as an octree, the rings and the march](../decisions/far-field-svo-and-raymarch.md): the rings this changes.
- [Orbit fall frame log, 2026-12-09](../status/orbit-fall-capture-2026-12-09.md): the measurement after this change.
