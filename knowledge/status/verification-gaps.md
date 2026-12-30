---
type: Status Report
id: verification-gaps
title: What has never been run
description: "As of 2026-12-30: what is written but not known to have run on its real target. Windows, the live site and real GPUs are now partly covered; signed-in M1 play is not."
tags:
  - status
  - verification
  - testing
  - risk
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-01-30
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/verification-gaps.md
    title: The old list of gaps
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md#L12-L12"
    title: The owner's Windows playtest
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L803-L810"
    title: Witness runs on vox.fail
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/browser-measurements-2026-12-01.md#L1-L25"
    title: Chrome on a real GPU
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/README.md#L119-L123"
    title: Phones and weak chips not measured
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L25-L55"
    title: Vox Stream's build
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L188-L252"
    title: The macOS client build
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L18-L18"
    title: What was never exercised, 2026-11-22
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L36-L40"
    title: Unverified in 0.9
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L24-L44"
    title: DLSS and real players
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L208-L213"
    title: Load not measured
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L196-L205"
    title: Crossing timings on vox.fail
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L151-L162"
    title: "0.6.0's unverified items"
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L49-L75"
    title: Conformance and security review
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L94-L97"
    title: Cross-machine generation
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.4.md#L1-L20"
    title: Fixes made for the Steam Deck
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L62-L77"
    title: The portal return not reproduced with packs
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L15-L19"
    title: The unticked vox.fail check
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: current-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-register
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: walk-gate-results
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: accept-the-m1-quest
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The old list, re-checked

The old list said Windows had never run any of the code.[^s1] "No record" means I found none in the repository, not that nobody did it.

| Old gap | Now |
| --- | --- |
| Windows | Partly closed: the owner played the game (0.5.2) on Windows 11 with an RTX 5080.[^s2] No record for Vox Stream's installer |
| vox.fail itself | Closed: scripted witness runs passed against it[^s3] |
| Browser on a real GPU | Partly: measured in Chrome on a Radeon 890M.[^s4] Phones and weak chips not measured; no record for Safari or Firefox[^s5] |
| macOS never built | Built in CI; no record of anyone running it[^s7] |
| Controllers | No record of a controller pass. The Steam Deck fixes in 0.8.4 were about window size, frame time and the overlay, not input[^s16] |
| OBS virtual camera, live Twitch, YouTube, Kick, Whisper, stream sound, network voices, relay behind TLS, face capture, 30/60/144 fps by eye | No record. CI tests and builds Vox Stream without Whisper[^s1][^s6][^s8] |

# Open in the shared world

- Signed in on vox.fail, nobody has yet tested the quest, solo crypt entry or server-decided movement.[^s9]
- The bag routes on vox.fail.[^s9]
- A second portal return with signed packs loading. The local `portal-return.witness` loads none, so only unit tests cover that half of the [Hello fix](../decisions/reconnect-and-hello-rules.md), and I found no record of a retest on vox.fail.[^s17][^s18]
- Real players or a real network under load: only bots, at most 100, one world, one machine.[^s10][^s11]
- DLSS on an RTX card.[^s10]
- Crossing and wake times on vox.fail.[^s12]
- Shards on Cloudflare.[^s9]
- Whether planet edits are backed up in R2.[^s9]
- Identical planet generation on ARM64.[^s15]
- The OpenID Foundation conformance tests and an external security review.[^s14]
- Some 0.6.0 items were measured or built but never looked at on screen, and the owner's Steam Deck launcher checks were not done then.[^s13]

# How to close one

Run it on the real target and write down the build, the machine and the date. A passing count of zero can mean nothing was measured; see [Walk gate results](../measurements/walk-gate-results.md).

[^s1]: [The old list of gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/verification-gaps.md)
[^s2]: [The owner's Windows playtest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md#L12-L12)
[^s3]: [Witness runs on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L803-L810)
[^s4]: [Chrome on a real GPU](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/browser-measurements-2026-12-01.md#L1-L25)
[^s5]: [Phones and weak chips not measured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/README.md#L119-L123)
[^s6]: [Vox Stream's build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L25-L55)
[^s7]: [The macOS client build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L188-L252)
[^s8]: [What was never exercised, 2026-11-22](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L18-L18)
[^s9]: [Unverified in 0.9](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L36-L40)
[^s10]: [DLSS and real players](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L24-L44)
[^s11]: [Load not measured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L208-L213)
[^s12]: [Crossing timings on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L196-L205)
[^s13]: [0.6.0's unverified items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L151-L162)
[^s14]: [Conformance and security review](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L49-L75)
[^s15]: [Cross-machine generation](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L94-L97)
[^s16]: [Fixes made for the Steam Deck](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.4.md#L1-L20)
[^s17]: [The portal return not reproduced with packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L62-L77)
[^s18]: [The unticked vox.fail check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L15-L19)

## Related

- part-of: [Vox](../project/vox.md)
- relates-to: [Current state](current-state.md)
- relates-to: [Risk register](risk-register.md)
- relates-to: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
- relates-to: [Walk gate results](../measurements/walk-gate-results.md)
- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [Run the quest acceptance and the walk gate](../playbooks/accept-the-m1-quest.md)
