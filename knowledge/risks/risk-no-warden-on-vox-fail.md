---
type: Risk
id: risk-no-warden-on-vox-fail
title: The Warden may be missing on vox.fail
description: vox.fail's landing tile probably took the yard's agents before the Warden existed, and takes them only once, so the quest giver may be missing there. Not checked on the live site.
tags:
  - quest
  - agents
  - operations
  - planet
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-01-31
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/places.rs#L1-L8"
    title: A place's agents reach a tile once
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L261-L290"
    title: The mark that stops a second time
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L215-L220"
    title: The Warden is an agent of the yard
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L630-L640"
    title: The landing tile on vox.fail and the mark
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L12-L14"
    title: The release that added the Warden
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json
    title: The Warden is the only giver of the only quest
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L381"
    title: The plan's own note on the live tile
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L103-L106"
    title: The villager in the yard since 0.5.0
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L45-L47"
    title: The acceptance run makes a new worlds folder
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L3"
    title: Quarter-metre blocks, and (0, 0, 0) is where the character stands
links:
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: warden
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: high
---

# What could happen

A player on vox.fail walks to the yard and finds no Warden. The Crypt's Heart is the only quest and the Warden is its only giver, so nobody could start it.[^s6]

# Evidence

- A planet tile takes a hand-made place's agents once and writes a mark, `place_agents:<place>`. An agent added later to a place that is already marked does not reach that tile.[^s1][^s2]
- The yard is a place on Home's landing tile, and the Warden is one of its agents.[^s3][^s4]
- The yard had a villager from release 0.5.0's work, and the design says vox.fail's landing tile takes it at its next open, which writes the mark.[^s4] The Warden came in 0.9.0.[^s5][^s8]

The M1 plan says the same of the live tile (39,154): it does not gain the Warden from a place already marked, so an editor places him or the tile is reseeded.[^s7] No source here says that either was done, or that anyone has looked at the live tile. The local acceptance run starts from new worlds, so it cannot show the fault.[^s1][^s9]

# What limits it

An editor can place the Warden on the tile by hand.[^s1] If the live tile's database was ever lost and made again, its seed has the Warden.[^s2]

# What would close it

1. Go to the yard on vox.fail and look for the Warden, about 1 m from its centre.[^s3][^s10]
2. If it is missing, place it in the editor, or change the mark so that agents added to a marked place reach the tile.[^s1][^s2]

[^s1]: [A place's agents reach a tile once](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/places.rs#L1-L8)
[^s2]: [The mark that stops a second time](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L261-L290)
[^s3]: [The Warden is an agent of the yard](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L215-L220)
[^s4]: [The landing tile on vox.fail and the mark](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L630-L640)
[^s5]: [The release that added the Warden](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L12-L14)
[^s6]: [The Warden is the only giver of the only quest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json)
[^s7]: [The plan's own note on the live tile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L381)
[^s8]: [The villager in the yard since 0.5.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L103-L106)
[^s9]: [The acceptance run makes a new worlds folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L45-L47)
[^s10]: [Quarter-metre blocks, and (0, 0, 0) is where the character stands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L3)

## Related

- threatens: [The Crypt's Heart](../content/quest-crypt-heart.md)
- threatens: [The Warden](../content/warden.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [Server movement is unproven on the live site](risk-live-movement-unproven.md)
