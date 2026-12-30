---
type: Term
id: term-instance
title: Instance
description: An instance is a private, temporary copy of a world, usually a dungeon for one party. It keeps nothing on disk and ends after an hour or when left empty.
tags:
  - term
  - dungeon
  - instance
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1640-L1730"
    title: Making and reusing a party's instance
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L295-L320"
    title: What the host holds for instances
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L323-L336"
    title: Defaults
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L156-L197"
    title: Templates, entry and lockout
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L23-L31"
    title: Instances of released worlds
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L909-L936"
    title: What a dungeon's copy starts from
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L62-L62"
    title: RAID_LENGTH is 3600 s
links:
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-portal
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

An **instance** is a world started from a template and locked to one party. The template is a level or world folder; a generated dungeon also gets a seed from the instance id.[^s1][^s4][^s6]

# Rules

| Rule | Value |
| --- | --- |
| Id | `<template>-<12 hex digits>` |
| Lifetime | 1 hour |
| Thrown away when empty for | 5 minutes |
| New copies per party | 3 an hour (default) |
| Players | 8 |
| Instances per host | 50 |

[^s1][^s3][^s7]

- Only the party that owns it can get a ticket in.[^s4]
- A party comes back to the same copy while the host still has it. After that it gets a fresh one, which counts against the hourly limit.[^s1]
- It lives in memory and saves no blocks.[^s2][^s4]

# Other uses

The same mechanism runs sessions of a released world from a pinned snapshot.[^s5]

# Not the same as

A [world](term-world.md) that is kept, or a [tile](term-tile.md), which is permanent and shared.

[^s1]: [Making and reusing a party's instance](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1640-L1730)
[^s2]: [What the host holds for instances](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L295-L320)
[^s3]: [Defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L323-L336)
[^s4]: [Templates, entry and lockout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L156-L197)
[^s5]: [Instances of released worlds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L23-L31)
[^s6]: [What a dungeon's copy starts from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L909-L936)
[^s7]: [RAID_LENGTH is 3600 s](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L62-L62)

## Related

- relates-to: [Dungeons and instances](../game/dungeons-and-instances.md)
- relates-to: [World](term-world.md)
- relates-to: [Portal](term-portal.md)
