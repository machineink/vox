---
type: System
id: world-crossings
title: World crossings
description: "How a player moves from one world to the next: the far side is prepared and watched, tiles are warmed, the prepared socket is promoted, and resume tokens cover reconnects."
tags:
  - server
  - networking
  - client
  - planet
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L118"
    title: Design and status
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L1-L50"
    title: Frames and motion
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L401-L410"
    title: Prepare
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L493-L498"
    title: Warming
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/warm.rs#L1-L68"
    title: Warm leases and budget
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L13-L19"
    title: Production host flags
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L317-L332"
    title: Promote on the client
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L166-L225"
    title: Watcher connection and Promote
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/resume.rs#L1-L48"
    title: Resume token
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/resume.rs#L73-L117"
    title: Issuing and accepting resumes
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L449-L504"
    title: One connection per account
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L184-L208"
    title: Local measurements
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40"
    title: Unverified list
links:
  - rel: derived-from
    to: crossings-and-shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0004-seamless-transitions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: neighbour-link-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it does

A crossing is a doorway to another world, a planet tile's edge, or the way down. The world you leave works out a `Frame` (how the two worlds' coordinates meet) and your motion. The directory signs the motion into a [ticket](../protocols/launch-tokens-and-tickets.md), so you arrive still moving.[^s2][^s3]

1. **Prepare.** When a crossing is about 3 s away, the world sends `Prepare`. The client watches the far world on a second socket.[^s1][^s3]
2. **Warm.** Within 64 m of a tile edge, the tile across it is started and leased for 2 minutes; near a corner, the diagonal too. The doorway shows "waking" until it runs.[^s1][^s4][^s5]
3. **Travel and promote.** At the crossing the client sends `Promote` with the ticket on the prepared socket. The watcher becomes a player and keeps the chunks already sent.[^s1][^s7][^s8]
4. **Fallback.** Without a welcomed prepared socket, the client opens a new one and says `Hello`.[^s1]

# Host budget

`--warm-max` (default 3) caps running worlds with nobody in them. A world with people, a live lease or use in the last 30 s is not stopped for it. It works only with `--idle-stop`; production sets 10 minutes and 3.[^s1][^s5][^s6]

# Resume

A world with a secret sends each signed-in player a resume token after the welcome and every 30 s. It lasts 5 minutes.[^s1] On a redial the world starts the player where the token says, only for the same account and world, and only the newest nonce. A bad one is ignored.[^s9][^s10] One account holds one player per world: a new connection replaces the old.[^s11]

# Evidence

Local runs showed a warmed edge crossing not held, against about 4.8 s held before. The design says vox.fail timings are not measured.[^s12][^s13]

[^s1]: [Design and status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L118)
[^s2]: [Frames and motion](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L1-L50)
[^s3]: [Prepare](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L401-L410)
[^s4]: [Warming](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/crossing.rs#L493-L498)
[^s5]: [Warm leases and budget](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/warm.rs#L1-L68)
[^s6]: [Production host flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L13-L19)
[^s7]: [Promote on the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L317-L332)
[^s8]: [Watcher connection and Promote](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L166-L225)
[^s9]: [Resume token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/resume.rs#L1-L48)
[^s10]: [Issuing and accepting resumes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/resume.rs#L73-L117)
[^s11]: [One connection per account](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L449-L504)
[^s12]: [Local measurements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L184-L208)
[^s13]: [Unverified list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40)

## Related

- implements: [Promote the prepared socket; shards by tile](../decisions/crossings-and-shards.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- depends-on: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- relates-to: [ADR 0004: Seamless transitions](../decisions/adr-0004-seamless-transitions.md)
- relates-to: [Neighbour link protocol (version 3)](../protocols/neighbour-link-protocol.md)
- relates-to: [Shards](shards.md)
