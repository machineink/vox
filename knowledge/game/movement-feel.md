---
type: Game System
id: movement-feel
title: Movement feel
description: Current walk, run, fly, jump and acceleration numbers, shared by client and server, with what slows you and the server's speed limits.
tags:
  - movement
  - client
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L20-L52"
    title: Walk numbers
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/feel.rs#L1-L27"
    title: Overrides for playtests
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L14-L43"
    title: Server limits and falling defaults
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/body.rs#L54-L57"
    title: Player size and step
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/plants.rs#L22-L26"
    title: Cover and crown slowdowns
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L70-L74"
    title: Biome slowdown floor
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L6-L22"
    title: Keys
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.6.md
    title: Numbers before 0.5.6
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json#L2"
    title: What a biome's speed applies to
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json#L66"
    title: A biome speed of 0.75
links:
  - rel: derived-from
    to: movement-feel-g4
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: client-prediction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: controls-and-camera
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: biomes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Numbers

| Thing | Value |
| --- | --- |
| Walk / run (Sprint, Left Ctrl) | 4.5 / 7.5 m/s[^s1][^s7] |
| Fly sideways / up and down | 9 / 8 m/s[^s1] |
| Jump height | 0.9 m[^s1] |
| Acceleration / deceleration on the ground | 40 / 60 m/s²[^s1] |
| In the air | 35% of those rates[^s1] |
| Turn rate | 25 a second[^s1] |
| Fastest sinking in water | 4 m/s[^s1] |
| Player box | 0.6 m wide, 1.8 m tall, eyes 1.6 m[^s4] |
| Step up without jumping | 0.525 m[^s4] |
| Gravity / terminal fall (default) | 22 m/s² / 60 m/s; a world may change them[^s3] |

The walk step is in `vox-core`, so the client's prediction and the server's replay use one rule, at 60 steps a second.[^s1] 0.5.6 raised walk from 3.2, run from 6 and fly from 7 m/s.[^s8]

# What slows you

Small plant cover keeps 90% of your speed and tree crowns 60%.[^s5] A biome's natural ground slows you, but never below 90%, even where the biome data says 0.75.[^s6][^s9][^s10]

# Limits

The server's move check allows 11 m/s sideways, 9 m/s up and 70 m/s down.[^s3] Speeds in the client must stay inside it.[^s2]

# Playtesting

The desktop client reads `VOX_FEEL_<NAME>` once at start (`WALK`, `RUN`, `FLY`, `FLY_UP`, `JUMP`, `TURN`, `ACCEL`, `DECEL`). Values are clamped to 10 m/s on the ground and 8 m/s up; the browser always uses the defaults. The file's header comment states older clamps (10.5 and 8.5).[^s2]

[^s1]: [Walk numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L20-L52)
[^s2]: [Overrides for playtests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/feel.rs#L1-L27)
[^s3]: [Server limits and falling defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L14-L43)
[^s4]: [Player size and step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/body.rs#L54-L57)
[^s5]: [Cover and crown slowdowns](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/plants.rs#L22-L26)
[^s6]: [Biome slowdown floor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L70-L74)
[^s7]: [Keys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L6-L22)
[^s8]: [Numbers before 0.5.6](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.6.md)
[^s9]: [What a biome's speed applies to](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json#L2)
[^s10]: [A biome speed of 0.75](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json#L66)

## Related

- implements: [Movement feel in 0.5.6](../decisions/movement-feel-g4.md)
- relates-to: [Server-authoritative movement](../systems/authoritative-movement.md)
- relates-to: [Client prediction](../systems/client-prediction.md)
- relates-to: [Controls and camera](../systems/controls-and-camera.md)
- relates-to: [Biomes](biomes.md)
- part-of: [vox-core](../crates/vox-core.md)
