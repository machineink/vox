---
type: Game System
id: circuits-and-reactions
title: Circuits and reactions
description: Charge flows from levers, buttons, plates, sensors and generators through wire to lamps and doors; a data table of reactions turns magma, snow, ice, mud and fire.
tags:
  - blocks
  - simulation
  - server
  - data
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/circuit.rs#L1-L69"
    title: Circuit solver and caps
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/circuits.json
    title: Circuit parts
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/reactions.json
    title: Reaction rows
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/blocks-and-circuits.md#L36-L85"
    title: Player guide to working blocks
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/works.rs#L1-L32"
    title: Using blocks and who may
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L477-L545"
    title: The circuit tick
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L149-L160"
    title: Reactions and plots
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L20"
    title: Sim tick length
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L164-L175"
    title: Switches and caps
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L276"
    title: Default circuit cap
links:
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: fire-snow-and-block-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: water
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: building
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: block-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: built
---

# Charge

The solver in `vox-core` is pure integer code. A source charges at strength 15; each conductor passes one less to every face, so wire carries at most 14 blocks. Wet blocks (wet 4 or more) conduct too. Sinks take charge and pass none on.[^s1] It runs in the sim tick, every 500 ms.[^s6][^s8]

| Part | What it does |
| --- | --- |
| Lever, pressed button, pressed plate, generator | source[^s2][^s4] |
| Sensor | source while a player is within 8 blocks[^s1][^s4] |
| Wire | conductor[^s2] |
| Lamp, door panels | sinks[^s1][^s2][^s4] |
| Relay | passes on after 1, 2, 4 or 8 ticks[^s1] |
| Inverter, AND, OR, XOR | logic, one tick later[^s1] |

One tick sets at most 4,096 charges by default (`--circuit-cap`); the rest follow later.[^s9][^s10][^s6] The solver caps charged cells at 16,384 and sources at 4,096.[^s1]

# Using blocks

Anyone in reach may open doors, gates and trapdoors or press a button. A lever needs build rights. Plates are only pressed by feet, checked twice a second. A button springs back after 2 ticks. One use of a door swings at most 64 joined panels.[^s5][^s4]

# Reactions

`data/reactions.json` is a table of conditions and changes, run after circuits.[^s3][^s7]

| When | Result |
| --- | --- |
| Magma with water above / beside | obsidian / basalt |
| Snow or ice beside heat | melts |
| Charge beside something burnable | may ignite it |
| Soaked burning block | goes out, charred |
| Soaked dirt / dried mud | mud / dirt |
| Scorched dirt near grass | slowly grows grass |

[^s3]

Reactions change no blocks inside a claimed plot, though state such as wetness may change.[^s7][^s4] Both systems have server switches.[^s9]

[^s1]: [Circuit solver and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/circuit.rs#L1-L69)
[^s2]: [Circuit parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/circuits.json)
[^s3]: [Reaction rows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/reactions.json)
[^s4]: [Player guide to working blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/blocks-and-circuits.md#L36-L85)
[^s5]: [Using blocks and who may](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/works.rs#L1-L32)
[^s6]: [The circuit tick](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L477-L545)
[^s7]: [Reactions and plots](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L149-L160)
[^s8]: [Sim tick length](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L20)
[^s9]: [Switches and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L164-L175)
[^s10]: [Default circuit cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L276)

## Related

- part-of: [vox-server](../programs/vox-server.md)
- relates-to: [Fire, snow and block state](fire-snow-and-block-state.md)
- relates-to: [Water](water.md)
- relates-to: [Building](building.md)
- uses: [Blocks](../content/block-catalogue.md)
