---
type: Decision
id: props-closed-behaviours
title: Prop behaviours are a closed list
description: A prop can only do what a fixed list of behaviours allows. It never runs code. Only the light and motion behaviours act today; the rest are parsed and checked but do nothing.
tags:
  - props
  - security
  - behaviours
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L110-L123"
    title: The behaviour table
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/props-closed-behaviours.md
    title: "Old note: the reasons"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L168-L182"
    title: The Behaviour enum
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L26-L30"
    title: The client runs light and motion
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L6"
    title: What is built and what is not
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/props.rs#L1-L22"
    title: What the server keeps of a prop
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L1-L7"
    title: Unknown behaviours are rejected
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L120-L146"
    title: What using a prop does
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L161-L165"
    title: A used prop may be a dungeon chest
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136"
    title: The builder leaves behaviours empty
links:
  - rel: relates-to
    to: props-are-a-third-kind
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: network-input-is-untrusted
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

A prop's behaviours come from a closed set: `light`, `seat`, `door`, `switch`, `readable`, `sound`, `motion` and `marker`. Each is data with parameters. A prop has no scripts.[^s1][^s2][^s3] `container` and `pickup` are named as later additions.[^s1]

Unknown behaviours and unknown fields are rejected when a definition is read.[^s7]

# Why

Props come from recipes (some written by language models), hand-made imports and later from players. Checked data cannot run code or reach the network, so any prop is as safe to accept as a block. State changes stay with the server, so a prop cannot be a way to cheat.[^s2]

A new kind of behaviour therefore needs a change to the server and clients, not just a new prop.[^s2]

# Today

| Behaviour | State |
| --- | --- |
| `light`, `motion` | Run by clients. Looks only[^s4] |
| `seat`, `door`, `switch`, `readable`, `sound`, `marker` | Defined in the type, but nothing runs them. Players can use a prop (`ToServer::Use`), but that only raises a script trigger or opens a dungeon chest[^s3][^s5][^s8][^s9] |

`vox-props` writes every prop with an empty behaviour list, so no prop in `data/props/` uses `light` or `motion` today.[^s10]

The server keeps only what its placement and collision rules need from a definition, not its behaviours.[^s6] [Luau triggers](../game/scripting.md) are a separate system.

The text of a `readable` is the one place a player's words would reach others through a prop. It needs the same filtering as names and chat before it is built.[^s2]

[^s1]: [The behaviour table](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L110-L123)
[^s2]: [Old note: the reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/props-closed-behaviours.md)
[^s3]: [The Behaviour enum](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L168-L182)
[^s4]: [The client runs light and motion](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L26-L30)
[^s5]: [What is built and what is not](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L6)
[^s6]: [What the server keeps of a prop](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/props.rs#L1-L22)
[^s7]: [Unknown behaviours are rejected](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L1-L7)
[^s8]: [What using a prop does](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L120-L146)
[^s9]: [A used prop may be a dungeon chest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L161-L165)
[^s10]: [The builder leaves behaviours empty](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136)

## Related

- amends: [Props are a third kind of thing](props-are-a-third-kind.md)
- relates-to: [Props](../game/props.md)
- relates-to: [Everything from the network is untrusted](../constraints/network-input-is-untrusted.md)
- relates-to: [Scripting (Luau triggers)](../game/scripting.md)
