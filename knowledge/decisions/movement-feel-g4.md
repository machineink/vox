---
type: Decision
id: movement-feel-g4
title: Movement feel in 0.5.6
description: Release 0.5.6 raised walk, run and fly speeds, added ground acceleration, eased slowdowns, chose the walk clip from measured speed and gave planet and orbit one clock. The numbers now live in vox-core.
tags:
  - movement
  - animation
  - clock
  - feel
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.6.md
    title: "0.5.6 release notes"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L1-L50"
    title: The shared walk step and its numbers
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/feel.rs#L1-L34"
    title: Client feel module and overrides
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/movement-feel-g4.md
    title: "Old note: decisions of 0.5.6"
links:
  - rel: relates-to
    to: movement-feel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: client-prediction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: playtest-plan-in-six-goals
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

| Number | Value (was) |
| --- | --- |
| Walk, run, fly | 4.5, 7.5, 9 m/s (3.2, 6, 7); climbing in flight 8 m/s[^s1][^s2] |
| Jump height | 0.9 m (0.7)[^s1][^s2] |
| Ground acceleration, deceleration | 40, 60 m/s^2; 0.35 of that in the air[^s2] |
| Turn rate | 25 per second[^s2] |
| Biome slowdown | to 90% at most (was 75%)[^s1][^s2] |

The walk and run clips follow the speed the body really moves at, not the keys, and a fall pose shows in the air. A world above a planet takes the planet's clock over the tile below, so the sun does not jump on the way down. The day stays 24 minutes.[^s1][^s4]

# Why

The playtest of 2026-12-06 found movement slow and like skating on ice, with no walk animation and time jumping.[^s3][^s4] All speeds stay under the server's move check, with room for the push between players.[^s3]

# Today

The numbers moved. They are now in `vox_core::movement`, a pure 60 Hz step that the client predicts with and the server replays with. `client/feel.rs` re-exports them.[^s2][^s3] Older notes and the release notes say they live in `feel.rs`.[^s1][^s4]

On the desktop, `VOX_FEEL_*` variables still try other values, clamped to 10 m/s sideways and 8 m/s up. The browser always uses the defaults.[^s3] See [Server-authoritative movement](../systems/authoritative-movement.md) for how the server uses the same step.[^s2]

[^s1]: [0.5.6 release notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.6.md)
[^s2]: [The shared walk step and its numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L1-L50)
[^s3]: [Client feel module and overrides](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/feel.rs#L1-L34)
[^s4]: [Old note: decisions of 0.5.6](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/movement-feel-g4.md)

## Related

- relates-to: [Movement feel](../game/movement-feel.md)
- relates-to: [Client prediction](../systems/client-prediction.md)
- relates-to: [Server-authoritative movement](../systems/authoritative-movement.md)
- relates-to: [The 2026-12-06 playtest in six goals](playtest-plan-in-six-goals.md)
