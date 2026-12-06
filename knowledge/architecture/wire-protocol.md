---
type: Architecture
title: World Wire Protocol (PROTOCOL = 18)
description: "The message set between a world server and its players, how it is encoded, and what each protocol version added (12: streaming by view; 15: content packs; 17: triggers, Use, UseBlock, signed packs, Charged; 18: release 0.5.0's ghosts, health, copy and paste, and agents)."
tags: [architecture, protocol, networking, postcard]
generated: { by: agent/mcp, at: "2026-12-06T12:33:28Z" }
status: stable
governance: constraint
code_refs: [crates/vox-core/src/wire.rs, crates/vox-world/src/proto.rs]
---

# World Wire Protocol

Defined in `crates/vox-core/src/wire.rs` (`pub const PROTOCOL: u32 = 18`). Each WebSocket **binary** message is one postcard-encoded value. Bump the constant whenever messages change in a way old players cannot read; the server refuses a wrong version.

## Messages
**ToServer**:
- `Hello {protocol, name, avatar: Vec<u8>, token: Option<String>}`, `Edit {id, cell, block}`, `Pose {at, blob}`, a weather change, and `Watch {protocol}`.
- `Through {portal, side, motion}` (protocol 6; `motion` since 11): go through a portal. The world checks you're in the doorway, holds `motion` to what a player can do, and answers `Travel`.
- `Voice(VoicePacket)` (protocol 7).
- The entity messages of protocol 9 (below), appended last: `Put`, `Remove`, `Build`, `Unbuild`.
- `View(View {centre, radius, rings, budget_kbps})` (protocol 12). One may come **before** `Hello` or `Watch`, and then joining sends only what it covers.

**ToClient**:
- `Welcome {you, world, palette, block_size, bounds, spawn, settings (JSON string), name}`. `block_size` is 0.25 since protocol 10. For a client that sent a view, `settings` carries `view_radius`, the radius granted in chunks.
- `Chunk {key, version, data}` (run-length encoded), `Ready`, `Joined {player, name, avatar}`, `Left`.
- `Edits(Vec<Applied{seq, player, id, cell, block}>)`, `Refused {id, why}`, `Pose`, `Weather` (a `weather::Keyframe`), `Bye {why}`.
- Added last, so older clients ignore it, `Correct {at}`: the server's answer to an impossible position, telling the client to go back.
- `Travel {url, ticket, arrive, motion, frame}` (protocol 6; `motion` and `frame` since 11): connect there, say hello with the one-use ticket, and arrive where that world puts you, still moving as `motion` says.
- `Notice {text}`, added after `Travel` with the raid objectives under protocol 6: something everyone in the world should know, such as a dungeon's objective reached, shown for a moment. Protocol 9 also uses it for the counts after an `Unbuild`.
- `Voice {player, packet}` (protocol 7).
- The entity messages `Entities`, `EntityRefused`, `EntityDone` (protocol 9).
- `Prepare {url, ticket, frame}` and `DoorState {portal, state}` (protocol 11).
- `FarTile {key, depth, bytes}` (protocol 12): the far-field octree of one 256 m tile, checked with `far_tile_ok`.

New messages always go last, so older ones keep their numbers; a test pins each one's first byte. `Pose`, `Weather` and `Voice` are *droppable*: a newer one follows, so a full queue drops them instead of disconnecting the player. Everything else is reliable.

**Voice (protocol 7).** `VoicePacket {channel (0 nearby, 1 party), seq, samples (320), pred, index (<= 88), data (160 bytes)}`: 20 ms of 16 kHz mono IMA ADPCM, about 190 bytes encoded. `VoicePacket::valid()` checks all four limits. The server decides who hears a packet (see `decisions/world-voice-chat`). Watchers neither send nor receive it, and the version check refuses old clients.

**Weather keyframes (protocol 8).** `Keyframe {climate, time, sun, size, cell, origin, seed, fields (7 per cell), rain (per column), ground (per column)}`, all quantised to `u16`. `ground` is how full the ground's dips are (puddles; see `architecture/ground-relief-design`). `Weather::from_keyframe` checks every length against the grid size.

**Entities (protocol 9).** The things placed in a world beside its blocks (`vox_core::entity::Component`: portals, spawn, objective, settings, props, nodes; triggers since 17, placed agents since 18).
- After the chunks and before `Ready`, the server sends every entity in `Entities(Vec<EntityChange{seq, entity, component: Option}>)` batches. Each batch holds at most `ENTITIES_PER_MESSAGE` (512) and is split to stay under `MAX_MESSAGE` (64 KiB), which is also the server's WebSocket frame cap.
- A later change (placed, changed, or removed as `component: None`) takes the next edit `seq`, shared with block edits, so everyone sees one order.
- Client to server:
  - `Put {id, entity: Option<EntityId>, expect: Option<u64>, component}`: a new entity when `entity` is None. `expect` is the seq the sender last saw; an older one is refused `Changed`.
  - `Remove {id, entity, expect}`.
  - `Build {id, node}`: expand a node's recipe into blocks.
  - `Unbuild {id, build}`: undo the build made as request `build`, putting back blocks that have not changed since.
- Answers go to the sender only:
  - `EntityRefused {id, why: EntityWhy}`.
  - `EntityDone {id, entity, seq}`, for an applied Put or Remove, sent after the `Entities` that carries it.
  - An applied Unbuild is answered under its `id`, followed by a `Notice` with the counts.
- `EntityWhy`: `NotYours, Outside, TooFar, TooMany, TooBig, Blocked, BadDest, NoSuchProp, CantAfford, TooFast, Changed, Unavailable, Invalid`, and last `NoSupport` (a prop with nothing under, behind or over it to stand on). `Why` (block edits) gained `Blocked` at the end: a placed prop stands in that cell.

**Quarter-metre blocks (protocol 10).** No message changed. Every position, size and level is now in 0.25 m blocks, so a client from before must not come in.

**Crossings (protocol 11, ADR 0004, `vox-81l.2`).** `vox_core::travel` holds the shared rules:
- `Frame {offset, turn}`: a point here is `turn(p) + offset` there (a rotation about y, as glam's). `Door::frame(side)` gives a doorway's, which maps points exactly as `Door::carry`; an atlas edge's is a move of one tile. `Frame::valid()` checks one from the network.
- `Motion {velocity (blocks/s), yaw}`: `sane(block_size)` holds it to the move check's limits (`moves::MAX_SPEED` sideways, `MAX_RISE` up, `MAX_FALL` down) and makes nonsense still; `through(frame)` turns it into the far frame.
- The client sends its motion with `Through`; the origin world holds it sane, turns it through the frame, and asks the directory (`/api/world/travel` takes an optional `motion`, held sane again). The signed `Ticket` carries `motion`. The client arrives still falling (`Arrival::vy`); walking comes from the player's own input.
- `Prepare` (the far side ahead of time) and `DoorState` (`travel::DoorState`: Unknown, Open, Waking, Unlinked, Restricted(Party | Full | SignIn)) are defined. The client keeps doorway states (`vox-81l.8`); `Prepare` waits on `vox-81l.3`.

**Streaming (protocol 12, `vox-cti.6` to `.8`).**
- **The client's view.** `View::sane` caps a view at 64 chunks and 8 rings, before the world's own limit (`view_radius_m` 128 m, 3 rings). The client sends its view before saying hello, and again on each new chunk (never while watching).
- **What the server does with it.** It sends the nearest chunks first, paced to the budget. Edits go only to players whose view holds the chunk, but a player always gets their own. Views are capped at 10 a second.
- **Old clients.** Clients that send no view get everything.
- How it works: [Streaming by view radius, as built](../decisions/streaming-by-view-as-built.md).

## Version history (from docs/PROJECT.md; v3 is not documented)
| Version | Change |
| --- | --- |
| 1 | First slice: chunks, edits, poses |
| 2 | The world's settings (sky, time, clouds, hotbar) travel with the welcome |
| 4 | Hello carries the sign-in token; welcome carries the name you go by |
| 5 | `Why::Claimed`: edits inside someone else's plot are refused |
| 6 | Travel by the server: `ToServer::Through`, `ToClient::Travel` with a ticket |
| 7 | Voice: `ToServer::Voice`, `ToClient::Voice` (droppable); the world's settings carry `voice_radius` |
| 8 | Weather keyframes carry the ground's water (`Keyframe::ground`) for puddles; world settings may carry `relief` (no version change needed for that) |
| 9 | World entities: `Put`, `Remove`, `Build`, `Unbuild`; `Entities`, `EntityRefused`, `EntityDone` (see `decisions/world-editor`) |
| 10 | Quarter-metre blocks in every world (`architecture/quarter-metre-blocks-decision`) |
| 11 | Crossings carry motion and a frame; `Prepare`, `DoorState` (ADR 0004) |
| 12 | Streaming by view: `ToServer::View` (also before `Hello`), `ToClient::FarTile` |

## Separate protocol
Shows (host, guest, viewers) use a different format in `crates/vox-world/src/proto.rs`, carried by `vox-relay`. See `architecture/show-networking`.

## Design rules
- Poses are opaque to the server: it only needs where the player stands.
- The server orders everything; clients predict and reconcile (`vox-core::predict`).
- Known protocol gap: the hello carries the model only, so other players do not see what you wear. Fixing it needs a version bump (risk 29).

## Later versions (13-18)
From the history comment on `PROTOCOL` in `wire.rs`:
- **13**: per-block state (`ToClient::ChunkState`, `ToClient::State`, `Keyframe::snow`).
- **14**: box fills and rights (`ToServer::Fill`, `ToClient::FillDone`, `ToClient::Rights`).
- **15**: content packs (`ToClient::Packs`, `PackRef`, a trailing `packs` list on `Travel` and `Prepare`; a hard bump).
- **16**: respawning (`ToServer::Respawn`).
- **17**: scripting (ADR 0003): `Component::Trigger` (clients store triggers but never run them), `ToServer::Use { prop }` (sent once per press on a prop within reach; the server checks reach and a 4-a-second use bucket and raises `use` events), `EntityWhy::NoSuchScript`. Also under 17 (unreleased together, owner 2026-12-03): the block catalogue and signed packs: `ToClient::Welcome` gains a trailing `signed_packs` list (`PackUse`, checked by `sane_signed_packs`), `ToServer::UseBlock { id, cell }` (index 15, after `Use`: a lever, door, gate, trapdoor or button used; the server checks reach, rights and the edit rate), `state::Kind::Charged` (6), and the reserved players `CIRCUIT_PLAYER` (u32::MAX - 2), `REACTION_PLAYER` (u32::MAX - 3) and `SCRIPT_PLAYER` (u32::MAX - 4).
- **18** (release 0.5.0): `ToClient::Ghost`, `Health`, `CopyDone`, `Elsewhere`; `ToServer::Copy`, `Paste`; char in version 2 far tiles. Agents (N3 of `docs/design/ai-navigation.md`, owner 2026-12-06: hold 0.5.0 for N3 and add no bump) join it: `Component::Agent` among the entities, and `ToClient::Agents(Vec<AgentChange>)` appended after `Elsewhere` (first byte 30). `AgentChange` is `Appear {id, look, name, at, yaw}`, `Move {id, at, yaw, anim, tick}` or `Gone {id}`; `at` is in sixteenths of a block (`AGENT_UNITS`), `yaw` in 256 steps, at most `MAX_AGENT_CHANGES` (256) a message, checked by `sane_agents`. The server sends agents within 16 m every tick and the rest every fifth, at most 64 changes a player a tick.

# Related Concepts
- [Decision: The World Editor](../decisions/world-editor.md): why the entity messages exist
- [vox-core](vox-core.md): the entity and edit rules behind them
- [Quarter-metre blocks](quarter-metre-blocks-decision.md): protocol 10
- [Seamless transitions](../decisions/seamless-transitions.md): protocol 11
- [Streaming by view radius, as built](../decisions/streaming-by-view-as-built.md): protocol 12
- [Decision: Agent brains as data](../decisions/agent-brains-as-data.md): the agents of protocol 18
