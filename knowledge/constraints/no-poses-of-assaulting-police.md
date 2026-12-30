---
type: Constraint
id: no-poses-of-assaulting-police
title: No poses of assaulting police
description: No animation, pose or gameplay may depict anyone assaulting police. The human officers were removed on 2026-12-30; one roasted peanut in riot gear is left, with defensive clips.
tags:
  - constraints
  - content
  - animation
  - police
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-30T20:30:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L56"
    title: The owner's wording
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L345-L349"
    title: Content rules a reviewer checks
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L660"
    title: Rules for the Capitol world
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/convention/hard-constraints.md#L19"
    title: The rule as the old note records it
  - id: s14
    resource: "https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/docs/avatar/manual.md#L888-L910"
    title: The shared clips
  - id: s12
    resource: "https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/crates/vox-dist/src/look.rs#L25-L43"
    title: The list of removed characters
  - id: s13
    resource: "https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/docs/avatar/manual.md#L993"
    title: The roasted riot officer
links:
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: add-an-avatar
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: avatar-runtime
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: real-violent-events-need-platform-rules
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The rule

No poses that depict assaulting police.[^s1][^s2] A reviewer checks that no clip or pose does.[^s3] For the planned Capitol world the wording is wider: no poses or gameplay of anyone assaulting police, and police animations are defensive only.[^s4] An older note states the defensive-only rule for all police animations.[^s9]

# What exists

The officers and riot officers were removed on 2026-12-30, with their clips.[^s12] The one police character left is a roasted peanut in riot gear. His clips are Shield up, Advance, Hold the line, Kneel and cover, and Radio check.[^s13]

Every character can play the shared clips, which include punches and kicks. None names a target.[^s14]

# How to follow it

- Do not add a clip, emote, prop interaction, level script or quest in which police are attacked.[^s1][^s4]
- When you add a fighting clip, keep it free of police as a target.[^s3]
- Give police characters defensive actions.[^s4]

[^s1]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s2]: [The owner's wording](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L56)
[^s3]: [Content rules a reviewer checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L345-L349)
[^s4]: [Rules for the Capitol world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L660)
[^s9]: [The rule as the old note records it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/convention/hard-constraints.md#L19)
[^s14]: [The shared clips](https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/docs/avatar/manual.md#L888-L910)
[^s12]: [The list of removed characters](https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/crates/vox-dist/src/look.rs#L25-L43)
[^s13]: [The roasted riot officer](https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/docs/avatar/manual.md#L993)

## Related

- governs: [Characters](../content/character-catalogue.md)
- governs: [Add an avatar](../playbooks/add-an-avatar.md)
- governs: [Vox Stream runtime](../systems/avatar-runtime.md)
- governs: [Combat](../game/combat.md)
- relates-to: [Settle platform rules before modelling real violent events](real-violent-events-need-platform-rules.md)
