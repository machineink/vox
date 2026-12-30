---
type: System
id: interest-and-replication
title: Interest and replication
description: "Who the world server tells what: edits by chunk interest, poses by distance and party on the fast tick, and agents, voice and fights by range."
tags:
  - server
  - networking
  - performance
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L1-L43"
    title: Chunk interest and limits
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L196-L208"
    title: Which edits a player wants
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edits.rs#L87-L115"
    title: Broadcasting edits
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L1-L22"
    title: Pose replication
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L15-L186"
    title: Pose rates and distance
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L237-L330"
    title: Pose flush
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/tick.rs#L92-L97"
    title: Agent send distances
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/tick.rs#L393-L418"
    title: Agent interest
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/voice.rs#L12-L45"
    title: Voice audience
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L238-L238"
    title: Default voice radius
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L36-L46"
    title: Combat send ranges
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L379-L388"
    title: Watchers get no names
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L271-L286"
    title: A player's own edit is always sent
links:
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: chunk-streaming
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-tick
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Chunks and edits

A client that sends a `View` gets chunks within its radius. A client that never sends one gets everything.[^s1] An edit goes to a player who holds the chunk, or who has it in view and is not still waiting for it whole. A player always gets the answer to their own edit.[^s2][^s3][^s13] Watchers follow the same rule. See [chunk streaming](chunk-streaming.md).[^s3]

# Poses

Each fast tick the server sends each sender's newest pose, once. Older unsent poses are replaced.[^s4][^s6]

| Receiver | Share of poses |
| --- | --- |
| No view, or no position yet | All |
| Within 32 m | All |
| Farther, inside its view radius | 1 in 3 |
| Raid party member beyond the view | 1 in 6 |
| Anyone else beyond the view | None |
| Watcher | 1 in 3 |

[^s5][^s6]

Distance is the smaller of the distance to the receiver's body and to the middle of its view, so an editor camera still sees people near it. A spatial hash of 64-block cells finds receivers.[^s4][^s5] With a 30 Hz sender, 1 in 3 is about 10 Hz.[^s5]

# Other things by range

| What | Who hears |
| --- | --- |
| Agents | Those in view. Within 16 m, moves every 100 ms tick; farther, every 5th |
| Nearby voice | Within `voice_radius`, 16 m by default |
| Party voice | The speaker's raid party, at any distance |
| Combat events | Players within 24 m |
| Shots | Players within 64 m |

[^s7][^s8][^s9][^s10][^s11]

Names are not sent to watchers.[^s12]

[^s1]: [Chunk interest and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L1-L43)
[^s2]: [Which edits a player wants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L196-L208)
[^s3]: [Broadcasting edits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edits.rs#L87-L115)
[^s4]: [Pose replication](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L1-L22)
[^s5]: [Pose rates and distance](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L15-L186)
[^s6]: [Pose flush](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/replicate.rs#L237-L330)
[^s7]: [Agent send distances](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/tick.rs#L92-L97)
[^s8]: [Agent interest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/tick.rs#L393-L418)
[^s9]: [Voice audience](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/voice.rs#L12-L45)
[^s10]: [Default voice radius](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L238-L238)
[^s11]: [Combat send ranges](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L36-L46)
[^s12]: [Watchers get no names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L379-L388)
[^s13]: [A player's own edit is always sent](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L271-L286)

## Related

- part-of: [vox-server](../programs/vox-server.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [Chunk streaming](chunk-streaming.md)
- depends-on: [World tick and governor](world-tick.md)
