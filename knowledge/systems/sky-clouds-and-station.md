---
type: System
id: sky-clouds-and-station
title: Sky, clouds and the station
description: "The shader sky: cloud deck, storms and lightning, modelled moons and drawn tides, the Orbit station overhead, and the sky that changes with altitude on the fall from Orbit."
tags:
  - rendering
  - sky
  - weather
  - planets
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1-L44"
    title: Sky styles and the altitude sky
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/clouds.md
    title: Clouds and storms
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors/storm.rs#L1-L50"
    title: Storm level and lightning
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/moons.md
    title: Moons, phases and tides
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/planet.ron#L25-L31"
    title: Tempest's moons
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/sky-station.md
    title: The station in the sky
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L47-L59"
    title: Home's station
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L154-L177"
    title: The descent from Orbit
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L185-L215"
    title: Orbit's falling and edge
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/sky.wesl#L1-L1"
    title: The dome that follows the camera
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json#L21-L21"
    title: Port 7781 is Home
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: lighting-and-post
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: orbit-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: dark-sea
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What draws it

The sky is a shader on a dome that follows the camera. A world picks a style: earth, Limbo, islands, sea or orbit. On a planet the clock comes from wall time and the place.[^s1][^s10]

# Clouds and storms

The earth sky has a marched cumulus deck 1.4 to 3.0 km up, with cirrus above. A storm gathers it into cells, grows thunderheads to 9 km and flashes lightning. The flashes are client-side only; the server's lightning strikes are rolled separately. There is no thunder sound.[^s2][^s3]

| quality | march | profiles |
| --- | --- | --- |
| 0 | flat layer | phone |
| 1 | 12 steps | browser, Deck |
| 2 | 22 steps | desktop |
| 3 | 32 steps | high |

Cloud shadows fall on blocks only, on desktop and high. The design says the cloud cost was not measured on a real GPU.[^s2]

# Moons and tides

A planet can list moons with their periods, tilts and tides. Phase, place and tide are pure functions of planet time, so nothing is sent. At night the brightest moon that is up lights the ground.[^s4] Tempest lists two, Lantern and Ember.[^s5] The tide is drawn, not simulated: water blocks do not change, so you still swim over uncovered flats.[^s4]

# The station and the fall

Home's planet names one station, Orbit: 250 km up, passing once every 720 s.[^s7] It is drawn in the sky shader, lit by the sun until the planet's shadow takes it.[^s6]

In the Orbit world a fall of 32,000 blocks (8 km) shows a true altitude from 250 km down to 2 km on a log scale.[^s8] The world's down edge then leads to the yard on Home.[^s9][^s11] The sky follows: orbit look above 100 km, earth look below 20 km, a blend between, a re-entry glow, and the planet's own map drawn below.[^s1]

[^s1]: [Sky styles and the altitude sky](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1-L44)
[^s2]: [Clouds and storms](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/clouds.md)
[^s3]: [Storm level and lightning](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors/storm.rs#L1-L50)
[^s4]: [Moons, phases and tides](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/moons.md)
[^s5]: [Tempest's moons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/planet.ron#L25-L31)
[^s6]: [The station in the sky](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/sky-station.md)
[^s7]: [Home's station](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L47-L59)
[^s8]: [The descent from Orbit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L154-L177)
[^s9]: [Orbit's falling and edge](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L185-L215)
[^s10]: [The dome that follows the camera](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/sky.wesl#L1-L1)
[^s11]: [Port 7781 is Home](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json#L21-L21)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- relates-to: [Lighting and post-processing](lighting-and-post.md)
- relates-to: [Weather](../game/weather.md)
- relates-to: [Orbit](../worlds/orbit-station.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [The Dark Sea](../worlds/dark-sea.md)
