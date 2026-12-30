---
type: Decision
id: scale-production-in-steps
title: Scale production in four steps
description: "The 2026-11-28 plan to raise player counts: cap and protect, cut pose traffic, size up the container, then split services. Much of it is built; a directory split and several software items are not."
tags:
  - scaling
  - hosting
  - networking
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/production-scaling-plan.md
    title: "Old note: the plan as proposed"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L32-L37"
    title: Player and watcher caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L336-L381"
    title: World list cached at the edge
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L236-L240"
    title: Live view starts on a click
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L118-L118"
    title: Password hashing limit
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L91-L121"
    title: Pose rate by distance
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/avatar.rs#L56-L85"
    title: The client sends a pose 30 times a second
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L17-L22"
    title: Chunk budget per view
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L74-L211"
    title: Bot load tests after the changes
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L30-L35"
    title: Container size
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L5"
    title: Shards built, off by default
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L57-L63"
    title: VOX_SHARDS is 1
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L206-L246"
    title: World sockets relayed message by message
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L63-L64"
    title: Shard 0 is the directory and its host
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L204-L256"
    title: The flush sends one message a sender
  - id: s61
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/seamless-crossings-and-shards.md#L25-L27"
    title: The flat-price server rejected on 2026-12-16
  - id: s62
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L154-L188"
    title: Bot traffic with the interest filter
  - id: s63
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/stats.rs#L15-L75"
    title: World stats, with no bytes sent
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L201-L223"
    title: What the world list copy does, not verified on Cloudflare
  - id: s64
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/seamless-crossings-and-shards.md#L12-L12"
    title: The crossings and shards decision is dated 2026-12-16
  - id: s65
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L14-L15"
    title: "The near radius for poses: 32 m"
links:
  - rel: relates-to
    to: host-on-cloudflare-containers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: interest-and-replication
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: player-capacity
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: crossings-and-shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

Proposed on 2026-11-28, from reading the code and arithmetic. Raise player counts in this order: cap and protect, fix the pose fan-out in software, right-size the container, then split services. The reason for the order is that pose traffic grows with the square of the player count, and a bigger container barely changes that.[^s1]

# Why

Software first keeps the bill small. The owner later said cost is the constraint. The cheaper path noted then was to stop after the software step and, when needed, move worlds to a flat-price server. The plan left that choice open.[^s1] On 2026-12-16 a flat-price server elsewhere was rejected: the owner prefers to stay on Cloudflare.[^s61][^s64]

# Alternatives

A flat-price server behind a tunnel, Oracle's free ARM instance, owner-hosted worlds and pose fan-out in the Durable Object were listed. Peer-to-peer poses and voice were rejected because they expose players' addresses, leave moves unchecked, and bring relay costs back.[^s1]

# Running costs

Cloudflare list prices, read 2026-11-28; the hourly figures are our arithmetic, awake with the CPU fully used: standard-1 $0.07 an hour, standard-2 $0.13, standard-4 $0.40 (4 vCPU, the largest), and outbound data $0.025 a GB after 1 TB a month (North America and Europe).[^s1] Outbound data, not the container, was the larger cost: 30 players were estimated at about 22 GB an hour before poses were sent by interest.[^s1] Since then, 30 bots over loopback[^s9] each received 405 kbit/s (32 m view) to 1,058 kbit/s (128 m view), about 5 to 14 GB an hour in all by our arithmetic; the world stats record no bytes sent.[^s62][^s63]

# Today

| Step | Built | Not built |
| --- | --- | --- |
| 1. Cap and protect | 24 players and 20 watchers per world (an estimate);[^s2] cached world list, so a sleeping container is woken only where no copy is held (not verified on Cloudflare);[^s3][^s19] live view on click[^s4] | A flag for password hashing: it is fixed at 4 at once[^s5] |
| 2. Pose fan-out | Interest by distance: all poses within 32 m, one in three to the view's edge, party one in six beyond it, watchers one in three;[^s6][^s65] bot load tests[^s9] | A still player still sends 30 a second;[^s7] no shared chunk budget, each view has its own;[^s8] no single frame a tick per receiver (each sender's pose is its own message);[^s15] no drop from 30 to 15 poses a second[^s7] |
| 3. Container size | `standard-1` (4 GiB), chosen for memory[^s10] | `standard-2`, which the plan suggested for busy use[^s1] |
| 4. Split | Shards by tile region, off (`VOX_SHARDS` is `1`)[^s11][^s12] | A directory in its own container; shard 0 still holds it[^s14] |

World sockets are still relayed message by message through the Durable Object.[^s13]

The load tests ran on one machine over loopback. They do not measure the production container, a real network or real clients.[^s9] See [player capacity](../measurements/player-capacity.md).[^s9]

[^s1]: [Old note: the plan as proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/production-scaling-plan.md)
[^s2]: [Player and watcher caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L32-L37)
[^s3]: [World list cached at the edge](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L336-L381)
[^s4]: [Live view starts on a click](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L236-L240)
[^s5]: [Password hashing limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L118-L118)
[^s6]: [Pose rate by distance](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L91-L121)
[^s7]: [The client sends a pose 30 times a second](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/avatar.rs#L56-L85)
[^s8]: [Chunk budget per view](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L17-L22)
[^s9]: [Bot load tests after the changes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L74-L211)
[^s10]: [Container size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L30-L35)
[^s11]: [Shards built, off by default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L5)
[^s12]: [VOX_SHARDS is 1](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L57-L63)
[^s13]: [World sockets relayed message by message](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L206-L246)
[^s14]: [Shard 0 is the directory and its host](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L63-L64)
[^s15]: [The flush sends one message a sender](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L204-L256)
[^s61]: [The flat-price server rejected on 2026-12-16](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/seamless-crossings-and-shards.md#L25-L27)
[^s62]: [Bot traffic with the interest filter](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L154-L188)
[^s63]: [World stats, with no bytes sent](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/stats.rs#L15-L75)
[^s19]: [What the world list copy does, not verified on Cloudflare](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L201-L223)
[^s64]: [The crossings and shards decision is dated 2026-12-16](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/seamless-crossings-and-shards.md#L12-L12)
[^s65]: [The near radius for poses: 32 m](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L14-L15)

## Related

- relates-to: [Host vox.fail on Cloudflare Containers](host-on-cloudflare-containers.md)
- relates-to: [Interest and replication](../systems/interest-and-replication.md)
- relates-to: [Shards](../systems/shards.md)
- relates-to: [Player capacity with bots](../measurements/player-capacity.md)
- relates-to: [Promote the prepared socket; shards by tile](crossings-and-shards.md)
