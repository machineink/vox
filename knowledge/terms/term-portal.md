---
type: Term
id: term-portal
title: Portal
description: "A portal is a doorway in a world: a rectangle you walk through to another point, world, dungeon copy or host. The server checks the crossing."
tags:
  - term
  - travel
  - world
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L38-L85"
    title: The Portal entity and its destinations
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/portal.rs#L1-L40"
    title: Doorway geometry and sizes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L107-L133"
    title: Doorway states
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L140-L146"
    title: How walking through works
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L10-L33"
    title: Player-made portals and pairs
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L377-L400"
    title: The way down is not a portal
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L135-L138"
    title: Which door states let you through
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L322-L348"
    title: Walking off a tile edge is its own crossing
links:
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-ticket
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-instance
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **portal** (also called a doorway) is an entity with a name, a sill point, an axis, a width and height, a facing and a destination.[^s1] Each side is between 0.5 m and 32 m; the default is 2 m wide and 3 m high.[^s2]

# Destinations

| Kind | Leads to |
| --- | --- |
| `Here` | another point in this world |
| `World` | another world on this host, by id |
| `Pair` | the other portal of a pair with the same key |
| `Dungeon` | the party's own copy of a dungeon |
| `Url` | an address, such as `:7781` or `/w/7781/ws`[^s4] |

[^s1]

# State

A doorway is shown and treated as `Unknown`, `Open`, `Waking`, `Unlinked` or `Restricted` (party, full or sign-in). Only `Open` and `Unknown` let you through.[^s3][^s7]

# Crossing

The client says it went through; the world checks that you were in the opening, works out the arrival point and, between worlds with sign-in, gets a [ticket](term-ticket.md).[^s4]

# Player-made portals

A player can open one in their own plot for authority. Two can be paired into a two-way link.[^s5]

# Not the same as

The edge of a planet tile and the fall from orbit also move you between worlds, but they are not portals.[^s6][^s8]

[^s1]: [The Portal entity and its destinations](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L38-L85)
[^s2]: [Doorway geometry and sizes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/portal.rs#L1-L40)
[^s3]: [Doorway states](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L107-L133)
[^s4]: [How walking through works](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L140-L146)
[^s5]: [Player-made portals and pairs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L10-L33)
[^s6]: [The way down is not a portal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L377-L400)
[^s7]: [Which door states let you through](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L135-L138)
[^s8]: [Walking off a tile edge is its own crossing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L322-L348)

## Related

- relates-to: [World crossings](../systems/world-crossings.md)
- relates-to: [Ticket](term-ticket.md)
- relates-to: [Instance](term-instance.md)
- relates-to: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
