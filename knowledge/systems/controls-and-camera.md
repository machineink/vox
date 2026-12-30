---
type: System
id: controls-and-camera
title: Controls and camera
description: Three views with the view from above as the default, a rebindable action layer for keyboard, mouse and gamepad, button hints for the last device, and a combat mode that needs a mouse.
tags:
  - client
  - controls
  - camera
  - gamepad
  - input
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L5-L40"
    title: The three views
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L77-L99"
    title: Which view a start begins in
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L90-L100"
    title: Tilt of the view from above
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/mod.rs#L1-L12"
    title: Input as actions
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L29-L127"
    title: Default bindings and unbound actions
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/mod.rs#L170-L182"
    title: Action layers
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md
    title: Player help for controls
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/controls.rs#L14-L20"
    title: Flight rule
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L254-L255"
    title: The manual controller matrix
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L42-L75"
    title: Fixed cameras
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: view-from-above-by-default
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: hotbar-returns
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: hud-and-menus
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: movement-feel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Views

| view | how you look and aim |
| --- | --- |
| From above (default in `vox-client`) | the mouse is a pointer; left click walks; the wheel zooms; Q and R turn |
| First person | the mouse or right stick looks round |
| Behind the shoulder | close behind, looks round like first person |

F5 or D-pad up cycles them.[^s1][^s7] The view from above tilts from 38 degrees zoomed in to 62 degrees zoomed out.[^s3] `--camera` sets the starting view. Script, witness, screenshot and frame-log runs start in first person, and so does a bare `WorldClient`, which Vox Stream uses.[^s1][^s2] A level can also place fixed cameras in zones.[^s10]

# Actions

Game code asks for an action, never a key. Bindings can be changed and are saved. Button hints follow the device touched last.[^s4] Actions in different layers (menus, game, emote wheel) may share a button.[^s6]

| action | key or mouse | controller |
| --- | --- | --- |
| Walk, jump, sprint | WASD, Space, Ctrl | left stick, South, left stick click |
| Break, place | left, right click (from above: Shift + right click, right click) | right, left trigger |
| Quick blocks | 1 to 9 (also the wheel, except from above) | bumpers |
| Inventory, menu | E, Esc | North, Start |
| Emote wheel | B | D-pad left |
| Build mode | C | D-pad right |
| Combat mode, potion, journal | Z, H, J | none by default |

[^s5][^s7]

# Rules

- Flight is off in a world with damage, except while editing.[^s8]
- Combat mode works only from above, because it aims with the pointer.[^s5][^s7]
- Chat has a key but no text field yet.[^s5]

# Gaps

The controls help page does not list J for the journal.[^s7][^s5] The design asks for a manual controller matrix (Xbox, PlayStation, Switch Pro, Steam Deck) before release. Whether it was run was not checked.[^s9]

[^s1]: [The three views](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L5-L40)
[^s2]: [Which view a start begins in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L77-L99)
[^s3]: [Tilt of the view from above](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L90-L100)
[^s4]: [Input as actions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/mod.rs#L1-L12)
[^s5]: [Default bindings and unbound actions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L29-L127)
[^s6]: [Action layers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/mod.rs#L170-L182)
[^s7]: [Player help for controls](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md)
[^s8]: [Flight rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/controls.rs#L14-L20)
[^s9]: [The manual controller matrix](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L254-L255)
[^s10]: [Fixed cameras](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L42-L75)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- implements: [The view from above is the default](../decisions/view-from-above-by-default.md)
- implements: [The hotbar returns; controls follow the reference game](../decisions/hotbar-returns.md)
- relates-to: [HUD and menus](hud-and-menus.md)
- relates-to: [Combat](../game/combat.md)
- relates-to: [Movement feel](../game/movement-feel.md)
