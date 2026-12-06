---
type: Decision
title: "Decision: Agent Brains as Data, Luau at the Leaves, Luau in Signed Packs (accepted, not built)"
description: "ADR 0018 (2026-12-05; written as 0009, renumbered when main's vox.directory ADRs took 0009-0017): NPC and automaton brains are JSON behaviour trees interpreted in vox-core with Luau only at leaves (throttled), path costs are data profiles with no Luau per node, and signed packs may carry Luau as a script kind a world runs only by a per-pack opt-in."
tags: [decision, accepted, agents, npc, navigation, pathfinding, luau, signed-packs, behaviour-trees]
generated: { by: agent/mcp, at: "2026-12-06T03:01:49Z" }
status: stable
---

# Decision: agent brains as data, Luau at the leaves, Luau in signed packs

Accepted by the owner on 2026-12-05, in the stress test of `docs/design/ai-navigation.md` (bead `vox-11j`). Nothing is built. The full record is `docs/decisions/0018-agent-brains-as-data.md` (written as ADR 0009; renumbered 0018 when main's vox.directory ADRs took 0009 to 0017 first).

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

## Consequences

- `signed-packs.md` owner decision 2 ("data only") is amended.
- Trust in a signed pack's scripts rests on the publisher key plus the owner's opt-in.

# Related Concepts
- [Decision: Lua (Luau) Triggers, Run by the World Server (accepted, built)](lua-triggers.md): Agent brains reuse the Luau runtime and budgets of ADR 0003 for script leaves.
- [Content packs: never-reused id ranges, protocol 15, registry in the directory](content-packs.md): Content packs keep carrying scripts; ADR 0018 lets signed packs carry them too, behind a per-pack opt-in.
