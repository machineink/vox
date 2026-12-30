---
type: System
id: authoritative-movement
title: Server-authoritative movement
description: The world server steps each signed-in player's body from their move commands and tells the client where it is; the client's pose no longer moves it.
tags:
  - server
  - movement
  - networking
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1-L44"
    title: Design, flag, gate and open gaps
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L45-L110"
    title: Command bank and known gaps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L134-L187"
    title: Constants and who is owned
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L1-L11"
    title: The shared step
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L129-L142"
    title: Flag defaults
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L312-L358"
    title: Pose handling
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L1-L25"
    title: The move budget
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L286-L305"
    title: Whether a felt push is believable
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L214-L262"
    title: Walk gate readings
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md
    title: Release 0.9.2
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md
    title: Release 0.9.3
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40"
    title: Unverified list
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L256-L257"
    title: Input cap
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L22-L22"
    title: Step rate
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L776-L779"
    title: The Moved message
links:
  - rel: derived-from
    to: authoritative-moves-on-by-default
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: clients-report-felt-pushes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: world-tick
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: client-prediction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it does

The client sends numbered move commands (`Input`, at most 16 per message). Each fast [tick](world-tick.md) the server steps its own copy of the body with `vox_core::movement`, the same step the client predicts with, at 60 steps a second. It then sends `Moved` with the last command number, place and speeds, and writes that place into the pose others receive.[^s1][^s4][^s13][^s14][^s15]

It is on by default (`--authoritative-moves on`); `off` goes back to trusting poses.[^s5]

# Who is exempt

Nobody is owned by the server with `--trust-moves` or with the flag off. Witnesses are not owned. Nor are guests in worlds with no sign-in.[^s3] Those keep the pose path, where a budget of distance checks positions. With `--trust-moves`, and for witnesses, only the world's bounds are checked.[^s6][^s7]

# Rules

- **Step bank.** Commands are spent against the server's clock: 60 steps a second plus 6 spare, up to 30 in the first 5 s after arrival. A backlog of more than 12 past the bank is dropped, and at most 120 wait.[^s2][^s3][^s14]
- **Walk gate on poses.** A body is stepped only while the player shows a new, readable pose within 0.25 s. So nobody walks on unseen.[^s1][^s3]
- **Felt pushes.** The client reports, behind its pose, the push it felt at each step. The server uses it if some body was near enough, on the same level and on the right side, within the last 0.8 s. Older clients get fixed-lag estimates.[^s2][^s3][^s8]
- **Outer check.** The older distance budget still judges the simulated places once a second.[^s1][^s3]
- **Corrections.** A pose out of bounds is dropped for an owned player, with no `Correct`. The client ignores an error under 5 cm and blends one up to 2 m.[^s2][^s6]

# Open gaps

- Players on the next planet tile push the client but not the server's body (vox-6p9).
- A pose of no size passes the pose check (vox-06l).
- A silent player hangs: no gravity without commands and poses.
- The server does not know edit mode, so editor flying differs.
- A closed doorway does not stop the server's body.

[^s1][^s2]

Release 0.9.3 says a step or two is still, rarely, lost on arrival.[^s11]

# Evidence

On 0.9.2, 10 scripted 150 s runs on Home in shadow mode (authority off) read a difference of 0 m. With authority on, a signed-in client crossed worlds in 7 runs with no snap and a worst difference of 0.075 m, on arriving in orbit, where the server also dropped 10 to 12 commands each time. These were tests on one machine.[^s1][^s9][^s10] Movement over a real network on vox.fail is listed as unverified: there is no record of anyone playing signed in there.[^s12]

[^s1]: [Design, flag, gate and open gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1-L44)
[^s2]: [Command bank and known gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L45-L110)
[^s3]: [Constants and who is owned](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L134-L187)
[^s4]: [The shared step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L1-L11)
[^s5]: [Flag defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L129-L142)
[^s6]: [Pose handling](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L312-L358)
[^s7]: [The move budget](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L1-L25)
[^s8]: [Whether a felt push is believable](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L286-L305)
[^s9]: [Walk gate readings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L214-L262)
[^s10]: [Release 0.9.2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md)
[^s11]: [Release 0.9.3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md)
[^s12]: [Unverified list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40)
[^s13]: [Input cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L256-L257)
[^s14]: [Step rate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L22-L22)
[^s15]: [The Moved message](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L776-L779)

## Related

- implements: [The server decides movement by default](../decisions/authoritative-moves-on-by-default.md)
- implements: [Clients report the push they felt](../decisions/clients-report-felt-pushes.md)
- part-of: [vox-server](../programs/vox-server.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- depends-on: [World tick and governor](world-tick.md)
- relates-to: [Client prediction](client-prediction.md)
- relates-to: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
