---
type: Protocol
id: world-wire-protocol
title: World wire protocol (version 23)
description: The WebSocket messages between a world server and its players, their postcard encoding, the version history up to 23, and the rule for changing them.
tags:
  - protocol
  - networking
  - server
  - client
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T12:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L1-L81"
    title: Module comment, version history and PROTOCOL
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L401-L592"
    title: ToServer messages
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L595-L780"
    title: ToClient messages
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L361-L398"
    title: Frame size cap and voice packets
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L806-L821"
    title: Droppable messages, encode and decode
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/join.rs#L228-L236"
    title: Join refuses a wrong version
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L331-L391"
    title: First message of a connection
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L394-L471"
    title: Per-connection rate caps
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire/tests.rs#L191-L265"
    title: Tests that pin message numbers
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L173-L173"
    title: Version rule as stated to agents
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L1-L14"
    title: The show wire format
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L129-L139"
    title: Pose and voice caps, hello time limit
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pose.rs#L1-L4"
    title: What a pose blob holds
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L319-L344"
    title: The server reads the pose blob
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L234-L235"
    title: Views per second
  - id: s60
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/crates/vox-core/src/wire.rs#L81-L83"
    title: Protocol 23
links:
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: serialization-and-cryptography
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
---

# What it is

The protocol between a world server and its players. Each WebSocket binary message is one `ToServer` or `ToClient` value, encoded with postcard. The version is `PROTOCOL = 23` in `vox_core::wire`.[^s60][^s1][^s5] A server refuses any other version with a `Bye` that asks the player to update.[^s6]

# Joining

A connection starts with `Hello` (play) or `Watch` (look only). One `View` may come first. A watcher may later send `Promote` and become a player on the same socket.[^s2][^s7] The server answers with `Welcome`, the chunks, the entities, `Ready`, and `Joined` for each player already there.[^s1]

# Message groups

| Group | To server | To client |
| --- | --- | --- |
| World and edits | `Edit`, `Fill`, `Copy`, `Paste`, `Stamp`, entity messages | `Chunk`, `Edits`, `Refused`, `Entities`, `Light`, `State` |
| Movement and travel | `Pose`, `Input`, `View`, `Through`, `GoTo`, `GoWorld` | `Pose`, `Moved`, `Correct`, `Prepare`, `Travel`, `Resume`, `FarTile` |
| Play | `Ability`, `EquipItem`, `UseItem`, `DropItem`, `Pickup`, `Talk`, `Choose` | `Combat`, `Shots`, `Inventory`, `Drops`, `Quests`, `Agents`, `Dialogue`, `Health` |
| Social and weather | `Voice`, `Climate` | `Voice`, `Weather`, `Notice` |

[^s2][^s3]

`Pose`, `Weather`, `Voice`, `AgentActs`, `Shots` and `Moved` may be dropped for a slow player. Everything else is reliable.[^s5]

# Limits

A client frame to the server is at most 64 KiB. A voice packet is 320 samples (20 ms at 16 kHz) in 160 bytes of ADPCM.[^s4] Per connection and second, the server passes on at most 60 poses, 40 `Input` messages, 10 views and 120 voice packets (the world thread has its own limit of 60 voice packets).[^s8][^s12][^s15]

# Version history

| Version | Added |
| --- | --- |
| 6 to 9 | Travel, voice, water in weather, entities |
| 10, 11 | Quarter-metre blocks; motion and frame in crossings |
| 12 to 16 | Streaming by view, block state, box fills, content packs, respawn |
| 17 | Triggers, `Use`, `UseBlock`, signed packs, script upload |
| 18 | Ghosts, health, copy and paste, agents, light, waypoints |
| 19 | `Welcome.block_size` is binding (0.25 or 0.5 m) |
| 20 | `Promote`, `Resume`, `Hello.resume` |
| 21 | The server builds each player's look |
| 22 | Combat, items, quests, `Input` and `Moved` |
| 23 | Characters have fifteen joints, and a pose names parts by number[^s60] |

[^s1]

# Changing it

Bump `PROTOCOL` when old players cannot read the change. Add new messages last, so older ones keep their numbers; tests pin the first byte of the older ones.[^s1][^s2][^s9] Some messages were added within a version without a bump; clients then have to update.[^s10] A pose blob has the format in `vox_core::pose`. The server decodes it. It takes off and reads the push the client felt, which rides behind the pose. For a player whose body it moves, it drops a pose that is not whole or not newer than the last.[^s13][^s14] The module comment in `wire.rs` still says the server reads only where the player is.[^s1] See [authoritative movement](../systems/authoritative-movement.md) and [launch tokens and tickets](launch-tokens-and-tickets.md).

Shows use a different protocol, the [show relay protocol](show-relay-protocol.md).[^s11]

[^s1]: [Module comment, version history and PROTOCOL](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L1-L81)
[^s2]: [ToServer messages](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L401-L592)
[^s3]: [ToClient messages](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L595-L780)
[^s4]: [Frame size cap and voice packets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L361-L398)
[^s5]: [Droppable messages, encode and decode](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L806-L821)
[^s6]: [Join refuses a wrong version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/join.rs#L228-L236)
[^s7]: [First message of a connection](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L331-L391)
[^s8]: [Per-connection rate caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L394-L471)
[^s9]: [Tests that pin message numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire/tests.rs#L191-L265)
[^s10]: [Version rule as stated to agents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L173-L173)
[^s11]: [The show wire format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L1-L14)
[^s12]: [Pose and voice caps, hello time limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L129-L139)
[^s13]: [What a pose blob holds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pose.rs#L1-L4)
[^s14]: [The server reads the pose blob](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L319-L344)
[^s15]: [Views per second](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L234-L235)
[^s60]: [Protocol 23](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/crates/vox-core/src/wire.rs#L81-L83)

## Related

- part-of: [vox-core](../crates/vox-core.md)
- uses: [Serialization and cryptography](../technologies/serialization-and-cryptography.md)
