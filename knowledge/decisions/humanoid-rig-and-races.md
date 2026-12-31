---
type: Decision
id: humanoid-rig-and-races
title: One humanoid rig, many bodies, all the MUD races
description: Characters are marked with a rig and a body type. Humanoids get fifteen joints, one set of moves fitted to every body, and the races of SMAUG and other MUDs, to play and to meet.
tags:
  - animation
  - characters
  - rig
  - races
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T04:30:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/02f0d4fee4dc7222da441c58a7550fd13c092241/docs/design/humanoids.md"
    title: "Humanoids: the design"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/02f0d4fee4dc7222da441c58a7550fd13c092241/tools/assets/humanoid/body.py"
    title: "The rig and the solver"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/02f0d4fee4dc7222da441c58a7550fd13c092241/tools/assets/build_humanoid.py"
    title: "The trial"
links:
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T04:30:00Z
  - rel: relates-to
    to: social-emotes
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T04:30:00Z
  - rel: relates-to
    to: protocol-may-change-in-alpha
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T04:30:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T04:30:00Z
x-vox-state: proposed
---

# Decision

On 2026-12-31 the owner asked for a fuller rig, for humanoid characters to be marked as such, and for all the races of SMAUG and other MUDs, both to play and to meet. This brings invented people back. The real ones and the satire removed on 2026-12-30 stay out.[^s1]

- Fifteen joints: today's ten, and a chest, two hands and two feet. No fingers.[^s1][^s2]
- Each model names its rig and its body type.[^s1]
- Moves are written once, as where hands and feet are, and solved for each body.[^s2]
- Only race names are used, and names owned by a book, game or film are replaced.[^s1]

# State

A trial with Blue and a dwarf works in the game. It is not in what ships, and the 41 characters are still on the old rig.[^s1][^s3]

The design proposes, and the owner has not confirmed, that races are looks only and that all players keep the same 1.8 m body.[^s1]

[^s1]: [Humanoids: the design](https://github.com/machineink/vox/blob/02f0d4fee4dc7222da441c58a7550fd13c092241/docs/design/humanoids.md)
[^s2]: [The rig and the solver](https://github.com/machineink/vox/blob/02f0d4fee4dc7222da441c58a7550fd13c092241/tools/assets/humanoid/body.py)
[^s3]: [The trial](https://github.com/machineink/vox/blob/02f0d4fee4dc7222da441c58a7550fd13c092241/tools/assets/build_humanoid.py)

## Related

- relates-to: [Characters](../content/character-catalogue.md)
- relates-to: [Social emotes named after SMAUG's socials](social-emotes.md)
- relates-to: [The protocol may change while Vox is in alpha](protocol-may-change-in-alpha.md)
- relates-to: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
