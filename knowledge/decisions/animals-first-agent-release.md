---
type: Decision
title: "Decision: The First Agent Release Is Animals"
description: "The owner's 2026-12-05 decision: the first agents players meet are the reference block game's real animals by function under our own looks; the 21 land and amphibious ones first (fliers and swimmers later), interactions included but riding in the next release, three animal rigs (four-legged, two-legged, winged) built now, and predators chase without damage until health exists."
tags: [decision, agents, animals, inventory, items, content]
generated: { by: agent/mcp, at: "2026-12-06T03:01:59Z" }
status: draft
---

# Decision: The First Agent Release Is Animals

Owner, 2026-12-05: "First release needs to be a bunch of animals. How about we try for all those in base/stock Minecraft."

## Decisions

1. **Roster by function, our own looks.** The reference block game's real animals, matched by function as the block catalogue matches its blocks ([[decisions/block-catalogue-and-resource-packs]]), with our own models, names, animations and CC0 sounds. Its invented creatures (mushroom cow, glowing squid, sniffer, strider, hoglin, allay) are left out under the hard constraints ([[convention/hard-constraints]]).
2. **Land first.** 21 animals (18 walkers and the frog, turtle and axolotl, which wade) ship first. The 3 fliers and 7 swimmers wait for flight, swimming and a 3D search. Agents only walk today.
3. **Interactions included, riding next.** Feeding, breeding, taming, leads, shearing, milking and eggs ship with the animals. Server-side items and the inventory (controls-and-hud phase 5, with non-block items in `data/items.json`) therefore come first. Owner, later the same day: "Riding is not in the first release": saddles, riding and chests on animals (phase A4) are the next release, after vehicles (ADR 0006).
4. **Predators chase, nobody is hurt** until health and damage exist (health.md, ai-navigation phase N10).
5. **Three rigs, built now.** Owner: "build two new rigs for animals (four leg and two leg)", then "Build rig for flying animals, too." `tools/assets/build_fauna.py` builds `quad`, `biped` and `flier`: glTF node trees with rigid parts (the avatar rig's style, no skins), made from proportions so a species is its proportions and voxels, with shared in-place clips and `data/fauna_rigs.json` (joints, clip lengths, loops, `stride_m`). The winged rig serves the second release's fliers. Epic `vox-s02`.

## Consequences

- N3's last step shows animals (cow, sheep, chicken), not a villager.
- The existing animal avatars stand upright on the avatar rig; animals in worlds use the new rigs.
- Phases R (rigs, now), A0 (pilot) to A3 in `docs/design/animals.md`; A4 (riding) is the next release.

Design: `docs/design/animals.md`. Builds on `docs/design/ai-navigation.md` and ADR 0018 ([[decisions/agent-brains-as-data]]).
