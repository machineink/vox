---
type: System
id: client-prediction
title: Client prediction
description: "The client shows its own block edits and steps at once, then reconciles them with what the server says: edits by id, movement by replaying commands."
tags:
  - client
  - movement
  - networking
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/predict.rs#L1-L30"
    title: The predicted view
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/predict.rs#L73-L139"
    title: Edits, confirmation and refusal
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L1-L68"
    title: Movement prediction design and constants
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L111-L135"
    title: Holding steps during a crossing
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L241-L268"
    title: Acknowledging commands
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L338-L458"
    title: Reconciling with Moved
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L1-L11"
    title: The shared step
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Edits

`vox_core::predict::View` holds the blocks the server has confirmed, with the player's own unanswered edits on top.[^s1]

- An edit is checked locally (in bounds, known block, a change) and shown at once under a new id.[^s2]
- When the server's `Applied` edit carries this player's number and that id, the pending edit is dropped.[^s2]
- A `Refused` id is removed, so the block reverts.[^s2]
- A cell whose predicted block differs from the confirmed one reads no state (char, wet and so on).[^s2]

# Movement

The client steps its body at a fixed 60 Hz with the same [`vox_core` step](../crates/vox-core.md) the server uses. Each step is a numbered command kept in a ring of 120 (2 s). Frames draw between the last two steps.[^s3][^s7]

Unsent commands go as `Input` before each `Pose`, at most two messages at a time, with the push felt at each step.[^s3]

When `Moved` arrives, the client drops the commands the server has run, starts from the server's state and replays the rest.[^s3][^s5]

| Error | What happens |
| --- | --- |
| Under 5 cm | Ignored |
| 5 cm to 2 m | Body moved at once; the drawing blends over 0.1 s |
| Over 2 m | Snap |

[^s3][^s6]

While crossing to a world not yet greeted, the client walks at most 8 commands ahead, so the new server does not start far behind.[^s3][^s4]

# Limits

The server walks with default tuning. A client with `VOX_FEEL_*` changes, or an editor flying at edit speed, differs and is pulled back.[^s3] See [authoritative movement](authoritative-movement.md).[^s3]

[^s1]: [The predicted view](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/predict.rs#L1-L30)
[^s2]: [Edits, confirmation and refusal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/predict.rs#L73-L139)
[^s3]: [Movement prediction design and constants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L1-L68)
[^s4]: [Holding steps during a crossing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L111-L135)
[^s5]: [Acknowledging commands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L241-L268)
[^s6]: [Reconciling with Moved](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L338-L458)
[^s7]: [The shared step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L1-L11)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- depends-on: [vox-core](../crates/vox-core.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [Server-authoritative movement](authoritative-movement.md)
