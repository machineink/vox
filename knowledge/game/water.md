---
type: Game System
id: water
title: Water
description: Water holds eight levels per cell and flows on the server, down then sideways, never up. Seas, rivers and lakes are endless sources; water players place is finite.
tags:
  - water
  - simulation
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/flow.rs#L1-L29"
    title: Flow rules module
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L79-L150"
    title: Levels and movement
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L150-L210"
    title: Evaporation, rain, caps, plots, sources
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L222-L250"
    title: Storage and wire
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/water.rs#L1-L16"
    title: Server sweep and awake cap
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L179-L186"
    title: Flags
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/water.rs#L1-L2"
    title: Drawing
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L1-L25"
    title: Status and summary
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/building.md#L37-L49"
    title: Player guide
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L40-L78"
    title: No swimming, and the non-goals
links:
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: dark-sea
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: circuits-and-reactions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# The model

A cell is a `source` (plain `water`, always full) or flowing water with 1 to 8 eighths (`water_1` to `water_8`). Levels are block ids, so they are saved and sent like any block.[^s2][^s4] Players place one full cell of finite water (`water_8`); only editors place sources.[^s2]

# How it moves

Two passes each 500 ms tick, bottom up.[^s2][^s3]

1. Down, one cell a pass (about 1 m/s).
2. Sideways, when supported, towards lower neighbours.
3. Never up: two pools joined low do not level out.

[^s2]

The pass is a pure integer function, so the same input gives the same result.[^s1] A source on flat ground spreads about seven cells.[^s2]

# Sea, rain and drying

Seas, lakes and rivers are generated sources, which cost nothing until something near them changes. Thin films dry. Rain of 2 mm/h or more tops up open flowing water but never starts any. Water does not flow into a plot from outside it.[^s3]

# Limits

At most 2,048 cells a pass (`--water-cap`), 1,024 changes a tick and 32,768 awake cells; the rest wait. `--water off` stops flow.[^s3][^s5][^s6][^s9]

# Drawing and what is missing

The client draws depth colour, foam, flow ripples and the surface from below.[^s8][^s7] There is no swimming (water only slows a fall), no lava, no pressure rule and no flow across a tile edge.[^s10]

[^s1]: [Flow rules module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/flow.rs#L1-L29)
[^s2]: [Levels and movement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L79-L150)
[^s3]: [Evaporation, rain, caps, plots, sources](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L150-L210)
[^s4]: [Storage and wire](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L222-L250)
[^s5]: [Server sweep and awake cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/water.rs#L1-L16)
[^s6]: [Flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L179-L186)
[^s7]: [Drawing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/water.rs#L1-L2)
[^s8]: [Status and summary](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L1-L25)
[^s9]: [Player guide](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/building.md#L37-L49)
[^s10]: [No swimming, and the non-goals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/water.md#L40-L78)

## Related

- part-of: [vox-server](../programs/vox-server.md)
- relates-to: [Weather](weather.md)
- relates-to: [The Dark Sea](../worlds/dark-sea.md)
- relates-to: [Circuits and reactions](circuits-and-reactions.md)
- relates-to: [Drawing a world](../systems/world-rendering.md)
- relates-to: [Planet generator](../systems/planet-generator.md)
