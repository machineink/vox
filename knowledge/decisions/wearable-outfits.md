---
type: Decision
title: "Decision: Wearable Outfits for Any Body, One Character Page, Inventory as a Loadout"
description: "Outfits are body-slot wearables cut per body shape (standard, wide, peanut) from the cat outfits; the cats became coats; the launcher and vox.fail share one Character page (Who, Wardrobe, Inventory tabs); the inventory is holdings plus the bag as a loadout; Collections moved under Installations (owner, 2026-12-19)."
tags: [decision, outfits, wardrobe, characters, inventory, launcher, site, cats]
generated: { by: agent/mcp, at: "2026-12-25T05:44:23Z" }
status: stable
---

# Decision: Wearable Outfits and One Character Page

Asked for (2026-12-19): outfits any character can wear (the cats' first), the wardrobe folded into a redesigned Character page in the launcher and on vox.fail, an inventory there, and Collections folded into the launcher's Installations tab. The owner approved a clickable prototype and picked the inventory: options B and C together, like Arc Raiders' loadout. Design: `docs/design/wearable-outfits.md`; epic `vox-ybi`.

## What was decided
- **An outfit is a `body` wardrobe item** (ADR 0022's slot): voxel layers per joint, one GLB per outfit and body shape with one scene per joint in `build_animals.JOINTS` order. No protocol change: it is one more worn id.
- **Three body shapes**, measured from the models: standard (almost everyone, cats and people included), wide (capybara, rhino, officer), peanut (the peanut family). `data/body_fit.json` maps model file to shape; packs may name a shape.
- **The 24 cat outfits are cut out** by `tools/assets/build_outfits.py` from `build_cats.py`'s outfit functions run on bare bodies of each shape (what they paint or add is the outfit), grown 0.6 voxel; head parts become hat or face items (`<id>_hat`, `<id>_face`), offered as a set.
- **The cats are coats**: models keep their ids, names follow the coat, each keeps its eight clips (its two outfit emotes stay with the coat for now). Saved accounts that were `cat_<outfit>` get the outfit and its hat once (directory migration `outfits_from_cats`).
- **One Character page** in both places: tabs Who, Wardrobe, Inventory across the top as on the Vox page; saved looks are local. The launcher's Wardrobe tab is gone; Collections is a section of Vox · Installations.
- **Inventory**: holdings (today's `/api/inventory`), you with the six places round you, the hand (tools only) and a four-slot belt, and the bag the worlds keep (`player_bag`), arranged on the page through the host (`/api/host/bag/{account}`, world secret) and refused while the player is in a world. The belt and held tool in the game itself are a follow-up (`vox-ybi.23`). Since M1 the bag is in `<data>/bags.db` for the whole host, not the planet's database, and the page reads it there (`vox-server/src/bag.rs`, through the worlds' own store).

## Open points
- `data/body_fit.json` and the changed data files need the official pack rebuilt and signed by the owner.
- Other families (agents, senators, roasted peanuts) keep their baked looks; outfits go over them.

# Related Concepts
- [The Cat Family](cat-family.md): the 25 cats this changes
- [Launcher v2](launcher-v2.md): the launcher whose pages changed
