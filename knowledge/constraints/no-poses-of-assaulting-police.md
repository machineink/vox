---
type: Constraint
id: no-poses-of-assaulting-police
title: No poses of assaulting police
description: No animation, pose or gameplay may depict anyone assaulting police. Police characters have their own clips; the riot officers' "Shield bash" is worth knowing about.
tags:
  - constraints
  - content
  - animation
  - police
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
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
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L937-L940"
    title: Police characters and their clips
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/cast_manifest.json#L1078-L1090"
    title: The riot officer's shield bash
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L881"
    title: All characters share the lead's clips
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L305-L470"
    title: The lead's Capitol story clips
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/convention/hard-constraints.md#L19"
    title: The rule as the old note records it
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L908-L909"
    title: The attack clips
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

| Character | Own clips |
| --- | --- |
| Officer | Escort walk, Halt, Radio check, Arrest |
| Plain-clothes officer | Badge flash, Blend in, Tail a suspect, Call it in |
| Riot officers A and B | Shield line, Shield advance, Shield bash, Hold the line |

[^s5]

"Shield bash" is an officer striking with a shield.[^s5][^s6] It is not a pose of assaulting police, but someone reading "defensive only" strictly could question it.[^s4][^s9] I found no recorded ruling.

Every character can also play the lead's shared clips, which include punches and kicks.[^s7][^s10] The lead's story clips about the Capitol show things such as climbing the scaffold, taking the lectern, tear gas and arrest. I found no police in their names, notes or props.[^s8]

# How to follow it

- Do not add a clip, emote, prop interaction, level script or quest in which police are attacked.[^s1][^s4]
- When you add a fighting clip, keep it free of police as a target.[^s3]
- Give police characters defensive actions.[^s4]

[^s1]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s2]: [The owner's wording](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L56)
[^s3]: [Content rules a reviewer checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L345-L349)
[^s4]: [Rules for the Capitol world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L660)
[^s5]: [Police characters and their clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L937-L940)
[^s6]: [The riot officer's shield bash](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/cast_manifest.json#L1078-L1090)
[^s7]: [All characters share the lead's clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L881)
[^s8]: [The lead's Capitol story clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L305-L470)
[^s9]: [The rule as the old note records it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/convention/hard-constraints.md#L19)
[^s10]: [The attack clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L908-L909)

## Related

- governs: [Characters](../content/character-catalogue.md)
- governs: [Add an avatar](../playbooks/add-an-avatar.md)
- governs: [Vox Stream runtime](../systems/avatar-runtime.md)
- governs: [Combat](../game/combat.md)
- relates-to: [Settle platform rules before modelling real violent events](real-violent-events-need-platform-rules.md)
