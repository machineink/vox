---
type: Constraint
id: no-real-likenesses
title: No likenesses of real people, no trademarked characters
description: "Characters and assets must be original: no real people and no trademarked characters. The owner made two exceptions, Pub and the shape of the Fastback car."
tags:
  - constraints
  - content
  - legal
  - avatars
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints in the agent instructions
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L51-L59"
    title: The owner's hard constraints
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L33-L36"
    title: Rule for new avatars
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L968"
    title: Pub
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L21-L36"
    title: The Fastback exception
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L30-L32"
    title: The exception in ADR 0006
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L213-L222"
    title: Planned prop checks
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/check.rs
    title: The prop checker
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L894-L895"
    title: The lead character
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L645-L700"
    title: Lead clips and their speech bubbles
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L350"
    title: The lead's slogan cap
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
    to: add-an-avatar
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: author-a-prop
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: references
    to: pub-likeness-exception
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: references
    to: fastback-likeness-exception
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The rule

No likenesses of real people and no trademarked characters. Characters are original. Requests for named politicians and for Mr. Peanut were declined. The owner set this rule, so treat a breach as a defect.[^s1][^s2]

It applies to new avatars too, including ones a user asks for in an issue.[^s3]

# Exceptions

| Exception | Limit |
| --- | --- |
| Pub, a character from the owner's comic who is a real friend, drawn with his agreement | [Pub only](../decisions/pub-likeness-exception.md)[^s1][^s4] |
| The Fastback car follows the shape of a real production car, with every name, badge, emblem and logo removed | [That one vehicle](../decisions/fastback-likeness-exception.md). The owner accepted that the shape is the maker's trade dress[^s5][^s6] |

`AGENTS.md` names only Pub. The vehicle design and ADR 0006 record the second exception.[^s1][^s5][^s6]

# An open point

The lead, the original main character, wears a red MAGA cap.[^s9] The project document calls it part of the owner's parody game, and the cap was kept off the app icon.[^s11] Some of its speech bubbles, such as "COVFEFE" and "HAMBERDERS", are known phrases of a real US president.[^s10] I found no recorded exception for this. Ask the owner before adding more of that kind of material.

# How to follow it

- Design every new character, prop and pack from nothing. Do not name it after, or model it on, a person or a franchise character.[^s2][^s3]
- Use our own names. A real product's shape needs the owner's say-so again.[^s5]
- Look at the rendered review sheets yourself. The prop design lists a check for real-person and trademarked names, but I found no such check in the prop checker.[^s7][^s8]

[^s1]: [Hard constraints in the agent instructions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s2]: [The owner's hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L51-L59)
[^s3]: [Rule for new avatars](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L33-L36)
[^s4]: [Pub](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L968)
[^s5]: [The Fastback exception](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L21-L36)
[^s6]: [The exception in ADR 0006](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L30-L32)
[^s7]: [Planned prop checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L213-L222)
[^s8]: [The prop checker](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/check.rs)
[^s9]: [The lead character](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L894-L895)
[^s10]: [Lead clips and their speech bubbles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L645-L700)
[^s11]: [The lead's slogan cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L350)

## Related

- governs: [Characters](../content/character-catalogue.md)
- governs: [Props catalogue](../content/prop-catalogue.md)
- governs: [Add an avatar](../playbooks/add-an-avatar.md)
- governs: [Author a prop](../playbooks/author-a-prop.md)
- references: [Pub is a real person, by consent](../decisions/pub-likeness-exception.md)
- references: [The Fastback follows a real car's shape](../decisions/fastback-likeness-exception.md)
