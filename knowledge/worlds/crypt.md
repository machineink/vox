---
type: Dungeon
id: crypt
title: The Crypt (hand-built)
description: "The hand-built Crypt: a roofless stone hall each raid party gets its own copy of, won by reaching the altar. No monsters. Entered from the gate near Home's yard."
tags:
  - dungeon
  - instance
  - raid
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/dungeons/crypt.json#L1-L84"
    title: The hall and its floor, its way out and the altar trigger
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/dungeons/crypt.scripts/altar.luau#L1-L14"
    title: The altar's script
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/crypt_gate.json
    title: The gate's blocks and doorway
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L199-L209"
    title: The gate is a place on Home
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/void/world.ron#L271-L283"
    title: The Circle's doorway to the Crypt
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1343-L1377"
    title: Reaching an instance's objective wins a raid
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L256"
    title: A party of one wins no raid
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L314-L322"
    title: World folders are used for instances before JSON levels
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/crypt/world.ron#L180-L226"
    title: The converted world folder
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json#L9-L18"
    title: The quest names the generated dungeon
links:
  - rel: part-of
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: located-in
  - rel: depends-on
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: generated-crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A dungeon for a raid party: a roofless stone hall in the dark, about 12 m square, with an altar at the far end. Each party gets its own copy. There are no monsters or loot in it, and its settings do not turn damage on.[^s1][^s9]

# Getting in and out

- The Crypt's gate is a small stone doorway on a cobblestone pad, 50 m east of Home's yard.[^s3][^s4]
- The Circle on [Lumen](planet-lumen.md) also has a doorway to it.[^s5]
- You arrive at z 20 inside. The way out leads back to the gate on Home.[^s3][^s1]

# The altar

The first player to walk into the altar's box completes the objective, "the altar". The players inside are told "The altar hums." and the front of the altar lights up in crystal. A second entry does nothing.[^s1][^s2]

If the party has a raid running on the Crypt, reaching the objective wins it for the members present.[^s6] A party of one made by the solo dungeon switch has no raid target, so it wins nothing.[^s7]

# Files

`data/levels/dungeons/crypt.json` is the level; the host prefers the converted folder `data/worlds/dungeons/crypt`.[^s8][^s9]

The M1 quest uses the [Generated Crypt](generated-crypt.md), not this one.[^s10]

[^s1]: [The hall and its floor, its way out and the altar trigger](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/dungeons/crypt.json#L1-L84)
[^s2]: [The altar's script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/dungeons/crypt.scripts/altar.luau#L1-L14)
[^s3]: [The gate's blocks and doorway](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/crypt_gate.json)
[^s4]: [The gate is a place on Home](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L199-L209)
[^s5]: [The Circle's doorway to the Crypt](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/void/world.ron#L271-L283)
[^s6]: [Reaching an instance's objective wins a raid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1343-L1377)
[^s7]: [A party of one wins no raid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L256)
[^s8]: [World folders are used for instances before JSON levels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L314-L322)
[^s9]: [The converted world folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/crypt/world.ron#L180-L226)
[^s10]: [The quest names the generated dungeon](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json#L9-L18)

## Related

- located-in: [Home](planet-home.md)
- depends-on: [Dungeons and instances](../game/dungeons-and-instances.md)
- depends-on: [Scripting (Luau triggers)](../game/scripting.md)
- relates-to: [The Generated Crypt](generated-crypt.md)
