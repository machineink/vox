---
type: Decision
id: reconnect-and-hello-rules
title: Reconnect and hello rules
description: A client sends Hello first on every socket, redials after a retryable goodbye with a capped backoff, and never waits for ever for Ready. These rules ended the "say hello first" loop.
tags:
  - networking
  - client
  - reconnect
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/reconnect-and-hello-rules.md
    title: "Old note: diagnosis and rules"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/session.rs#L1-L32"
    title: The session rules, timers and final reasons
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/link.rs#L60-L87"
    title: What may go out before the Hello
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L118-L126"
    title: What is held while packs load
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L139-L139"
    title: The server waits 10 s for a Hello
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L10-L35"
    title: "0.5.3 release notes"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L70-L72"
    title: Protocol 20 added the resume token
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L62-L77"
    title: What 0.5.3 did not prove
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L15-L19"
    title: The unticked vox.fail check
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.4.md#L12-L30"
    title: "0.5.4 moves the rules into session.rs"
links:
  - rel: relates-to
    to: world-loading
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: playtest-plan-in-six-goals
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

| Rule | What it means |
| --- | --- |
| Hello first, per socket | On a fresh socket only a `View` may go out before `Hello` or `Watch`. Anything else is dropped[^s3] |
| Statuses are not held | While packs load, only data and `Closed` wait[^s4] |
| Retry or stop | `say hello first` and `the world is closing` are retried. Every other goodbye is final and shown[^s2][^s6] |
| Backoff | 1, 2, 4, 8, 16 s, then `Lost the world`. `Ready` resets the count[^s2][^s6] |
| No frozen join | 30 s connected with no `Ready` leads to a rejoin, or back through the portal[^s2][^s6] |
| Explain corrections | A move the server refuses shows a notice, at most every 5 s[^s2][^s6] |

The server waits 10 s for a Hello and logs why a socket ended without one.[^s1][^s5]

# Why

In the 2026-12-06 playtest a second trip through a portal ended in a reconnect loop, and respawns froze. During a pack load the client held the link's "connected" status along with the data, so its Hello came too late. A queued movement could also reach a new socket first.[^s1]

# Today

The rules are pure functions in `client/session.rs`, with no engine and no clock, so they can be tested alone. They replaced the first patches in 0.5.4.[^s1][^s2][^s10] The old note lists that state machine as not yet done.[^s1] Since protocol 20, a `Hello` can also carry a world's resume token.[^s7]

`tools/witness/portal-return.witness` passes locally, but local worlds load no signed packs, so the pack-loading half of the "say hello first" bug is covered by unit tests only.[^s8] A second portal return with packs loading still needs a retest on vox.fail; its checklist box is unticked, and I found no record of one.[^s8][^s9]

[^s1]: [Old note: diagnosis and rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/reconnect-and-hello-rules.md)
[^s2]: [The session rules, timers and final reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/session.rs#L1-L32)
[^s3]: [What may go out before the Hello](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/link.rs#L60-L87)
[^s4]: [What is held while packs load](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L118-L126)
[^s5]: [The server waits 10 s for a Hello](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L139-L139)
[^s6]: [0.5.3 release notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L10-L35)
[^s7]: [Protocol 20 added the resume token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L70-L72)
[^s8]: [What 0.5.3 did not prove](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L62-L77)
[^s9]: [The unticked vox.fail check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L15-L19)
[^s10]: [0.5.4 moves the rules into session.rs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.4.md#L12-L30)

## Related

- relates-to: [World loading and reconnecting](../systems/world-loading.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [World crossings](../systems/world-crossings.md)
- relates-to: [The 2026-12-06 playtest in six goals](playtest-plan-in-six-goals.md)
