---
type: Game System
id: weather
title: Weather
description: The server simulates a small grid of air and sends keyframes; on planet tiles it follows the planet's sky. It drives fog, rain, snow, wind, puddles and lightning fires.
tags:
  - weather
  - simulation
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/weather.rs#L1-L52"
    title: The simulation
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/weather.rs#L105-L126"
    title: Climate presets
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/sky.rs#L1-L12"
    title: Planet weather as a function
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L171-L186"
    title: Server stepping and keyframes
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L1100-L1101"
    title: Step and keyframe intervals
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L775-L800"
    title: Lightning
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lightning.rs#L7-L16"
    title: Lightning limits
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ground-relief.md#L1-L22"
    title: Relief and puddles
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ground-relief.md#L116-L130"
    title: Puddles as built
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/relief.rs#L1-L22"
    title: The relief function
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/relief.rs#L46-L54"
    title: A world's relief version is checked
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L162-L205"
    title: The shader's copy of the relief function
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ground-relief.md#L166-L174"
    title: Open questions on relief
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/weather.rs#L18-L32"
    title: A world with no weather
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Sound effects are real CC0 recordings
links:
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: fire-snow-and-block-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: lighting-and-post
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: biomes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: sky-clouds-and-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# The simulation

A grid of air cells (8 m across, 5 m tall, 32 × 10 × 32 by default) holds temperature, vapour, cloud and fog water, rain and wind. Convection above the 50 m grid is worked out separately to give cumulus and showers. It is deterministic: the same climate, start and steps give the same weather.[^s1]

The server steps it every 0.5 s and sends a keyframe every 15 s; clients run it between keyframes. A busy server skips keyframes but keeps the clock.[^s4][^s5][^s1]

A level picks a preset: clear, haze, mist, fog, luminous, rain, storm, windy or snow.[^s2] A world with `"weather": "none"` has no air.[^s14]

# Planet tiles

The planet's large weather (season, time of day, moving highs and lows) is a pure function of place and time, so server, client and orbit view agree.[^s3] A tile's grid has open edges and is pulled to that sky.[^s1]

# Lightning

On a planet tile, strikes follow the sky's lightning rate, at most 2 a second. A strike lights the top block of a column if that block can burn and is not in a plot. Players within 64 m are told at most every 10 s. It needs fire and weather on.[^s6][^s7]

# Puddles and relief

Natural ground has shallow dips, a function of seed, place and material, so nothing is stored.[^s8][^s10] Rain fills them at a game's pace (2 mm/h in about four minutes) and they dry in about fifteen on a mild day. Soft ground drinks more than paving.[^s9]

The dips are drawn only, per pixel. Meshes and collision stay flat; geometric dips are not built.[^s8]

The relief function exists twice: in `vox_core::relief` and as `relief_depth` in `block.wesl`, with bit-for-bit the same lattice hashes. Change both together. A different function needs a new `relief::VERSION`, because it changes how every world with relief looks; a world asking for another version gets no relief.[^s10][^s11][^s12]

Still open: whether 6 cm is the right deepest dip, whether puddles do anything such as splash sounds (they must be [real CC0 recordings](../constraints/real-sound-recordings.md)), whether players can change relief, and whether snow fills the dips first.[^s13][^s15]

[^s1]: [The simulation](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/weather.rs#L1-L52)
[^s2]: [Climate presets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/weather.rs#L105-L126)
[^s3]: [Planet weather as a function](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/sky.rs#L1-L12)
[^s4]: [Server stepping and keyframes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L171-L186)
[^s5]: [Step and keyframe intervals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L1100-L1101)
[^s6]: [Lightning](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L775-L800)
[^s7]: [Lightning limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lightning.rs#L7-L16)
[^s8]: [Relief and puddles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ground-relief.md#L1-L22)
[^s9]: [Puddles as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ground-relief.md#L116-L130)
[^s10]: [The relief function](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/relief.rs#L1-L22)
[^s11]: [A world's relief version is checked](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/relief.rs#L46-L54)
[^s12]: [The shader's copy of the relief function](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L162-L205)
[^s13]: [Open questions on relief](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ground-relief.md#L166-L174)
[^s14]: [A world with no weather](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/weather.rs#L18-L32)
[^s15]: [Sound effects are real CC0 recordings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)

## Related

- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [Fire, snow and block state](fire-snow-and-block-state.md)
- relates-to: [Lighting and post-processing](../systems/lighting-and-post.md)
- relates-to: [Biomes](biomes.md)
- relates-to: [Sky, clouds and the station](../systems/sky-clouds-and-station.md)
- part-of: [vox-core](../crates/vox-core.md)
