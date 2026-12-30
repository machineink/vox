---
type: Decision
id: social-emotes
title: Social emotes named after SMAUG's socials
description: Every character on the shared rig can do 179 emotes named after the SMAUG MUD's socials. Vox takes only the names; the animations are its own.
tags:
  - animation
  - characters
  - emotes
  - licensing
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T00:30:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/docs/design/socials.md"
    title: "Social emotes: the design"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-world/src/socials.rs"
    title: "Loading and naming them"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/tools/assets/socials/words.py"
    title: "Every SMAUG name and where it went"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/assets/emotes/socials.json"
    title: "The emotes and their words"
links:
  - rel: relates-to
    to: vox-world
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T00:30:00Z
  - rel: relates-to
    to: hud-and-menus
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T00:30:00Z
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T00:30:00Z
  - rel: relates-to
    to: no-poses-of-assaulting-police
    by: pi-agent/claude-opus-5-6
    at: 2026-12-31T00:30:00Z
x-vox-state: built
---

# Decision

The owner asked on 2026-12-30 for the SMAUG socials as animations. Vox takes the names only. SMAUG and the Merc and Diku code under it may not be used for profit, so none of their message text or code may be copied here.[^s1]

Of 517 names in two versions of the list, 426 ask for an emote and 91 are left out with a reason: sexual or unwanted touching, cruelty, real people, franchises and slurs, things only said, and missing props.[^s1][^s3]

# How it works

- One file of clips, `assets/emotes/socials.glb`, is added to a character's animation graph at load. The models do not carry copies.[^s1][^s2]
- A model's own clip wins over a social emote of the same name, and so does an installed pack's.[^s1]
- Nothing new goes over the wire: other players see the streamed pose.[^s1]
- Agents can do them by name or by word. Fauna cannot; their rigs differ.[^s1]
- Some go on until you move. The list says which.[^s4]

# Consequences

The rig has no wrists, ankles or fingers, so the moves are read from the head, arms and face. An emote aimed at someone turns you to them but does not move them.[^s1]

[^s1]: [Social emotes: the design](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/docs/design/socials.md)
[^s2]: [Loading and naming them](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-world/src/socials.rs)
[^s3]: [Every SMAUG name and where it went](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/tools/assets/socials/words.py)
[^s4]: [The emotes and their words](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/assets/emotes/socials.json)

## Related

- relates-to: [vox-world](../crates/vox-world.md)
- relates-to: [HUD and menus](../systems/hud-and-menus.md)
- relates-to: [Characters](../content/character-catalogue.md)
- relates-to: [No poses of assaulting police](../constraints/no-poses-of-assaulting-police.md)
