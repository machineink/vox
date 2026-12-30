---
type: System
id: world-tick
title: World tick and governor
description: One thread owns each world; a 100 ms tick and a fast tick (25 Hz by default) drive it, and a governor skips optional work when ticks run over budget.
tags:
  - server
  - performance
  - simulation
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L139-L270"
    title: The world loop and tick order
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L501-L538"
    title: World thread and the two beats
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/fast.rs#L1-L80"
    title: The fast tick
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L225-L229"
    title: Default fast rate
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L445-L446"
    title: Fast rate clamp
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/governor.rs#L1-L84"
    title: Governor rules and constants
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L31-L124"
    title: Sim steps and shedding
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L18-L22"
    title: Sim tick length
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/settings_rules.rs#L98-L110"
    title: Switches and budget setting
links:
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: interest-and-replication
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it does

Each world runs on its own thread, which is the only owner of its state. Connections and other tasks send it events over one queue.[^s1][^s2]

| Beat | Rate | Work |
| --- | --- | --- |
| Tick | every 100 ms | Borders, weather, saves, builds, light, sim, scripts, agents, states, streaming, health, doors |
| Fast | 25 Hz (`--fast-hz`, 10 to 60) | Walks, combat, position history, `Moved`, poses |

[^s1][^s2][^s3][^s4][^s5]

Each beat skips missed intervals and sends nothing while its last event is still waiting, so a stalled thread does not get a pile of ticks.[^s2][^s3] A fast step is told at most 0.25 s. A world with no players skips walks and poses, but still steps combat.[^s3]

Fire, snow, wetness, decay, water, circuits and reactions run on a slower sim tick of 500 ms, at most four in one pass after a stall.[^s7][^s8]

# Governor

The budget is 60 ms of a 100 ms tick. A world setting `tick_budget_ms` can set 10 to 90.[^s6][^s9]

- After 5 ticks in a row over budget, optional steps are skipped.
- After 20 ticks in a row under 70% of the budget, they return.

[^s6]

| Skipped | Never skipped |
| --- | --- |
| Weather keyframes, light, lightning, fire, snow, wetness, decay, water | Joins, messages, edits, circuits, reactions, drops, scripts, agents, streaming, health, saves |

The weather's clock still advances while shedding.[^s1][^s6][^s7] The fast tick is not counted, because nothing in it is optional.[^s3][^s6]

World settings can also switch off `weather`, `light`, `water` and `fire` under `"sim"`.[^s9]

[^s1]: [The world loop and tick order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L139-L270)
[^s2]: [World thread and the two beats](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L501-L538)
[^s3]: [The fast tick](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/fast.rs#L1-L80)
[^s4]: [Default fast rate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L225-L229)
[^s5]: [Fast rate clamp](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L445-L446)
[^s6]: [Governor rules and constants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/governor.rs#L1-L84)
[^s7]: [Sim steps and shedding](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L31-L124)
[^s8]: [Sim tick length](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L18-L22)
[^s9]: [Switches and budget setting](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/settings_rules.rs#L98-L110)

## Related

- part-of: [vox-server](../programs/vox-server.md)
- relates-to: [Server-authoritative movement](authoritative-movement.md)
- relates-to: [Interest and replication](interest-and-replication.md)
