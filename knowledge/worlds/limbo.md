---
type: World
id: limbo
title: Limbo
description: The white, empty world you wait in before you spawn and return to after death. It was the Void, keeps port 7780 and is always running.
tags:
  - world
  - spawn
  - respawn
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L1-L7"
    title: Limbo's name, description and bounds
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L183-L207"
    title: "Limbo's settings: no building, respawn target and timers"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L62-L160"
    title: Sending to Limbo, the automatic respawn, death, no damage in Limbo
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L202-L232"
    title: The Respawn message
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L345-L353"
    title: A fall out of the world goes to Limbo
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L19-L31"
    title: Limbo is kept running and named as the Limbo address
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L396-L404"
    title: Limbo still answers to the old id void
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L96"
    title: The client's default world is port 7780
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L202-L213"
    title: The Void is a place on Lumen
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L393-L411"
    title: Limbo as designed and as built, with respawn points a stub
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/controls.rs#L687-L696"
    title: The client's own return to the start after a fall
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1007-L1011"
    title: The server's fall test needs a Limbo
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L39"
    title: Limbo is the world on port 7780
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L12-L15"
    title: Idle stop and --keep
links:
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: derived-from
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: health-and-damage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Limbo is an endless white space. Floor and sky are the same white and nothing stands in it: it has no doorways and no other entities. It spans 102,400 blocks (25.6 km) each way. Building is off.[^s1][^s2]

The desktop client joins it when no `--world` is given (`wss://vox.fail/w/7780/ws`).[^s8][^s13]

# Who arrives

- A player who dies or asks to respawn is sent to Limbo, in worlds where the host names one with `--limbo`.[^s3][^s4] So is one the server sees 64 blocks under such a world's floor.[^s5][^s12]
- The client, though, puts a walking player who drops 40 blocks (10 m) under the floor back at the start itself, before that line.[^s11] Read from the code, a fall with it should not reach Limbo; this was not run.[^s11][^s12]
- Without a Limbo, a player who dies or asks to respawn goes to that world's spawn.[^s3][^s4]

# Leaving

| Setting | Value |
| --- | --- |
| Destination | `:7781`, Home's yard, at (0, 21, 19)[^s2] |
| Earliest Respawn | 5 s after joining[^s2][^s4] |
| Automatic respawn | 60 s after joining, asked once[^s2][^s3] |

Respawn points are not built: everyone goes to the address in Limbo's settings.[^s2][^s10]

# Running

vox-host keeps `limbo` running (`--keep limbo`) while other worlds stop when idle.[^s6][^s14] It also answers to the old id `void`, a name kept "for one release" in the code and still there.[^s7] Limbo never hurts, whatever its settings say.[^s3]

The old Void scene is a different thing: it is now the first place on [Lumen](planet-lumen.md). See [Side and test worlds](test-and-side-worlds.md).[^s9]

[^s1]: [Limbo's name, description and bounds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L1-L7)
[^s2]: [Limbo's settings: no building, respawn target and timers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L183-L207)
[^s3]: [Sending to Limbo, the automatic respawn, death, no damage in Limbo](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L62-L160)
[^s4]: [The Respawn message](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L202-L232)
[^s5]: [A fall out of the world goes to Limbo](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L345-L353)
[^s6]: [Limbo is kept running and named as the Limbo address](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L19-L31)
[^s7]: [Limbo still answers to the old id void](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L396-L404)
[^s8]: [The client's default world is port 7780](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L96)
[^s9]: [The Void is a place on Lumen](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L202-L213)
[^s10]: [Limbo as designed and as built, with respawn points a stub](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L393-L411)
[^s11]: [The client's own return to the start after a fall](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/controls.rs#L687-L696)
[^s12]: [The server's fall test needs a Limbo](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1007-L1011)
[^s13]: [Limbo is the world on port 7780](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L39)
[^s14]: [Idle stop and --keep](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L12-L15)

## Related

- leads-to: [Home](planet-home.md)
- implements: [ADR 0008: The planet, Limbo, and worlds as files](../decisions/adr-0008-the-planet-and-limbo.md)
- part-of: [vox.fail production](../services/vox-fail.md)
- relates-to: [Health and damage](../game/health-and-damage.md)
