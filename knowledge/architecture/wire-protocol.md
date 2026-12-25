---
type: Architecture
title: World Wire Protocol (PROTOCOL = 22)
description: "The message set between a world server and its players, how it is encoded, and what each protocol version added (12: streaming by view; 15: content packs; 17: triggers, Use, UseBlock, signed packs, Charged; 18: release 0.5.0's ghosts, health, copy and paste, and agents; 19: binding block size; 20: Promote and resume tokens; 21: looks built by the server; 22: M1's combat, items, quests, Input and Moved)."
tags: [architecture, protocol, networking, postcard]
generated: { by: agent/mcp, at: "2026-12-24T17:32:55Z" }
status: stable
governance: constraint
code_refs: [crates/vox-core/src/wire.rs, crates/vox-world/src/proto.rs]
---

# World Wire Protocol

Defined in `crates/vox-core/src/wire.rs` (`pub const PROTOCOL: u32 = 22`). Each WebSocket **binary** message is one postcard-encoded value. Bump the constant whenever messages change in a way old players cannot read; the server refuses a wrong version. The history below up to 18 is as written then; 19 to 22 are summarised at the end.

## Messages
**ToServer**:
- `Hello {protocol, name, avatar: Vec<u8>, token: Option<String>, resume: Option<String>}` (`resume` since 20), `Edit {id, cell, block}`, `Pose {at, blob}`, a weather change, and `Watch {protocol}`.
- `Through {portal, side, motion}` (protocol 6; `motion` since 11): go through a portal. The world checks you're in the doorway, holds `motion` to what a player can do, and answers `Travel`.
- `Voice(VoicePacket)` (protocol 7).
- The entity messages of protocol 9 (below), appended last: `Put`, `Remove`, `Build`, `Unbuild`.
- `View(View {centre, radius, rings, budget_kbps})` (protocol 12). One may come **before** `Hello` or `Watch`, and then joining sends only what it covers.
- `Promote {protocol, name, avatar, token}` (protocol 20, last): on a watcher's socket the one message allowed; the watcher becomes a player as `Hello` would admit it, keeping what it was sent.

**ToClient**:
- `Welcome {you, world, palette, block_size, bounds, spawn, settings (JSON string), name}`. `block_size` is binding since 19 (0.25 or 0.5 m). For a client that sent a view, `settings` carries `view_radius`, the radius granted in chunks.
- `Chunk {key, version, data}` (run-length encoded), `Ready`, `Joined {player, name, avatar}`, `Left`.
- `Edits(Vec<Applied{seq, player, id, cell, block}>)`, `Refused {id, why}`, `Pose`, `Weather` (a `weather::Keyframe`), `Bye {why}`.
- `Correct {at}`: the server's answer to an impossible position.
- `Travel {url, ticket, arrive, motion, frame, packs}`: connect there (or, since 20, promote the prepared socket), say hello with the one-use ticket, and arrive where that world puts you.
- `Notice {text}`, `Voice {player, packet}`, the entity messages, `Prepare {url, ticket, frame, packs}`, `DoorState {portal, state}`, `FarTile {key, depth, bytes}`, and the later appended messages listed under 13-18.
- `Resume {token}` (protocol 20, last): the world's resume token for this player (`vox_core::resume`).

New messages always go last, so older ones keep their numbers; a test pins each one's first byte. `Pose`, `Weather` and `Voice` are *droppable*; everything else is reliable.

**Voice (protocol 7).** `VoicePacket {channel (0 nearby, 1 party), seq, samples (320), pred, index (<= 88), data (160 bytes)}`: 20 ms of 16 kHz mono IMA ADPCM. The server decides who hears a packet (see `decisions/world-voice-chat`).

**Weather keyframes (protocol 8).** `Keyframe {climate, time, sun, size, cell, origin, seed, fields, rain, ground}`, quantised to `u16`; `Weather::from_keyframe` checks every length.

**Entities (protocol 9).** `Entities(Vec<EntityChange>)` batches (at most `ENTITIES_PER_MESSAGE` 512, under `MAX_MESSAGE` 64 KiB) after the chunks and before `Ready`; `Put`, `Remove`, `Build`, `Unbuild`; answers `EntityRefused {id, why}` and `EntityDone`. See `decisions/world-editor`.

**Quarter-metre blocks (protocol 10).** Positions, sizes and levels in 0.25 m blocks.

**Crossings (protocol 11, ADR 0004).** `vox_core::travel`: `Frame {offset, turn}`, `Motion {velocity, yaw}` (`sane`, `through`), `Prepare`, `DoorState` (Unknown, Open, Waking, Unlinked, Restricted). The signed `Ticket` carries `motion`, which the arriving world reads since 2026-12-16.

**Streaming (protocol 12).** `View::sane` caps a view at 64 chunks and 8 rings; the server sends nearest chunks first, paced to the budget. See [Streaming by view radius, as built](../decisions/streaming-by-view-as-built.md).

## Version history
| Version | Change |
| --- | --- |
| 1 | First slice: chunks, edits, poses |
| 2 | The world's settings travel with the welcome |
| 4 | Hello carries the sign-in token |
| 5 | `Why::Claimed` |
| 6 | Travel by the server with a ticket |
| 7 | Voice |
| 8 | Weather keyframes carry ground water |
| 9 | World entities |
| 10 | Quarter-metre blocks |
| 11 | Crossings carry motion and a frame; `Prepare`, `DoorState` |
| 12 | Streaming by view; `FarTile` |
| 13 | Per-block state (`ChunkState`, `State`, `Keyframe::snow`) |
| 14 | Box fills and rights |
| 15 | Content packs (hard bump) |
| 16 | Respawning |
| 17 | Scripting, `Use`, `UseBlock`, signed packs, `Charged` |
| 18 | Release 0.5.0: ghosts, health, copy and paste, `Elsewhere`, agents, light, waypoints |
| 19 | `Welcome.block_size` is binding (0.25 or 0.5 m; docs/design/world-block-size.md) |
| 20 | `ToServer::Promote`, `ToClient::Resume`, `Hello.resume` (docs/design/crossings-and-shards.md; hard bump) |
| 21 | The `avatar` bytes of `Joined` are a `Look` the server builds from the verified token (ADR 0022) |
| 22 | M1: `Ability`, `Combat`, `Shots`; `Inventory`, `Drops`, `EquipItem`, `UnequipItem`, `UseItem`, `DropItem`, `Pickup`; `Quests`; `ToServer::Input` and `ToClient::Moved` for movement the server owns |

**M1 (protocol 22).** `Input` carries numbered move commands (`first` and up to 16 of them) that the world steps with the client's own `vox_core::movement::step`; `Moved` answers where the body is after a command, and the client replays the rest. The server's place counts only with `--authoritative-moves` (off by default; its real-client gate is not passed, `status/m1-plan-2026-12-20`). `Arrived` (18) is also sent between `Welcome` and `Ready` to a player joining a party's own copy of a generated dungeon: its entrance is not where the doorway's ticket said.

## Separate protocol
Shows use a different format in `crates/vox-world/src/proto.rs`, carried by `vox-relay`. See `architecture/show-networking`.

## Design rules
- Poses are opaque to the server: it only needs where the player stands. They go out latest-wins on the 25 Hz fast tick, by distance (`world/replicate.rs`): each within 32 m, one in three to the view's edge, a party member's one in six beyond.
- The server orders everything; clients predict and reconcile (`vox-core::predict`).
- A promoted watcher keeps its streaming state; a resume token is admitted only with the same account's sign-in token, for the world that issued it.

# Related Concepts
- [Decision: The World Editor](../decisions/world-editor.md)
- [vox-core](vox-core.md)
- [Quarter-metre blocks](quarter-metre-blocks-decision.md): protocol 10
- [Seamless transitions](../decisions/seamless-transitions.md): protocol 11
- [Streaming by view radius, as built](../decisions/streaming-by-view-as-built.md): protocol 12
- [Decision: Agent brains as data](../decisions/agent-brains-as-data.md): protocol 18
- [Decision: seamless crossings and shards](../decisions/seamless-crossings-and-shards.md): protocol 20
