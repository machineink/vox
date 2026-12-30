---
type: Catalogue
id: character-catalogue
title: Characters
description: The 67 playable characters in data/characters.json, their families, the one shared voxel rig, and where their art, fonts and sounds come from.
tags:
  - assets
  - characters
  - licences
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-30T18:30:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/3a997335919b69082225cd524195062b01cb1dec/data/characters.json
    title: The character list, with groups and families
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L10-L44"
    title: The shared rig and body shapes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L315-L351"
    title: Where content comes from and its licences
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/sounds/README.md
    title: Sound sources
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L552"
    title: Content constraints and the Pub exception
  - id: s6
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/fonts
    title: Font files and their licence texts
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_cats.py#L1-L6"
    title: Cats are coats; their outfits are wearables
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/wardrobe.json
    title: Built-in wearables, the outfits among them
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L93-L93"
    title: Finer parts
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L22"
    title: Vox Stream shows these characters
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L9-L11"
    title: The game takes its characters from the file
  - id: s12
    resource: "https://github.com/machineink/vox/blob/3a997335919b69082225cd524195062b01cb1dec/bins/vox-directory/src/retired.rs"
    title: Accounts of a removed character become Blue
links:
  - rel: relates-to
    to: avatar-model
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: gear-and-wardrobe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: add-an-avatar
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: pub-likeness-exception
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`data/characters.json` lists 66 characters. The game and Vox Stream use them. Each entry has a model (`assets/models/*.glb`) and a portrait.[^s1][^s3][^s10][^s11]

| Group | Count | Holds |
| --- | --- | --- |
| Main | 1 | Blue, an American pit bull terrier |
| Cast | 30 | officials, agents, police, rally-goers, a reporter, Pub, Yuzu the capybara, the Brain and more |
| Animals | 35 | 25 cats, peanut and 6 roasted peanuts, dog, donkey, rhino |

[^s1]

A `family` groups variants of one character: `cat` (25), `peanut` (7), `representative` (5), `senator` (5), `agent` (3), `pub` (3), `rally` (2) and `riot` (2).[^s1]

# The rig

Every player character is rigid voxel parts on one rig: hips, head, upper and lower arms, upper and lower legs, in 5 cm voxels (a few parts are finer, such as the Brain's head), with no skinning. There are three body shapes: standard, wide (capybara, rhino, officer) and peanut.[^s2][^s7] The cat variants are coats: their 24 outfits are separate wearables that any character can put on.[^s8][^s9] In the other families (agent, senator, rally and so on) the clothes are part of each model.[^s1][^s2]

# Licences

| Content | Origin |
| --- | --- |
| Characters, props, sets, portraits | original voxel art made in this project |
| Sound effects | real recordings from ESC-50, only CC0 originals[^s4] |
| Fonts | third-party files with their licence texts beside them[^s6] |
| Test and demo speech | real human recordings under open licences |

[^s3]

# Rules

No likeness of a real person (one exception: Pub, a real person who agreed) and no trademarked character.[^s5] The first main character, whose cap had a political slogan, was removed on 2026-12-30.[^s12]

For the current list and counts, use `data/characters.json`.[^s1]

[^s1]: [The character list, with groups and families](https://github.com/machineink/vox/blob/3a997335919b69082225cd524195062b01cb1dec/data/characters.json)
[^s2]: [The shared rig and body shapes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L10-L44)
[^s3]: [Where content comes from and its licences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L315-L351)
[^s4]: [Sound sources](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/sounds/README.md)
[^s5]: [Content constraints and the Pub exception](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L552)
[^s6]: [Font files and their licence texts](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/fonts)
[^s9]: [Cats are coats; their outfits are wearables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_cats.py#L1-L6)
[^s8]: [Built-in wearables, the outfits among them](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/wardrobe.json)
[^s7]: [Finer parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L93-L93)
[^s10]: [Vox Stream shows these characters](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L22)
[^s11]: [The game takes its characters from the file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L9-L11)
[^s12]: [Accounts of a removed character become Blue](https://github.com/machineink/vox/blob/3a997335919b69082225cd524195062b01cb1dec/bins/vox-directory/src/retired.rs)

## Related

- relates-to: [Avatar model (glTF rig)](../formats/avatar-model.md)
- relates-to: [Gear and wardrobe](../game/gear-and-wardrobe.md)
- relates-to: [Add an avatar](../playbooks/add-an-avatar.md)
- relates-to: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
- relates-to: [Pub is a real person, by consent](../decisions/pub-likeness-exception.md)
- part-of: [Vox](../project/vox.md)
