---
type: Decision
id: cat-family
title: The cat family
description: Twenty-five cats shown as one character family and told apart by coat. Each model carries six shared cat emotes and two from the outfit it was first made in.
tags:
  - avatars
  - cats
  - emotes
  - assets
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_cats.py#L1-L15"
    title: The cat builder's rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/characters.json#L319-L345"
    title: Family and coat fields
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/cat-family.md
    title: "Old note: the request and choices"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/wardrobe.json#L195-L220"
    title: Cat props as wardrobe items
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L106-L130"
    title: The avatar checks
  - id: s6
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models
    title: The cat models
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/outfits.rs#L1-L16"
    title: Accounts that were a cat in an outfit
links:
  - rel: relates-to
    to: wearable-outfits
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: add-an-avatar
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Asked for on 2026-12-01: at least 24 different cats with outfits, shared props and special emotes such as eating tuna.[^s3]

- One model per cat, grouped as family `cat`, so the character picker shows the family once. The grey tabby keeps the id `cat`; the other 24 keep `cat_<outfit>` ids.[^s2][^s3]
- Six emotes are clips baked into every cat, with their props: Tuna snack, Catch a fish, Yarn ball, If I fits, Laser chase and Catnip.[^s1]
- Each cat has two more emotes from its first outfit, eight in all.[^s1]
- The tuna, fish, yarn and catnip mouse are also hand items any character can hold.[^s4]

# Why

Emotes are a model's own clips, so putting them in each model needed no engine change.[^s3]

# Today

On 2026-12-19 the outfits were cut out as [wearable outfits](wearable-outfits.md). Each cat is now a bare coat with a `coat` name such as "Orange tabby"; model ids did not change, and each cat kept its two outfit emotes.[^s1][^s2][^s3] The directory gives accounts that were a cat in an outfit that outfit and its hat, once.[^s7]

Each model is about 4 MB, because it carries its own copy of the shared clips, so the family is about 100 MB.[^s3][^s6]

Older notes and the builder's comment call eight own clips the limit for an avatar. The review check now allows 25, under 8 MB a model.[^s1][^s5]

[^s1]: [The cat builder's rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_cats.py#L1-L15)
[^s2]: [Family and coat fields](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/characters.json#L319-L345)
[^s3]: [Old note: the request and choices](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/cat-family.md)
[^s4]: [Cat props as wardrobe items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/wardrobe.json#L195-L220)
[^s5]: [The avatar checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L106-L130)
[^s6]: [The cat models](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models)
[^s7]: [Accounts that were a cat in an outfit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/outfits.rs#L1-L16)

## Related

- relates-to: [Outfits any body can wear](wearable-outfits.md)
- relates-to: [Characters](../content/character-catalogue.md)
- relates-to: [Add an avatar](../playbooks/add-an-avatar.md)
