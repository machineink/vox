---
type: Decision
id: clear-air-and-four-rings
title: Clear air and four far rings
description: The planet's haze became clear air with fog over only the last 40 per cent of the view, and desktop went to four far rings (about 2 km). A haze setting brings back the old kind of fog, but thinner.
tags:
  - fog
  - far-field
  - draw-distance
  - rendering
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/clear-air-and-four-rings.md
    title: "Old note: context, decision and costs"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1714-L1738"
    title: Haze thinning and the fog's shape
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L108-L136"
    title: "Desktop profile: four rings, haze off"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L28-L29"
    title: The server's view radius and rings flags
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L406-L423"
    title: No far rings in the view from above
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L182-L260"
    title: Browser and phone ring counts
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2249-L2265"
    title: The reach cap follows the view granted
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L81-L98"
    title: The view from above is the default camera
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L147-L150"
    title: "High profile: four rings"
links:
  - rel: relates-to
    to: far-field-octree-and-raymarch
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: lighting-and-post
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: streaming-by-view
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Over a planet the game draws clear air. Fog is linear and starts at 60 per cent of the visibility, so it only hides the far field's edge and coarsest cells.[^s2] The authored haze distance is multiplied by 6 before the view cap.[^s2][^s7]

| Profile | Far rings |
| --- | --- |
| Desktop and High | 4[^s3][^s9] |
| Browser | 3[^s6] |
| Phone | 2[^s6] |

A world server grants four rings by default.[^s4] With a 128 m view that reaches about 2 km.[^s3]

A `haze` setting, off by default, brings back fog that thickens from the camera out, still thinned six times.[^s2][^s3][^s7] Vox Stream keeps the authored haze.[^s2]

# Why

A playtest on a laptop found the draw distance short. The limit was the haze, about 68 per cent fog at 200 m, not the far field, which already reached further.[^s1]

# Today

The fog cap follows the view the world actually granted, so a world with fewer rings does not show the far field's edge.[^s7]

These rings apply to the first-person cameras. In the view from above, which is now the default, the far rings are off and the fog ends at the view radius round the player.[^s5][^s7][^s8]

# Known costs

The old note records that the fourth ring is most of the far tiles a planet tile builds per player, that clearer air makes ring popping easier to see while falling, and that the change was checked by tests only, not on screen.[^s1]

[^s1]: [Old note: context, decision and costs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/clear-air-and-four-rings.md)
[^s2]: [Haze thinning and the fog's shape](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L1714-L1738)
[^s3]: [Desktop profile: four rings, haze off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L108-L136)
[^s4]: [The server's view radius and rings flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L28-L29)
[^s5]: [No far rings in the view from above](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L406-L423)
[^s6]: [Browser and phone ring counts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L182-L260)
[^s7]: [The reach cap follows the view granted](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L2249-L2265)
[^s8]: [The view from above is the default camera](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L81-L98)
[^s9]: [High profile: four rings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L147-L150)

## Related

- relates-to: [Far field: octree rings, and the ray march](far-field-octree-and-raymarch.md)
- relates-to: [Far field](../systems/far-field.md)
- relates-to: [Lighting and post-processing](../systems/lighting-and-post.md)
- relates-to: [Streaming by view radius](streaming-by-view.md)
