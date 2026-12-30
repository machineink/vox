---
type: Decision
id: adr-0018-agent-brains-as-data
title: "ADR 0018: Agent brains as data"
description: NPC brains are JSON behaviour trees run by Rust in vox-core, path costs are data, Luau is only at the leaves. Trees, dialogue and long routes are built; no Luau reaches agents, and signed packs carry none.
tags:
  - decision
  - agents
  - navigation
  - scripting
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0018-agent-brains-as-data.md
    title: ADR 0018
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/brain.rs#L59-L70"
    title: The node kinds
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/brain.rs#L1-L13"
    title: The tree reader and interpreter
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L628-L650"
    title: What N0 to N3 built
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L814-L875"
    title: Long routes, acts, dialogue and memory as built
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L76-L94"
    title: Signed pack entry kinds
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L545-L596"
    title: Agent attacks, dropped where damage is off
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/agent-brains-as-data.md
    title: Earlier note on this decision
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L443-L527"
    title: Packs, script opt-in and live reload as designed
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L56-L64"
    title: Owner decisions of 2026-12-05
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L739-L750"
    title: "A world's signed pack entry: no scripts, may_damage or live key"
links:
  - rel: relates-to
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0003-lua-triggers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

- Brains are behaviour trees written as JSON and interpreted in `vox-core`. The list of node kinds is closed.[^s1]
- Luau only at the leaves: a `script` node, or a whole Luau brain, runs at most every 5 ticks inside the existing script budgets. There is no Luau callback per path node; path costs are a JSON profile.[^s1]
- Signed packs may carry Luau as a `script` kind, run only by world servers, and only when the world's entry for that pack says `"scripts": true`. Similar opt-ins cover pack agents doing damage and live reload.[^s1]

Accepted by the owner on 2026-12-05.[^s1]

The owner also decided then: each world server keeps per-player NPC memory in its own database, agents may hurt players, agents never leave their world (no portal or tile edge), and a running world takes a new pack version only when configured to.[^s10]

# Why

A new tree, path cost or line of dialogue should ship with no recompile. 128 awake agents at 10 Hz need 1,280 brain ticks a second, far over the script budget. A Luau cost per path node would spend the tick's time in one search.[^s1]

# Alternatives

Luau for every brain, brains in Rust, GOAP or HTN planners, a Luau path cost, data-only signed packs and script packs with no opt-in were all rejected.[^s1]

# Today

The record still says "not built". That is out of date.[^s1][^s4] An older note said phases N4 onward were not built, which is also out of date.[^s8][^s5]

| Piece | State |
| --- | --- |
| Tree reader and interpreter, agents on server and client | Built[^s3][^s4] |
| Long routes, `say` and animation, dialogue with per-player memory | Built[^s5] |
| Attacks by agents | Built; dropped where the world has damage off[^s7] |
| `script` nodes and Luau brains | Not built: there is no such node kind[^s2] |
| `script` kind in signed packs, its opt-in, damage opt-in, live reload | Not built: the pack kinds have no `script`[^s6][^s9][^s11] |

The node list has since grown by code, with kinds such as `sell`, `strike`, `ability` and `place`, not through the "two packs fake it with `script`" rule, which cannot apply yet.[^s2][^s1] The blackboard holds 32 keys, not the design's 4 KiB.[^s3] How agents behave now is in [Agents](../game/agents.md).

[^s1]: [ADR 0018](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0018-agent-brains-as-data.md)
[^s2]: [The node kinds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/brain.rs#L59-L70)
[^s3]: [The tree reader and interpreter](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/brain.rs#L1-L13)
[^s4]: [What N0 to N3 built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L628-L650)
[^s5]: [Long routes, acts, dialogue and memory as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L814-L875)
[^s6]: [Signed pack entry kinds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L76-L94)
[^s7]: [Agent attacks, dropped where damage is off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L545-L596)
[^s8]: [Earlier note on this decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/agent-brains-as-data.md)
[^s9]: [Packs, script opt-in and live reload as designed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L443-L527)
[^s10]: [Owner decisions of 2026-12-05](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L56-L64)
[^s11]: [A world's signed pack entry: no scripts, may_damage or live key](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L739-L750)

## Related

- relates-to: [Agents (people, animals and monsters)](../game/agents.md)
- relates-to: [ADR 0003: Luau triggers run by the world server](adr-0003-lua-triggers.md)
- relates-to: [vox-core](../crates/vox-core.md)
- relates-to: [Signed pack](../formats/signed-pack.md)
