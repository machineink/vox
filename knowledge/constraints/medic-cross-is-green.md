---
type: Constraint
id: medic-cross-is-green
title: The medic's cross is green
description: Medical crosses are drawn green, never red on white, because the Red Cross emblem is legally protected. Red health hearts are fine.
tags:
  - constraints
  - content
  - legal
  - art
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L55"
    title: The reason
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L345-L349"
    title: Content rules a reviewer checks
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_roasted.py#L160-L197"
    title: The medic peanut and its medkit
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sets.py#L97-L103"
    title: The hospital set's sign
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/heart_art.rs#L1-L7"
    title: Why health hearts are red
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L188-L196"
    title: The health icon proposal
links:
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: prop-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: item-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: hud-and-menus
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
---

# The rule

The medic's cross is green.[^s1] The red cross emblem is legally protected.[^s2] Reviewers apply the same rule to all medical items, not only to the medic.[^s3]

# Where it shows

| Asset | Green cross |
| --- | --- |
| Medic peanut: vest (front and back), headband and medkit | Built that way by the asset script[^s4] |
| Hospital stage set | A green first-aid cross sign[^s5] |

The health row on the HUD uses red pixel hearts. That is allowed: the rule is about a cross, and a heart is not a cross.[^s6] An earlier design proposed a row of cross icons for health and said they must be drawn green.[^s7] The code draws hearts.[^s6]

# Exceptions

None found.[^s1][^s2]

# How to follow it

- Colour any first-aid or medical cross green, in models, textures, icons and UI.[^s1][^s3]
- Change generated models through their scripts, such as `tools/assets/build_roasted.py`, and check the render.[^s4]

[^s1]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s2]: [The reason](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L55)
[^s3]: [Content rules a reviewer checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L345-L349)
[^s4]: [The medic peanut and its medkit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_roasted.py#L160-L197)
[^s5]: [The hospital set's sign](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sets.py#L97-L103)
[^s6]: [Why health hearts are red](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/heart_art.rs#L1-L7)
[^s7]: [The health icon proposal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L188-L196)

## Related

- governs: [Characters](../content/character-catalogue.md)
- governs: [Props catalogue](../content/prop-catalogue.md)
- governs: [Items](../content/item-catalogue.md)
- governs: [HUD and menus](../systems/hud-and-menus.md)
