---
type: Decision
id: playtest-plan-in-six-goals
title: The 2026-12-06 playtest in six goals
description: The owner's Windows playtest of 0.5.2 became six ordered goals. Five shipped as releases 0.5.3 to 0.5.7. The sixth, one connected world, was a design first.
tags:
  - plan
  - playtest
  - releases
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md
    title: "Old note: the goals and owner decisions"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L1-L45"
    title: "0.5.3: reconnect fixes"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.4.md#L1-L40"
    title: "0.5.4: structure"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.5.md#L1-L45"
    title: "0.5.5: loading"
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.6.md
    title: "0.5.6: movement"
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.7.md
    title: "0.5.7: settlements"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0020-one-world-portals-and-instances.md#L1-L14"
    title: ADR 0020 status
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L1-L75"
    title: What to try after each release
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L21-L22"
    title: The merge rule for agents at 0.9.3
links:
  - rel: relates-to
    to: reconnect-and-hello-rules
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: loading-changes-g3
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: movement-feel-g4
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-settlements-g5
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0020-one-world-portals-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

The owner played 0.5.2 on Windows on 2026-12-06. The problems found became six goals, done in order, one pull request per goal. A targeted fix for the reconnect loop came first.[^s1]

| Goal | What | Where it stands |
| --- | --- | --- |
| G1 | Unblock and observe: [reconnect rules](reconnect-and-hello-rules.md), performance record in support bundles, a Windows client on every pull request | 0.5.3[^s1][^s2] |
| G2 | Structure: split the world server file, a client session state machine, `tracing`, lints | 0.5.4[^s3] |
| G3 | [Loading performance](loading-changes-g3.md) | 0.5.5[^s4] |
| G4 | [Movement feel](movement-feel-g4.md) and one clock | 0.5.6[^s5] |
| G5 | [Settlements](planet-settlements-g5.md) | 0.5.7[^s6] |
| G6 | One connected world: portals and instancing, design first | [ADR 0020](adr-0020-one-world-portals-and-instances.md), still marked proposed[^s7] |

# Why

The player liked the light, weather and wildlife, and reported stutter, late shadows, slow loading in flight, a reconnect loop, frozen respawns, sliding movement, no walk animation, fast time and unexplained moves back.[^s1]

# Other choices taken then

`tracing` became the servers' logging base; Tracy and tokio-console stay opt-in. The planet day stays 24 minutes. At the time, agents were not to merge or tag anything; `AGENTS.md` has the rule now.[^s1][^s9]

The old note also says teleport should be open to everyone behind a per-world `teleport` setting. This note did not find such a setting.[^s1]

# Today

A playtest checklist lists what to try after 0.5.3 to 0.5.7. The boxes in the repository are unticked, so it does not record what the owner confirmed.[^s8]

[^s1]: [Old note: the goals and owner decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md)
[^s2]: [0.5.3: reconnect fixes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.3.md#L1-L45)
[^s3]: [0.5.4: structure](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.4.md#L1-L40)
[^s4]: [0.5.5: loading](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.5.md#L1-L45)
[^s5]: [0.5.6: movement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.6.md)
[^s6]: [0.5.7: settlements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.7.md)
[^s7]: [ADR 0020 status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0020-one-world-portals-and-instances.md#L1-L14)
[^s8]: [What to try after each release](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/playtest/checklist.md#L1-L75)
[^s9]: [The merge rule for agents at 0.9.3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L21-L22)

## Related

- relates-to: [Reconnect and hello rules](reconnect-and-hello-rules.md)
- relates-to: [Loading work in 0.5.5](loading-changes-g3.md)
- relates-to: [Movement feel in 0.5.6](movement-feel-g4.md)
- relates-to: [Generated settlements in 0.5.7](planet-settlements-g5.md)
- relates-to: [ADR 0020: One connected world](adr-0020-one-world-portals-and-instances.md)
