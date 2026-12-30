---
type: Decision
id: adr-0008-the-planet-and-limbo
title: "ADR 0008: The planet, Limbo, and worlds as files"
description: "ADR 0008, accepted and built: the yard became Home, a generated planet of 256 m tiles; worlds became RON folders; the Void became Limbo. Limbo now sends you straight to the yard, not via orbit."
tags:
  - decision
  - adr
  - planet
  - limbo
  - weather
  - world-format
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L1-L43"
    title: ADR 0008, status and context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L45-L116"
    title: Planet, edges, weather, worlds as files
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L118-L144"
    title: Limbo, spawning and the fall
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L146-L170"
    title: Options and consequences
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L185"
    title: Home today
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L191-L203"
    title: Limbo's respawn settings
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L197-L246"
    title: As built across edges
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L393-L412"
    title: Limbo as built
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-edges.md#L270-L275"
    title: Editing across an edge is refused
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/sky.rs#L1-L60"
    title: The planet weather trait
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L1-L12"
    title: ADR 0024 header
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L30-L65"
    title: Cube sphere and regions
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L41-L41"
    title: The port Home runs on
links:
  - rel: relates-to
    to: adr-0004-seamless-transitions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Dated 2026-12-02, accepted and built the same day.[^s1]

- The yard became `home`, a planet of 200 × 200 generated tiles of 256 m (51.2 km), wrapping east to west. Only edits are stored, and the hand-built yard is its first place.[^s2]
- A tile shows its neighbours' generated ground, and swaps edits within 32 m of the shared edge.[^s2]
- Weather has two layers: planet weather as a pure function of seed, time and position, and a local simulation per tile.[^s2]
- Worlds are RON files with binary blocks.[^s2]
- The Void became **Limbo**, a white waiting place before you spawn, no longer the hub.[^s3]
- The fall from orbit lands on the planet, not the sea. This amends [ADR 0004](adr-0004-seamless-transitions.md).[^s3]

# Why

The owner asked for a world at planet scale under the orbit station, with seasons and storms, a view across tile edges and no more JSON worlds, and set the Void's role as the place you wait before respawning.[^s1]

# Alternatives

Rejected: one 60 km world, a true sphere (for then), edge views only from a running neighbour, and keeping JSON levels. A stepped global weather simulation was deferred.[^s4]

# Today

Built.

- Home is 200 × 200 tiles.[^s5]
- Edits past 32 m and players across the edge, left out of the decision, were built later.[^s7] Editing across the line is still refused.[^s9]
- Planet weather sits behind a trait, so a simulation could replace the formula.[^s10]
- Respawn points are a stub. Limbo names one destination: the yard on Home, after 5 s on request or 60 s automatically.[^s6][^s8][^s13] The record says a player with no respawn point goes to the orbit station and falls.[^s3] That is not what the settings do now.[^s6]

[ADR 0024](adr-0024-planet-scale.md), still proposed, amends the size cap, the server unit and the fall's status,[^s11] and plans a cube-sphere globe. Planets already made keep the wrapped cylinder.[^s12]

[^s1]: [ADR 0008, status and context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L1-L43)
[^s2]: [Planet, edges, weather, worlds as files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L45-L116)
[^s3]: [Limbo, spawning and the fall](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L118-L144)
[^s4]: [Options and consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0008-the-planet-and-limbo.md#L146-L170)
[^s5]: [Home today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L185)
[^s6]: [Limbo's respawn settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L191-L203)
[^s7]: [As built across edges](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L197-L246)
[^s8]: [Limbo as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L393-L412)
[^s9]: [Editing across an edge is refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-edges.md#L270-L275)
[^s10]: [The planet weather trait](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/sky.rs#L1-L60)
[^s11]: [ADR 0024 header](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L1-L12)
[^s12]: [Cube sphere and regions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L30-L65)
[^s13]: [The port Home runs on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L41-L41)

## Related

- amends: [ADR 0004: Seamless transitions](adr-0004-seamless-transitions.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [Limbo](../worlds/limbo.md)
- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [World folder (world.ron)](../formats/world-folder.md)
- relates-to: [Weather](../game/weather.md)
- relates-to: [ADR 0024: Planet scale](adr-0024-planet-scale.md)
