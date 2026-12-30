---
type: Decision
id: clients-report-felt-pushes
title: Clients report the push they felt
description: Since 0.9.2 a client tells the server which push from other bodies it felt at each step, appended to its pose, so both walks agree. The protocol stayed at version 22.
tags:
  - movement
  - protocol
  - server
  - release-0-9
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pose.rs#L52-L65"
    title: The Felt record
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L14-L36"
    title: "0.9.2 release notes"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L98-L102"
    title: How the server uses it
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1124-L1141"
    title: The check and the cap on a claimed push
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L315-L325"
    title: Stripped before relaying
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L81"
    title: Protocol version 22
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L180"
    title: The 0.8 s window
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L283-L288"
    title: The cap on a push
links:
  - rel: relates-to
    to: authoritative-moves-on-by-default
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: network-input-is-untrusted
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

A client writes the pushes it felt (`vox_core::pose::Felt`) after the pose that follows the steps in which it felt them.[^s1]

# Why

The client knows where it saw the others; the server can only guess. The two walks parted at every contact, by up to 25 cm, and the player was moved back.[^s1][^s2]

# No protocol bump

The extra bytes sit behind the pose. Older readers skip bytes past it, so older servers and clients are unaffected, and the version stayed 22.[^s1][^s6]

# Today

The server does not simply believe the report:

- It uses a push only if some body was where it could have given that push a moment before (within 0.8 s).[^s3][^s4][^s7]
- The push is capped at what the shared push rule could give.[^s4][^s8]
- A client that reports no push is not nudged, which moves nobody else.[^s4]
- A client that sends no report (before 0.9.2) gets the server's own estimate, from where others were a fixed time ago.[^s3]
- The server removes the extra bytes before passing the pose to other players.[^s5]

Still open: players on the next planet tile push the client but not the server's body.[^s2]

[^s1]: [The Felt record](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pose.rs#L52-L65)
[^s2]: [0.9.2 release notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L14-L36)
[^s3]: [How the server uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L98-L102)
[^s4]: [The check and the cap on a claimed push](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1124-L1141)
[^s5]: [Stripped before relaying](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L315-L325)
[^s6]: [Protocol version 22](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L81)
[^s7]: [The 0.8 s window](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L180)
[^s8]: [The cap on a push](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L283-L288)

## Related

- amends: [The server decides movement by default](authoritative-moves-on-by-default.md)
- relates-to: [Server-authoritative movement](../systems/authoritative-movement.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [Everything from the network is untrusted](../constraints/network-input-is-untrusted.md)
