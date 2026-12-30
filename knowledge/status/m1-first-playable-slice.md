---
type: Milestone
id: m1-first-playable-slice
title: "M1: the first playable slice"
description: "M1 is built and released in 0.9.0: a quest, a generated crypt fought in real time from above, loot and pay. Not yet played signed in on the live site."
tags:
  - milestone
  - m1
  - quest
  - combat
  - acceptance
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L1-L34"
    title: Scope and what done means
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L234-L287"
    title: The performance gate
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L368-L400"
    title: Owner defaults and what was deferred
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L10-L46"
    title: What shipped
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md
    title: Solo entry on vox.fail
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L237"
    title: The walk gate on 0.9.2
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md
    title: Later fixes and known issues
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md
    title: Outcome and lessons
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L36-L40"
    title: What is unverified
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L73-L80"
    title: What the scripted run does not check
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L1-L17"
    title: How the walk gate runs
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L1-L36"
    title: "0.9.2 fixes and known issues"
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: generated-crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: accept-the-m1-quest
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: walk-gate-results
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: m2-globe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Goal

M1 is the first playable slice of the engine. A player meets the Warden by Home's yard, enters a generated open-top crypt, fights rooms and the Crypt Lord in real time in the view from above, loots, hands the quest in and is paid. It runs on the existing directory (no realm split) and the cylinder planet.[^s1]

# Outcome

Built by 2026-12-24 and released in 0.9.0.[^s1][^s4]

- [The Crypt's Heart](../content/quest-crypt-heart.md): 150 coins and a ring. One bag per account follows you between worlds. The warrior is the default kit; a ranger is a desktop flag.[^s4]
- The server decides movement by default (`--authoritative-moves off` turns it off).[^s4]
- 0.9.0 needed a raid party. Since 0.9.1 vox.fail lets a lone signed-in player in.[^s4][^s5]
- 0.9.2 fixed the pulled-back walk and made the server move only players whose game sends a whole, new pose; 0.9.3 fixed missed quest steps. A changed client can still walk around with a character of no size.[^s12][^s7]

# How it was accepted

| Check | Result |
| --- | --- |
| `tools/dev/m1_accept.sh tools/witness/m1.witness` | Plays the quest with the real client; 55 steps, passed on the final code. It teleports between places, so walking the crypt is a hand check[^s8][^s10] |
| Frame time, target 16.7 ms median at zoom 13 | Met on one Radeon 890M laptop. The owner still sets the real target[^s2][^s3] |
| Walk gate, under 0.05 m | 14 of 18 runs on 2026-12-25; 10 of 10 on 0.9.2[^s1][^s6] |

The acceptance script runs with `--trust-moves`, so it does not test server-decided movement. The walk gate compares the server's step with a real client's in shadow mode, with authority off. Runs with authority on are listed in [Walk gate results](../measurements/walk-gate-results.md).[^s1][^s6][^s11]

# Not verified, not built

There is no record of a signed-in check of the quest, solo crypt entry or server-decided movement on the live site.[^s9] No PvP, no turn-based combat, no realm split, no lag compensation.[^s3]

# Lessons recorded

A clean merge can still be wrong; check the machine before trusting a bench; look at the pictures, because every check passed while the player stood outside the dungeon; a zero can mean nothing was measured.[^s8]

[^s1]: [Scope and what done means](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L1-L34)
[^s2]: [The performance gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L234-L287)
[^s3]: [Owner defaults and what was deferred](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L368-L400)
[^s4]: [What shipped](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L10-L46)
[^s5]: [Solo entry on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md)
[^s6]: [The walk gate on 0.9.2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L237)
[^s7]: [Later fixes and known issues](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md)
[^s8]: [Outcome and lessons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md)
[^s9]: [What is unverified](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L36-L40)
[^s10]: [What the scripted run does not check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L73-L80)
[^s11]: [How the walk gate runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L1-L17)
[^s12]: [0.9.2 fixes and known issues](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L1-L36)

## Related

- part-of: [Vox](../project/vox.md)
- relates-to: [The Crypt's Heart](../content/quest-crypt-heart.md)
- relates-to: [The Generated Crypt](../worlds/generated-crypt.md)
- relates-to: [Combat](../game/combat.md)
- relates-to: [Run the quest acceptance and the walk gate](../playbooks/accept-the-m1-quest.md)
- relates-to: [Walk gate results](../measurements/walk-gate-results.md)
- relates-to: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
- relates-to: [M2: the cube-sphere globe](m2-globe.md)
