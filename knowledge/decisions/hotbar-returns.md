---
type: Decision
id: hotbar-returns
title: The hotbar returns; controls follow the reference game
description: A nine-slot hotbar replaced the block wheel, default keyboard and controller bindings follow the reference block game, and new UI fonts and icons ship in the official pack.
tags:
  - controls
  - hud
  - gamepad
  - fonts
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/hotbar-returns-reference-controls.md
    title: "Old note: the owner's decision of 2026-12-02"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud.rs#L1-L7"
    title: The hotbar in the HUD
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wheel.rs#L24-L27"
    title: The block wheel is off
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L1-L120"
    title: "Player help: default controls"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L305-L312"
    title: Saved control layout versions
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/block-catalogue-and-resource-packs.md#L22-L22"
    title: "Old note: why not Google's servers"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/fonts/README.md#L6-L16"
    title: The font files that ship
links:
  - rel: relates-to
    to: controls-and-camera
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: hud-and-menus
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: wheels-replace-the-hotbar
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

On 2026-12-02 the owner brought back a nine-slot hotbar at the bottom centre and turned the block wheel off. Default keyboard and controller bindings follow the reference block game's. The HUD uses Barlow Semi Condensed, Bebas Neue and Material Symbols icons, shipped in the official pack rather than loaded from Google's servers.[^s1]

An old note gives three reasons: fetching from Google would hand it every player's address, Google serves browsers woff2 while Bevy reads only ttf and otf, and the file URLs are versioned.[^s6] The fonts are still committed as `.ttf` files.[^s7]

This partly reverses [Wheels replace the hotbar](wheels-replace-the-hotbar.md). The emote wheel stays.[^s1]

# Today

- The HUD draws nine quick blocks and names the picked one for a moment.[^s2]
- `BLOCK_WHEEL` is `false`. The wheel's code is kept, so one constant brings it back.[^s3]
- Number keys and the mouse wheel pick blocks on a keyboard; the bumpers step through them on a controller. B or D-pad left holds the emote wheel. The inventory is E, or the top face button.[^s4]

The defaults have moved on since the decision:[^s4]

- The game now starts in the view from above, where the mouse is a pointer and the wheel zooms.
- F5 cycles the three views.
- D-pad right turns on build mode (layout 3).[^s5]
- In combat mode, from above, the number keys 1 to 6 use abilities rather than pick blocks.

Saved controls carry a layout version. A file from an older layout moves to the newest defaults once, and a binding the player changed stays.[^s4][^s5] The full table is in `docs/help/controls.md`.[^s4]

[^s1]: [Old note: the owner's decision of 2026-12-02](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/hotbar-returns-reference-controls.md)
[^s2]: [The hotbar in the HUD](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/hud.rs#L1-L7)
[^s3]: [The block wheel is off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wheel.rs#L24-L27)
[^s4]: [Player help: default controls](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L1-L120)
[^s5]: [Saved control layout versions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L305-L312)
[^s6]: [Old note: why not Google's servers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/block-catalogue-and-resource-packs.md#L22-L22)
[^s7]: [The font files that ship](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/fonts/README.md#L6-L16)

## Related

- relates-to: [Controls and camera](../systems/controls-and-camera.md)
- relates-to: [HUD and menus](../systems/hud-and-menus.md)
- relates-to: [Wheels replace the hotbar (partly reversed)](wheels-replace-the-hotbar.md)
- relates-to: [The official pack (vox)](../content/official-pack.md)
