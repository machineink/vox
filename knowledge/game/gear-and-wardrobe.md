---
type: Game System
id: gear-and-wardrobe
title: Gear and wardrobe
description: "A sword, a bow and arrows can be equipped but change nothing in a fight; a healing potion is used, not equipped. The wardrobe is separate: hats, face pieces, held things and outfits fitted to three body shapes."
tags:
  - items
  - avatar
  - combat
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/gear.json
    title: The gear list
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L661-L672"
    title: Damage comes from the ability
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L277-L350"
    title: Combat accepts an ability without looking at gear or ammo
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L148-L175"
    title: Equip and use-to-heal rules
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/wardrobe.json
    title: Wearable items
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wardrobe.rs#L1-L6"
    title: Placing worn things
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L105-L181"
    title: Outfit data and fits
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L309-L342"
    title: Outfits as built
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/inventory.rs#L142-L145"
    title: Class from weapon
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/gear.rs#L46-L50"
    title: Equip slots
links:
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bag-and-items
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: wearable-outfits
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: avatar-model
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: audience-interaction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Gear

`data/gear.json` adds behaviour to four items.[^s1]

| Item | Kind | Values in the file |
| --- | --- | --- |
| Iron sword | weapon (warrior) | damage 3 to 5, ability `cleave` |
| Hunting bow | weapon (ranger) | damage 2 to 4, 18 m, uses `arrow`, ability `shoot` |
| Arrow | ammo | none |
| Healing potion | consumable | heals 10 half-hearts |

[^s1]

Weapon numbers do not change a fight. Combat takes damage and range from the ability, and does not ask for a weapon or spend arrows.[^s2][^s3] The item's class is advice: anyone may wield any weapon.[^s4][^s9] A potion is used only when you are hurt.[^s4] Armour does not exist: the only slots are weapon and ammo.[^s1][^s10]

# Wardrobe

Wearables are a separate list, `data/wardrobe.json`, in the slots hat, face, body and hand.[^s5] Hats and face pieces are placed by each model's measured head, and the game and Vox Stream share that code.[^s6] Outfits (the `body` slot) have one file per body shape: standard, wide or peanut. `data/body_fit.json` says which shape a model is; an unlisted model is standard. An outfit is a layer of pieces fixed to the rig's joints, so any character can wear it.[^s7]

Outfits are built and were seen on a cat, a dog, a person and the capybara. Vox Stream skips body items.[^s8][^s7]

[^s1]: [The gear list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/gear.json)
[^s2]: [Damage comes from the ability](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L661-L672)
[^s3]: [Combat accepts an ability without looking at gear or ammo](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L277-L350)
[^s4]: [Equip and use-to-heal rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L148-L175)
[^s5]: [Wearable items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/wardrobe.json)
[^s6]: [Placing worn things](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wardrobe.rs#L1-L6)
[^s7]: [Outfit data and fits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L105-L181)
[^s8]: [Outfits as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L309-L342)
[^s9]: [Class from weapon](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/inventory.rs#L142-L145)
[^s10]: [Equip slots](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/gear.rs#L46-L50)

## Related

- relates-to: [Combat](combat.md)
- depends-on: [Bag and items](bag-and-items.md)
- implements: [Outfits any body can wear](../decisions/wearable-outfits.md)
- relates-to: [Avatar model (glTF rig)](../formats/avatar-model.md)
- relates-to: [Audience interaction](../systems/audience-interaction.md)
