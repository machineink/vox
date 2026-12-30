---
type: System
id: hud-and-menus
title: HUD and menus
description: "The in-game screen: hotbar, hearts, item strip, combat bar, minimap, sky glyphs, quest journal, emote wheel, controller-navigable menus and the F3 performance overlay."
tags:
  - client
  - hud
  - menus
  - ui
  - gamepad
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T00:30:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud.rs#L1-L8"
    title: The pixel HUD
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud.rs#L75-L82"
    title: Hearts
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud_strip.rs#L1-L9"
    title: Item strip
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat_hud.rs#L1-L6"
    title: Combat HUD
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/minimap.rs#L1-L20"
    title: Minimap
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/sky_hud.rs#L1-L16"
    title: Sky glyphs
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/journal.rs#L1-L14"
    title: Quest tracker and journal
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wheel.rs#L1-L40"
    title: Wheels
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L1-L8"
    title: Menus
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L50-L71"
    title: Menu screens
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L315-L340"
    title: Pause menu entries
  - id: s12
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/menus.md
    title: Menu look and screens
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L24-L36"
    title: Performance overlay
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L380-L392"
    title: When the overlay is left out
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L30-L35"
    title: vox_hud dependency
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L140-L147"
    title: Steam Deck notes
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L112-L118"
    title: Chat has no text field
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L75-L76"
    title: Travel after an arrival
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat_hud.rs#L23-L24"
    title: Ability bar keys
  - id: s40
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-world/src/menu/emotes.rs"
    title: The Emotes screen
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: hotbar-returns
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: performance-overlay-crate
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: controls-and-camera
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bag-and-items
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: quests
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# On screen

| part | what it shows |
| --- | --- |
| Hotbar, bottom centre | nine quick blocks, button hints, the voice corner[^s1] |
| Hearts, above it | ten hearts with the number[^s2] |
| Strip, right edge | weapon, ammo, healing potions, coins; only in worlds with damage[^s3] |
| Combat bar and target | abilities on keys 1 to 6, stamina, target; only in combat mode[^s4][^s19] |
| Minimap, bottom left | ground from loaded chunks, players, characters, waypoints, quest markers[^s5] |
| Sky glyphs, over the minimap | time, wind, weather and temperature[^s6] |
| Quest tracker | the first unfinished quest and its step; J opens the journal[^s7] |

The minimap reads only streamed chunks and asks the server for nothing.[^s5]

# Wheels

The emote wheel is held with B or D-pad left. The block wheel is still in the code but switched off (`BLOCK_WHEEL = false`), because the hotbar came back.[^s8] The Emotes screen fills the wheel's eight places from [179 social emotes](../decisions/social-emotes.md) and the character's own clips.[^s40]

# Menus

Menus are built in `bevy_ui` and can be driven with a controller alone; the mouse works too.[^s9][^s12] The screens are Title, Pause, Blocks, Bag, Controls, Settings, Voice, Emotes, Travel, Companions, Worlds and Graphics.[^s10]

- The title shows once at a desktop start, not in the browser.[^s12]
- Travel appears when you stand at a found waypoint, and for 15 s after any arrival.[^s11][^s18]
- Picking a planet in Worlds sends you there; it is a shortcut past the doorways.[^s12]
- Graphics settings are desktop only and apply at the next start.[^s12]

# Performance overlay

F3 steps through compact, one line, hidden and full. It comes from the separate `vox_hud` crate.[^s13][^s15] It is left out of watching, measurement runs and screenshots.[^s14]

# Not in place

The game's chat has no text field, and Steam's on-screen keyboard is not wired in.[^s16][^s17]

[^s1]: [The pixel HUD](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud.rs#L1-L8)
[^s2]: [Hearts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud.rs#L75-L82)
[^s3]: [Item strip](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud_strip.rs#L1-L9)
[^s4]: [Combat HUD](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat_hud.rs#L1-L6)
[^s5]: [Minimap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/minimap.rs#L1-L20)
[^s6]: [Sky glyphs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/sky_hud.rs#L1-L16)
[^s7]: [Quest tracker and journal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/journal.rs#L1-L14)
[^s8]: [Wheels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wheel.rs#L1-L40)
[^s9]: [Menus](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L1-L8)
[^s10]: [Menu screens](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L50-L71)
[^s11]: [Pause menu entries](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L315-L340)
[^s12]: [Menu look and screens](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/menus.md)
[^s13]: [Performance overlay](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L24-L36)
[^s14]: [When the overlay is left out](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L380-L392)
[^s15]: [vox_hud dependency](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L30-L35)
[^s16]: [Steam Deck notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L140-L147)
[^s17]: [Chat has no text field](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L112-L118)
[^s18]: [Travel after an arrival](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L75-L76)
[^s19]: [Ability bar keys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat_hud.rs#L23-L24)
[^s40]: [The Emotes screen](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-world/src/menu/emotes.rs)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- implements: [The hotbar returns; controls follow the reference game](../decisions/hotbar-returns.md)
- implements: [The performance overlay is vox_hud](../decisions/performance-overlay-crate.md)
- relates-to: [Controls and camera](controls-and-camera.md)
- relates-to: [Bag and items](../game/bag-and-items.md)
- relates-to: [Quests](../game/quests.md)
