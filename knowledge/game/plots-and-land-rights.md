---
type: Game System
id: plots-and-land-rights
title: Plots and laws of a place
description: Plots are 16 x 16 m claims bought with Authority where only the owner and a shared group may build. Separately, a world's laws and zones say what anyone may do in a place.
tags:
  - land
  - building
  - economy
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L429-L466"
    title: Claiming a plot
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L45-L75"
    title: Costs and plot limits
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L495-L525"
    title: Sharing a plot with a group
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/mod.rs#L1-L18"
    title: Laws, zones and dials
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/dials.rs#L74-L160"
    title: Presets
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/laws.rs#L1-L14"
    title: How laws are enforced
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L172-L184"
    title: Where laws come from
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/mod.rs#L62-L67"
    title: A stale list of enforced verbs
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/plot.rs#L1-L5"
    title: The plot check in the server
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/mod.rs#L11-L34"
    title: The verbs
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/laws.rs#L204-L209"
    title: Flight is asked of the laws
links:
  - rel: relates-to
    to: building
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: economy-and-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: friends-groups-and-raids
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: settlements
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Plots

A plot is bought in the directory and enforced by the world server: inside it, only the builders' accounts may change blocks, at any height.[^s9][^s1]

| Rule | Value |
| --- | --- |
| Size | 16 × 16 m (64 × 64 blocks), centred where you last stood[^s1][^s2] |
| Cost | 20 Authority[^s2] |
| Per account | 6 in each world[^s2] |
| Spacing | no overlap, at least 12 m from the spawn[^s1][^s2] |
| Portals | at most 2 in a plot[^s2] |
| Sharing | with a group you are in[^s3] |

# Laws of a place

A second system, in `vox-core`, names verbs (harm, cast, summon, trade, build, break, take, enter, fly, speak). A law says what happens when someone does one, with exceptions by who they are. A zone is an area with its own laws.[^s4][^s10] Five dials (lethality, magic, economy, lawfulness, building) expand into laws, and named presets set them.[^s4][^s5]

| Preset | Meaning |
| --- | --- |
| `sanctuary` | nothing is hurt, no magic, no trade |
| `city` | peaceful, only owners and editors change blocks, theft noted |
| `market` | a city with trade allowed |
| `crypt` | deadly, magic, walls kept |
| `wild` | no rules |

[^s5]

Laws come from the world file and, on a planet, from the generator: villages and towns are zones.[^s7] The server asks the laws about edits, fills, pastes, stamps, doorways, voice, talk, damage and flight. A refusal or eject stops the action; a flag or fine is recorded, and a flagged player is wanted by guards.[^s6][^s11]

A comment in `rules/mod.rs` says only build and break are checked. That is out of date.[^s8][^s6] Cast, summon, trade and take have no player message yet,.[^s6]

[^s1]: [Claiming a plot](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L429-L466)
[^s2]: [Costs and plot limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L45-L75)
[^s3]: [Sharing a plot with a group](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L495-L525)
[^s4]: [Laws, zones and dials](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/mod.rs#L1-L18)
[^s5]: [Presets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/dials.rs#L74-L160)
[^s6]: [How laws are enforced](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/laws.rs#L1-L14)
[^s7]: [Where laws come from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L172-L184)
[^s8]: [A stale list of enforced verbs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/mod.rs#L62-L67)
[^s9]: [The plot check in the server](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/plot.rs#L1-L5)
[^s10]: [The verbs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rules/mod.rs#L11-L34)
[^s11]: [Flight is asked of the laws](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/laws.rs#L204-L209)

## Related

- relates-to: [Building](building.md)
- relates-to: [Authority, currencies and the ledger](economy-and-authority.md)
- relates-to: [Friends, groups and raid parties](friends-groups-and-raids.md)
- relates-to: [Settlements](settlements.md)
- depends-on: [Directory service in production](../services/directory-service.md)
- part-of: [vox-server](../programs/vox-server.md)
