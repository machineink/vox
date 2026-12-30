---
type: Decision
id: pub-likeness-exception
title: Pub is a real person, by consent
description: "On 2026-11-28 the owner allowed one avatar of a real person: Pub, a friend from the owner's comic who agreed to be drawn. It covers him only."
tags:
  - avatars
  - likeness
  - constraints
  - owner-exception
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L875-L881"
    title: The builder records the exception
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/pub-likeness-exception.md
    title: "Old note: the request and its limits"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/characters.json#L93-L124"
    title: Pub's three looks
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1303-L1326"
    title: Two clips that use the joint
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1390-L1400"
    title: A third clip that uses the joint
links:
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: accepted
---

# Decision

The owner asked for an avatar of **Pub**, a character in the owner's comic *From the Brain of Michael Collins* who is a real friend. Pub knows and has agreed. The owner made an exception to the no-likeness rule on 2026-11-28.[^s1][^s2]

- It covers Pub only. Any other real person needs the owner's explicit approval again, and public figures stay declined.[^s2][^s3]
- Pub's joint is a prop of his own clips, not of the shared ones.[^s2]

# Why

Pub agreed to be drawn and already appears in the comic. The rule exists to stop people being depicted without consent.[^s2]

# Today

He has three looks in the family `pub`: classic, firefighter and Christmas firefighter.[^s4]

The old note names two clips with the joint, `Slow drag` and `Elliptic curves`. The builder also shows it in `Puff puff pass`.[^s2][^s5][^s6]

[^s1]: [The builder records the exception](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L875-L881)
[^s2]: [Old note: the request and its limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/pub-likeness-exception.md)
[^s3]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s4]: [Pub's three looks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/characters.json#L93-L124)
[^s5]: [Two clips that use the joint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1303-L1326)
[^s6]: [A third clip that uses the joint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1390-L1400)

## Related

- amends: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
- relates-to: [Characters](../content/character-catalogue.md)
