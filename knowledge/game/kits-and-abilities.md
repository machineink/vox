---
type: Game System
id: kits-and-abilities
title: Kits and abilities
description: The warrior and ranger kits and their six abilities, with stamina costs, times, shapes and damage from data/abilities.json.
tags:
  - combat
  - data
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json
    title: Abilities and kits
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L1-L30"
    title: How the file is read and its caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L70-L95"
    title: Effects, and the unused turn-based cost
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L176-L181"
    title: Kits are open to everyone
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L650-L673"
    title: What a shot applies when it lands
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L169-L176"
    title: The file is compiled in
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L522-L538"
    title: Slow is not applied to players
links:
  - rel: part-of
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: gear-and-wardrobe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What there is

Two kits of three abilities each. Damage is in half-hearts and rolled between the two numbers.[^s1][^s3][^s5]

| Kit | Ability (id) | Stamina | Cast / recover / cooldown (s) | Shape | Effect |
| --- | --- | --- | --- | --- | --- |
| Warrior | Cleave (`cleave`) | 20 | 0 / 0.6 / 0.8 | 100° arc, 2.5 m | 3 to 4, push 1 m |
| Warrior | Shield bash (`shield_bash`) | 25 | 0 / 0 / 6 | one target, 1.8 m | 1 to 2, push 2 m, slow to 50% for 2 s |
| Warrior | Slam (`slam`) | 35 | 0.4 / 0.8 / 10 | full circle, 3 m | 2 to 3, push 1.5 m |
| Ranger | Shoot (`shoot`) | 12 | 0 / 0.35 / 0.2 | shot, 28 m/s, 40 m | 2 to 3 |
| Ranger | Power shot (`power_shot`) | 30 | 0.6 / 0 / 8 | shot, 40 m/s, 50 m | 5 to 6 |
| Ranger | Snare (`snare`) | 20 | 0 / 0 / 12 | shot, 20 m/s, 40 m | 1, slow to 40% for 3 s |

All shots have a radius of 0.15 m and fall with gravity of 9.8 m/s².[^s1]

# Rules that matter

- Every player may use both kits. The server checks that an ability exists, not whose kit it is in. The desktop client picks its bar with `--kit`, default `warrior`.[^s4]
- A slow lands on agents only. Players are not slowed.[^s7]
- A shot applies damage and slow. It does not apply knock-back.[^s5]

# The file

`data/abilities.json` is compiled into `vox-core`.[^s6] It is read as untrusted: size and counts are capped, unknown keys are refused, and a `mana` cost or a non-physical damage kind is refused, so magic cannot slip in.[^s2] A kit holds at most 12 abilities and one ability at most 4 effects. An optional turn-based cost is parsed and unused.[^s2][^s3]

[^s1]: [Abilities and kits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json)
[^s2]: [How the file is read and its caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L1-L30)
[^s3]: [Effects, and the unused turn-based cost](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L70-L95)
[^s4]: [Kits are open to everyone](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L176-L181)
[^s5]: [What a shot applies when it lands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L650-L673)
[^s6]: [The file is compiled in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L169-L176)
[^s7]: [Slow is not applied to players](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L522-L538)

## Related

- part-of: [Combat](combat.md)
- relates-to: [Agents (people, animals and monsters)](agents.md)
- relates-to: [Gear and wardrobe](gear-and-wardrobe.md)
