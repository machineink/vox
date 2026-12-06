---
type: Decision
title: "Decision: Agent Brains as Data, Luau at the Leaves, Luau in Signed Packs (accepted; N0 to N3 built)"
description: "ADR 0018 (2026-12-05; written as 0009, renumbered when main's vox.directory ADRs took 0009-0017): NPC and automaton brains are JSON behaviour trees interpreted in vox-core with Luau only at leaves (throttled), path costs are data profiles with no Luau per node, and signed packs may carry Luau as a script kind a world runs only by a per-pack opt-in."
tags: [decision, accepted, agents, npc, navigation, pathfinding, luau, signed-packs, behaviour-trees]
generated: { by: agent/mcp, at: "2026-12-06T12:33:28Z" }
status: stable
---

# Decision: agent brains as data, Luau at the leaves, Luau in signed packs

Accepted by the owner on 2026-12-05, in the stress test of `docs/design/ai-navigation.md` (bead `vox-11j`). Phases N0 to N3 are built (epic `vox-agt`, 2026-12-06, release 0.5.0); N4 on (long routes, Luau leaves, dialogue, packs, nav links, damage) are not. The full record is `docs/decisions/0018-agent-brains-as-data.md` (written as ADR 0009; renumbered 0018 when main's vox.directory ADRs took 0009 to 0017 first).

## Decision

- **Brains are JSON behaviour trees**, interpreted by Rust in `vox-core` (`brain`). The node kinds are a closed list, grown only when two packs are found faking a kind with `script` nodes.
- **Luau only at the leaves.** A `script` node, or a whole Luau brain, is called at most every 5 ticks, inside the existing scripting budgets (32 calls and 2 ms a tick).
- **No Luau callback per path node.** Search is Rust (two-level: chunk portals, then block A* in a corridor). Tuning is a JSON nav profile: size, step, drop, costs per block flag, tag and name, caps, heuristic weight.
- **Luau may ship in signed packs** as a new `script` kind, run only by world servers under the Pack authority; clients never fetch it. A world runs a signed pack's scripts only with `"scripts": true` in its entry for that pack. The same per-pack opt-in pattern covers `"may_damage"` and `"live"` (live reload).

## Why

- 128 awake agents at 10 Hz need 1,280 brain ticks a second; the scripting runtime allows 320 calls a second.
- A Luau cost per path node would use up the tick's 2 ms in one search.
- The opt-in stands in for a moderator's reading. Without it, a texture pack named by `min_version` could start running code at the next restart.

## Owner decisions recorded with it

- Per-player NPC memory lives in each world server's database.
- Agents may hurt players.
- Agents never leave their world (no portals, no tile edges).
- A running world takes new pack versions only when configured to.
- 2026-12-06: release 0.5.0 is held for N3, and N3 adds no wire bump of its own: `ToClient::Agents` is appended to protocol 18, which 0.5.0 already bumped (see `architecture/wire-protocol`).
- 2026-12-06: the first villager lives on Home's landing tile (the live planet), not a test world.

## As built (N0 to N3)

- **The villager is level data.** `data/levels/yard.json` places it (`world.agents`: `def`, `at` in blocks, `leash_m`, `params`?) and `data/levels/yard.agents/` holds `defs.json`, `brains/wander.json` and `profiles/walker.json`; `vox-convert --all` copies them into `data/worlds/yard/` (its walk skips `<stem>.agents/` and `<stem>.scripts/`). It looks like `cat_gardener`, an animal (no real-person likenesses).
- **Places bring agents to planet tiles** (`bins/vox-server/src/agents/places.rs`): a tile's agent files are the merge of its places' (the same file twice counts once; a clash is logged and the tile runs no agents), and a place's placed agents move onto the tile once, recorded by the meta row `place_agents:<place>`, written in one transaction with the puts. A tile made before the place had agents (vox.fail's landing tile) gets them at its next open, and an agent an editor removes is not put back. The mark does not count: an agent added later to a place already marked does not reach that tile.
- **Clients** (`vox-world::agents`) draw each agent as its own glTF scene with idle and walk clips, 0.2 s behind the newest sample (stretched up to 0.6 s), at most 1,024; players are pushed off agents on the client only.

## Consequences

- `signed-packs.md` owner decision 2 ("data only") is amended.
- Trust in a signed pack's scripts rests on the publisher key plus the owner's opt-in.
- Adding a second agent to the yard later needs a new place, or an editor placing it on the tile, because the yard's mark is already written on the landing tile.

# Related Concepts
- [Decision: Lua (Luau) Triggers, Run by the World Server (accepted, built)](lua-triggers.md): Agent brains reuse the Luau runtime and budgets of ADR 0003 for script leaves.
- [Content packs: never-reused id ranges, protocol 15, registry in the directory](content-packs.md): Content packs keep carrying scripts; ADR 0018 lets signed packs carry them too, behind a per-pack opt-in.
- [World Wire Protocol](../architecture/wire-protocol.md): `ToClient::Agents` under protocol 18.
