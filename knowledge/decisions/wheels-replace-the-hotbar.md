---
type: Decision
id: wheels-replace-the-hotbar
title: Wheels replace the hotbar (partly reversed)
description: "The 2026-11-28 choice of a held block wheel and emote wheel with no hotbar. Partly reversed days later: the hotbar is back and the block wheel is off. The emote wheel stays."
tags:
  - controls
  - hud
  - gamepad
  - emotes
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: deprecated
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/wheels-replace-hotbar.md
    title: "Old note: the owner's decision of 2026-11-28"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wheel.rs#L1-L27"
    title: The two wheels and the switch that turns one off
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L156-L175"
    title: "Player help: the emote wheel"
links:
  - rel: relates-to
    to: controls-and-camera
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: hud-and-menus
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: superseded-by
    to: hotbar-returns
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
superseded_by: /decisions/hotbar-returns.md
x-vox-state: superseded
---

# Decision

On 2026-11-28 the owner chose no hotbar on screen. Two held wheels replaced it: a block wheel on the left bumper (Tab) and an emote wheel on the right bumper (G). The emote wheel could lock on to a player, prop or doorway, and the game then turned you to face it and played the clip once.[^s1]

# Today

Do not follow the block part of this decision. [The hotbar returned](hotbar-returns.md) and `BLOCK_WHEEL` is `false`. The block wheel's code is still there.[^s2]

The emote wheel is still in use, with new bindings: hold **B**, or D-pad left on a controller. It shows eight emotes, chosen on the Emotes screen and kept on the device. Right click or the left trigger locks on, up to 16 m.[^s2][^s3] Others see the emote with no new wire message, because it travels in the pose stream.[^s1]

Default emotes are neutral clips only, under the project's content rules.[^s1]

[^s1]: [Old note: the owner's decision of 2026-11-28](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/wheels-replace-hotbar.md)
[^s2]: [The two wheels and the switch that turns one off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/wheel.rs#L1-L27)
[^s3]: [Player help: the emote wheel](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L156-L175)

## Related

- relates-to: [Controls and camera](../systems/controls-and-camera.md)
- relates-to: [HUD and menus](../systems/hud-and-menus.md)
- superseded-by: [The hotbar returns; controls follow the reference game](hotbar-returns.md)
