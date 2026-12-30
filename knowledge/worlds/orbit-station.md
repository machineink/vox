---
type: World
id: orbit-station
title: Orbit
description: Orbit is a station world 250 km above Home and the hub between planets. Its gates lead to Home, Ember, Lumen, the Moon and the Dark Sea; jumping off falls to Home.
tags:
  - world
  - travel
  - station
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L1-L7"
    title: Orbit's description and bounds
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L183-L240"
    title: The way down, falling and the planet below
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L241-L312"
    title: The five gates and the waypoint
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L377-L400"
    title: Going off the bottom of a world
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/sky-station.md#L3-L25"
    title: The station in Home's sky
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L807"
    title: The orbit fall and its production run
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L54-L55"
    title: Orbit runs on port 7784
links:
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: planet-ember
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: planet-lumen
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: planet-moon
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: dark-sea
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: derived-from
    to: adr-0004-seamless-transitions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: sky-clouds-and-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A station with a Hub under a glass dome, a truss with solar wings, a ring corridor called the Wheel (Greenhouse, Commons, Observatory, Quarters), a docked lander and a freighter. Black sky and hard sunlight. It is built by `tools/assets/build_orbit.py`.[^s1]

# Gates

| Gate | Leads to |
| --- | --- |
| Planet Gate | [Home](planet-home.md)'s yard (`:7781`) |
| Ember Gate | the Islands on [Ember](planet-ember.md) (`:7782`) |
| Down Gate | [the Dark Sea](dark-sea.md) (`:7783`) |
| Pale Gate | the Circle on [Lumen](planet-lumen.md) (`:7785`) |
| Lander's cabin | [the Moon](planet-moon.md) (`:7786`) |

[^s1][^s3]

# The fall to Home

Off the station you fall at 9.81 m/s2 up to 120 m/s. The floor of the world is 8 km down (`y -32064` blocks). At the bottom you cross to Home's landing tile, over the same spot, 2 km up (`y 8000`), still falling.[^s1][^s2][^s4]

A scripted witness made this fall on vox.fail on release 0.5.2 (2026-12-06).[^s6] It has not been rechecked for this note.

# Also

Home draws Orbit in its sky as a moving station; that is a picture, not the world itself.[^s5] vox-host runs `orbit@7784`.[^s7]

[^s1]: [Orbit's description and bounds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L1-L7)
[^s2]: [The way down, falling and the planet below](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L183-L240)
[^s3]: [The five gates and the waypoint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L241-L312)
[^s4]: [Going off the bottom of a world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L377-L400)
[^s5]: [The station in Home's sky](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/sky-station.md#L3-L25)
[^s6]: [The orbit fall and its production run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L807)
[^s7]: [Orbit runs on port 7784](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L54-L55)

## Related

- leads-to: [Home](planet-home.md)
- leads-to: [Ember](planet-ember.md)
- leads-to: [Lumen](planet-lumen.md)
- leads-to: [The Moon](planet-moon.md)
- leads-to: [The Dark Sea](dark-sea.md)
- implements: [ADR 0004: Seamless transitions](../decisions/adr-0004-seamless-transitions.md)
- part-of: [vox.fail production](../services/vox-fail.md)
- relates-to: [Sky, clouds and the station](../systems/sky-clouds-and-station.md)
