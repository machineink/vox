---
type: System
id: lighting-and-post
title: Lighting and post-processing
description: One shadowed sun or moon, twelve shadowless point lights, a server-computed sky and block light field, and exposure, grade, bloom and near defocus that depend on the quality level.
tags:
  - rendering
  - light
  - shaders
  - quality
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1-L44"
    title: Sky styles and what the sky drives
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L560-L650"
    title: Planet moons and moonlight
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2298-L2345"
    title: Picking the point lights
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2025-L2035"
    title: The point light pool
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lighting.rs#L75-L120"
    title: Relighting on the world thread
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L100-L128"
    title: Shadow cascades per camera mode
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L55-L67"
    title: Cascades per device
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/light.rs#L1-L7"
    title: The light field
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/light.rs#L1-L45"
    title: Server lighting by view
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L514-L540"
    title: How the shader uses cell light
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1762-L1831"
    title: Exposure and colour grade
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L765-L855"
    title: Camera post-processing
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L536-L617"
    title: Quality level defaults and auto step-down
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L709-L730"
    title: What to watch once players are on it
  - id: s13
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/world-lighting-and-post.md
    title: Older note, 2026-12-05
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L482-L482"
    title: No environment map in the browser
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2075-L2082"
    title: Flat ambient light in its place
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2220-L2221"
    title: The sky map is drawn only where enabled
  - id: s21
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L76-L76"
    title: The number of point lights
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: light-in-three-parts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: world-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: sky-clouds-and-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Lights

- **Key light:** one directional sun or moon. Its colour and strength come from the world's sky.[^s1][^s9] On a planet, the brightest moon that is up takes over when it gives more than the sun.[^s2]
- **Point lights:** a pool of 12, with no shadows, for the nearest fires, lamps and prop lights within 40 m. It is re-picked every 0.4 s.[^s3][^s14][^s21]
- **Sky fill:** the same sky is drawn into an environment map, so the whole sky lights glass, metal and water.[^s1] The browser has no sky environment map. It uses flat ambient light instead, so glass, metal and water do not reflect the sky there.[^s18][^s19][^s20]

# Shadows

From above, two cascades end just past the ground on screen and are refitted as you zoom. First person and behind the head reach 70 m, with three cascades at High and two at Medium.[^s4] Browsers and phones use 1024 px maps. In the view from above, browsers, phones and the Steam Deck use one cascade.[^s5]

# The light field

Every cell has a sky light and a block light level, each 0 to 15.[^s6] The server lights chunk columns on a separate thread, only inside players' view radius. A chunk with no light reads as open sky.[^s7] Relighting after an edit, fill or build runs on the world thread, a bounded amount each tick.[^s15] The block shader takes the larger of the sunlit colour scaled by sky light and a warm block light, then adds glow.[^s8] The far field is not lit by it.[^s12]

# Camera

The world camera uses TonyMcMapface tonemapping.[^s10] Exposure follows the sky's ambient light within 2 EV of noon, and each sky style has a mild colour grade.[^s9] Bloom has a threshold of 1.6, so mostly glowing materials bloom. A weak near defocus is focused at 12 m.[^s10]

| level | HDR, bloom, grade, defocus |
| --- | --- |
| Low | none |
| Medium, High | on; defocus only where the device profile allows |

[^s10]

The browser starts at Medium, the Steam Deck at Medium with automatic step-down, and other desktops at High. A software graphics adapter is capped at Low. "Auto" steps down when frame rate stays low.[^s11]

# Older notes

A note from 2026-12-05 described the light field as designed and not built, and shadows fixed at 70 m. Both have changed.[^s13][^s7][^s4]

# Not checked

No measurement of the light field's memory with several players on a live planet world was found. The design asks for it to be watched.[^s12]

[^s1]: [Sky styles and what the sky drives](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1-L44)
[^s2]: [Planet moons and moonlight](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L560-L650)
[^s3]: [Picking the point lights](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2298-L2345)
[^s14]: [The point light pool](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2025-L2035)
[^s15]: [Relighting on the world thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lighting.rs#L75-L120)
[^s4]: [Shadow cascades per camera mode](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L100-L128)
[^s5]: [Cascades per device](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L55-L67)
[^s6]: [The light field](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/light.rs#L1-L7)
[^s7]: [Server lighting by view](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/light.rs#L1-L45)
[^s8]: [How the shader uses cell light](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L514-L540)
[^s9]: [Exposure and colour grade](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1762-L1831)
[^s10]: [Camera post-processing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L765-L855)
[^s11]: [Quality level defaults and auto step-down](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L536-L617)
[^s12]: [What to watch once players are on it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L709-L730)
[^s13]: [Older note, 2026-12-05](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/world-lighting-and-post.md)
[^s18]: [No environment map in the browser](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L482-L482)
[^s19]: [Flat ambient light in its place](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2075-L2082)
[^s20]: [The sky map is drawn only where enabled](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2220-L2221)
[^s21]: [The number of point lights](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L76-L76)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- implements: [Light in three parts](../decisions/light-in-three-parts.md)
- relates-to: [Drawing a world](world-rendering.md)
- relates-to: [Sky, clouds and the station](sky-clouds-and-station.md)
- relates-to: [Weather](../game/weather.md)
