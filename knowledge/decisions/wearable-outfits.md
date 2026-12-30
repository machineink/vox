---
type: Decision
id: wearable-outfits
title: Outfits any body can wear
description: Outfits are body-slot wardrobe items built for three body shapes, so any character can wear them. The launcher and vox.fail share one Character page with an inventory.
tags:
  - outfits
  - wardrobe
  - characters
  - inventory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L1-L9"
    title: Status and what was asked
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L68-L78"
    title: The idea
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_outfits.py#L1-L14"
    title: The outfit builder
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L309-L342"
    title: As built
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L42-L53"
    title: Wardrobe slots and the wire
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/outfits.rs#L1-L16"
    title: The one-time migration
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L266-L276"
    title: What happens to the other families
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L235-L264"
    title: The belt, the hand and what waits
links:
  - rel: relates-to
    to: cat-family
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: derived-from
    to: adr-0022-one-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: gear-and-wardrobe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bag-and-items
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The owner approved a prototype on 2026-12-19.[^s1]

- An outfit is a wardrobe item in the `body` slot, drawn as one voxel layer per joint.[^s2]
- Every character is one of three body shapes (standard, wide, peanut), and each outfit is built once for each.[^s2]
- The 24 cat outfits are the first ones. The builder runs each cat outfit function on a bare body of each shape; head parts become hat or face items.[^s3]
- One Character page in the launcher and on vox.fail, with an inventory shown as a loadout. Collections moved into the launcher's Installations tab.[^s1]

# Why

Outfits were painted into the cat models, so they could not come off and no other character could wear them. The request was outfits for any character, one redesigned page and an inventory.[^s1][^s2][^s6]

No protocol change was needed: a body item is one more worn id in the look the server already sends.[^s5]

# Today

Built as described, with `data/body_fit.json` mapping models to shapes.[^s4] Accounts that were a cat in an outfit were given the outfit once.[^s6]

Not built: the four-slot belt and the held tool inside the game. The Character page can already arrange them.[^s4][^s8]

Other families (agents, senators, roasted peanuts) keep their baked looks, and outfits go over them.[^s7]

The "as built" notes say the rebuilt pack's files still had to be uploaded to R2. Whether that was done is not recorded there.[^s4]

[^s1]: [Status and what was asked](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L1-L9)
[^s2]: [The idea](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L68-L78)
[^s3]: [The outfit builder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_outfits.py#L1-L14)
[^s4]: [As built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L309-L342)
[^s5]: [Wardrobe slots and the wire](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L42-L53)
[^s6]: [The one-time migration](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/outfits.rs#L1-L16)
[^s7]: [What happens to the other families](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L266-L276)
[^s8]: [The belt, the hand and what waits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L235-L264)

## Related

- amends: [The cat family](cat-family.md)
- implements: [ADR 0022: One pack format](adr-0022-one-pack-format.md)
- relates-to: [Gear and wardrobe](../game/gear-and-wardrobe.md)
- relates-to: [Bag and items](../game/bag-and-items.md)
- relates-to: [Launcher](../systems/launcher-system.md)
