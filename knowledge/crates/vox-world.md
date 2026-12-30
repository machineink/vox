---
type: Crate
id: vox-world
title: vox-world
description: "The Bevy crate that draws a Vox world and talks to its server: meshing, sky, portals, far field, prediction, HUD, voice and the editor, shared by the client and Vox Stream."
tags:
  - crate
  - bevy
  - rendering
  - client
  - wasm
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T00:30:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/lib.rs#L1-L31"
    title: Purpose and what the host app provides
  - id: s2
    resource: "https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-world/src/lib.rs#L33-L95"
    title: Module list
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml
    title: Dependencies and features
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L45-L45"
    title: The crate's row in the repository map
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L1-L18"
    title: The client state and its child modules
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L1-L60"
    title: Device profiles
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L1-L8"
    title: The fixed step
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L530-L537"
    title: The editor is added in the browser only
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L172-L175"
    title: Chunks sent at join
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/join.rs#L55-L66"
    title: Streaming clients get the nearest first
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/vox-world.md#L59-L59"
    title: The older note
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Dependency direction
links:
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-dist
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-graph
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-settings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-link
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-world` is a Vox world on screen. The player client ([vox-client](../programs/vox-client.md), desktop and browser) and Vox Stream share it.[^s1] It is the only shared library crate that depends on Bevy.[^s11]

The host app supplies a camera marked `WorldCamera`, a `LocalAvatar` for the player's own character and a `WorldRender` with the quality to draw at.[^s1]

## Main parts

| Area | Modules |
| --- | --- |
| Server link and state | `client/` (link, receive, chunks, poses, controls, camera, commands) |
| Blocks and nature | `blocks`, `materials`, `biomes`, `plants`, `cover`, `foliage`, `water`, `fire_draw`, `icicles`, `wildlife` |
| Sky and places | `outdoors`, `portals`, `entities`, `ambience` |
| Far field | `client` far tiles and rings, `far_tree`, `far_march`, `detail` |
| Screen | `hud`, `wheel`, `emote`, `socials`, `menu`, `minimap`, `journal`, `talk`, `combat_hud`, `input/` |
| Image | `aa`, `upscale`, `framegen`, `shadows`, `bevel` |
| Other | `agents`, `combat`, `items`, `drops`, `props`, `wardrobe`, `voice`, `packs`, `signed_packs`, `editor`, `files` |

[^s2][^s4][^s5]

## Things to know

- Device profiles (`desktop`, `browser`, `mobile`, `high`, `deck`) set draw distance and budgets. `high` is used only when asked for; `deck` is picked on a Steam Deck.[^s6]
- The player's body advances in fixed 1/60 s steps made from commands; the frame only draws between the last two.[^s7]
- The editor needs a web page to talk to, so the client adds it only in the browser.[^s8]
- `files` reads from disk on the desktop. In the browser, files are fetched first.[^s1][^s2][^s4]
- DLSS is an optional cargo feature, off by default.[^s3]

Older notes said the server sends every chunk on join. A client that streams now gets the nearest 400 first and the rest paced.[^s10][^s9][^s12]

## Dependencies

[vox-core](vox-core.md), [vox-format](vox-format.md), [vox-art](vox-art.md), [vox-dist](vox-dist.md), [vox-graph](vox-graph.md), [vox-voice](vox-voice.md), [vox-settings](vox-settings.md) and, natively, [vox-link](vox-link.md). The browser uses its own WebSocket.[^s3]

[^s1]: [Purpose and what the host app provides](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/lib.rs#L1-L31)
[^s2]: [Module list](https://github.com/machineink/vox/blob/6e9bf5bdc540fe82b45e5733d9404f00fafe918a/crates/vox-world/src/lib.rs#L33-L95)
[^s3]: [Dependencies and features](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml)
[^s4]: [The crate's row in the repository map](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L45-L45)
[^s5]: [The client state and its child modules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L1-L18)
[^s6]: [Device profiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L1-L60)
[^s7]: [The fixed step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/predict_move.rs#L1-L8)
[^s8]: [The editor is added in the browser only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L530-L537)
[^s9]: [Chunks sent at join](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L172-L175)
[^s12]: [Streaming clients get the nearest first](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/join.rs#L55-L66)
[^s10]: [The older note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/vox-world.md#L59-L59)
[^s11]: [Dependency direction](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)

## Related

- uses: [Bevy 0.20.1](../technologies/bevy.md)
- depends-on: [vox-core](vox-core.md)
- depends-on: [vox-format](vox-format.md)
- depends-on: [vox-art](vox-art.md)
- depends-on: [vox-dist](vox-dist.md)
- depends-on: [vox-graph](vox-graph.md)
- depends-on: [vox-voice](vox-voice.md)
- depends-on: [vox-settings](vox-settings.md)
- depends-on: [vox-link](vox-link.md)
