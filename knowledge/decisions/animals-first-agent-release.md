---
type: Decision
title: "Decision: The First Agent Release Is Animals"
description: "The owner's 2026-12-05 decision: the first agents players meet are the reference block game's real animals by function under our own looks; the 21 land and amphibious ones first (fliers and swimmers later), interactions included (so items and the inventory come first), predators chase without damage until health exists."
tags: [decision, agents, animals, inventory, items, content]
generated: { by: agent/mcp, at: "2026-12-05T22:56:37Z" }
status: draft
---

# Decision: The First Agent Release Is Animals

Owner, 2026-12-05: "First release needs to be a bunch of animals. How about we try for all those in base/stock Minecraft."

## Decisions

1. **Roster by function, our own looks.** The reference block game's real animals, matched by function as the block catalogue matches its blocks ([[decisions/block-catalogue-and-resource-packs]]), with our own models, names, animations and CC0 sounds. Its invented creatures (mushroom cow, glowing squid, sniffer, strider, hoglin, allay) are left out under the hard constraints ([[convention/hard-constraints]]).
2. **Land first.** 21 animals (18 walkers and the frog, turtle and axolotl, which wade) ship first. The 3 fliers and 7 swimmers wait for flight, swimming and a 3D search. Agents only walk today.
3. **Interactions included.** Feeding, breeding, taming, leads, shearing, milking, eggs and riding ship with the animals. Server-side items and the inventory (controls-and-hud phase 5, with non-block items in `data/items.json`) therefore come first.
4. **Predators chase, nobody is hurt** until health and damage exist (health.md, ai-navigation phase N10).

## Consequences

- N3's last step shows animals (cow, sheep, chicken), not a villager.
- A four-legged block rig is needed; the existing animal avatars stand upright.
- Phases A0 (pilot) to A4 (riding) in `docs/design/animals.md`; riding depends on vehicles (ADR 0006).

Design: `docs/design/animals.md`. Builds on `docs/design/ai-navigation.md` and ADR 0009.
