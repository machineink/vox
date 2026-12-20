---
type: Decision
title: "Decision: The Cat Family (25 Cats, Shared Cat Props and Emotes)"
description: "Cats as one family of 25 models told apart by coat; their outfits became wearables any character can wear (2026-12-19, decisions/wearable-outfits); six shared cat emotes and their props live in every cat model, plus two emotes of the outfit each was first made in."
tags: [decision, avatars, cats, emotes, props, assets]
generated: { by: agent/mcp, at: "2026-12-20T04:21:36Z" }
status: stable
---

# Decision: The Cat Family

Asked for (2026-12-01): alternative outfits for the cats, at least 24 different cats, props they can all use, and special emotes such as eating tuna.

**Changed 2026-12-19** ([Wearable outfits](wearable-outfits.md)): the outfits were cut out of the cats as `body` wardrobe items any character can wear (`tools/assets/build_outfits.py`). Each cat is now its bare coat (`Orange tabby cat`, with `coat` in `data/characters.json`); the model ids stay, and accounts that were a cat in an outfit were given that outfit and its hat once. Each cat keeps the two emotes of the outfit it was first made in.

## What was decided
- **One family, one model per cat.** Grouped in `data/characters.json` as family `cat` ("Cat"), so the character picker shows the family once. The classic grey tabby keeps the id `cat`; 24 more are `cat_<outfit>` ids, each on a different coat. Built by `tools/assets/build_cats.py`.
- **Shared emotes are clips in every cat.** Emotes are clip names (the emote wheel and F9-F12 play a model's own clips), so the six cat emotes (Tuna snack, Catch a fish, Yarn ball, If I fits, Laser chase, Catnip) and their props (tuna can, fish, yarn, box, laser dots, catnip mouse) are baked into each cat. No engine change was needed.
- **Eight own clips per cat**, the avatar limit (`tools/review/avatar_pr.py`): Tuna snack first, the outfit's two, then the other five shared ones. The classic cat keeps Knock it over and Hiss.
- **Floor props hang off `Rig`**, not a joint, so the box and laser dots stay put while the cat hops and pounces.
- **Anyone can hold the cat props**: tuna, fish, yarn and catnip mouse are wardrobe hand items (`assets/props/cats/`).
- **Dark faces are lightened a shade** (`light_face`) so the face kit's dark eyes read on black, tortie, smoke and chocolate coats.

## Costs and open points
- Each cat model is about 4 MB (the 124 shared clips), so the family adds about 100 MB to `assets/models/` and the Steam depot. Sharing clips across models would need an engine change.
- The family has combined review sheets (`docs/avatar/cat-family.png`, `cat-emotes.png`, `cat-outfit-poses.png`) and the outfits one (`docs/avatar/outfits-sheet.png`).

# Related Concepts
- [Characters, Props, Sets and Content Licences](../project/characters-and-content.md): the characters, cats included
- [Asset Pipeline](../architecture/asset-pipeline.md): where `build_cats.py` fits
- [Wearable outfits](wearable-outfits.md): the outfits cut out of the cats
