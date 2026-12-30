---
type: Decision
id: adr-0020-one-world-portals-and-instances
title: "ADR 0020: One connected world"
description: "Proposed: one world graph with host-free addresses, portal kinds and instancing as template policy. Built since: keeping the prepared connection across a crossing, and private sessions of released worlds under ADR 0013."
tags:
  - decision
  - portals
  - instances
  - travel
  - proposed
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0020-one-world-portals-and-instances.md
    title: ADR 0020
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/one-world.md#L30-L45"
    title: The ways between areas when it was written
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L12"
    title: Status of the crossing work
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L76-L95"
    title: Promoting the prepared socket
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.0.md#L112-L125"
    title: Seamless crossings in 0.8.0
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L69-L89"
    title: Doorway destinations
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1640-L1690"
    title: Party instances
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L378-L399"
    title: The way down from orbit
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L1-L48"
    title: Sessions of released worlds
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L185-L189"
    title: Orbit's one destination for the way down
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L41-L41"
    title: The port Home runs on
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/gateway.md#L1-L7"
    title: The gateway is not built
links:
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0004-seamless-transitions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0005-traversing-servers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: crossings-and-shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-portal
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

Proposed, not agreed as a whole.[^s1]

1. Every area is a node of one world graph, and every way between areas is an edge with a kind.
2. Addresses name no host: a world URN, plus tile or instance ids, resolved by the directory.
3. Portal kinds: linked doorway, one-way, edge, fall, instanced and summoned, with one crossing sequence.
4. Instancing is a policy on a template: scope, lifetime, persistence, players and rate.
5. Crossings carry motion and frame only.
6. Seamlessness in three steps: hide today's hand-off, then one socket through a gateway, then shared far fields.
7. The first slice is the owner's choice after measuring a crossing. The record recommends choosing where to land from orbit.
8. No protocol bump.[^s1]

# Why

The owner wants the areas in one traversable world, with portals and instancing as core mechanics. Each way between areas was a separate mechanism.[^s1][^s2]

# Alternatives

Separate mechanisms, one huge world, going straight to the gateway, instances only as party dungeons and host-and-port addresses were rejected or deferred.[^s1]

# Today

- **The main part of step 1 is built.** At a crossing the client moves its prepared watcher connection into a player instead of opening a new one. It shipped in 0.8.0 under the [crossings and shards](crossings-and-shards.md) work, and it did raise the protocol version (to 20), against point 8.[^s3][^s4][^s5]
- Doorway destinations are here, another world, a paired doorway, a party dungeon or a URL. There is no instance-by-scope or return destination.[^s6]
- Dungeon instances are still copies per party, with a fixed length and a limit of new copies per hour.[^s7] Sessions, built since under [ADR 0013](adr-0013-entitlements-and-sessions.md), are private copies of a released world, open by invite, to friends or to a crew.[^s9] Neither is the record's policy on a template.
- Falling from orbit still leads to one fixed place (the landing tile). There is no choice of target.[^s8][^s10][^s11]
- The world graph, host-free addresses, instance persistence and the gateway are not built.[^s1][^s6][^s7][^s12]

The record's status line still says it awaits the owner's choice of first slice.[^s1] How crossings work now is in [world crossings](../systems/world-crossings.md).

[^s1]: [ADR 0020](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0020-one-world-portals-and-instances.md)
[^s2]: [The ways between areas when it was written](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/one-world.md#L30-L45)
[^s3]: [Status of the crossing work](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L12)
[^s4]: [Promoting the prepared socket](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L76-L95)
[^s5]: [Seamless crossings in 0.8.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.0.md#L112-L125)
[^s6]: [Doorway destinations](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L69-L89)
[^s7]: [Party instances](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1640-L1690)
[^s8]: [The way down from orbit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L378-L399)
[^s9]: [Sessions of released worlds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L1-L48)
[^s10]: [Orbit's one destination for the way down](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L185-L189)
[^s11]: [The port Home runs on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L41-L41)
[^s12]: [The gateway is not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/gateway.md#L1-L7)

## Related

- relates-to: [World crossings](../systems/world-crossings.md)
- relates-to: [Dungeons and instances](../game/dungeons-and-instances.md)
- relates-to: [ADR 0004: Seamless transitions](adr-0004-seamless-transitions.md)
- relates-to: [ADR 0005: Traversing servers without seams](adr-0005-traversing-servers.md)
- relates-to: [Promote the prepared socket; shards by tile](crossings-and-shards.md)
- relates-to: [Portal](../terms/term-portal.md)
