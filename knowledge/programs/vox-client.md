---
type: Program
id: vox-client
title: vox-client
description: "The game itself, one app for the desktop and the browser: it adds the window, camera, sign-in, intro and measuring tools around vox-world."
tags:
  - client
  - game
  - desktop
  - wasm
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1-L8"
    title: What the crate adds
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L1-L96"
    title: Desktop flags and startup
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L95-L99"
    title: Default world and directory
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L155-L210"
    title: Start options
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml
    title: Dependencies and features
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/launch.rs#L1-L17"
    title: Saved launch code
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/applog.rs#L1-L12"
    title: Log and crash records
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/measure.rs#L1-L5"
    title: Frame logging
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu/rows.rs#L80-L85"
    title: No voice in the browser
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh
    title: Browser build
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L39"
    title: Port 7780 is Limbo
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L116-L117"
    title: The --support-bundle flag
links:
  - rel: depends-on
    to: vox-dist
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: steamworks
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-settings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: webassembly-and-webgpu
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
---

# What it is for

`vox-client` is the player's game. The world itself (blocks, sky, weather, portals, other players, walking and building) is `vox-world`; this crate brings the window, camera, light and the player's character.[^s1] It depends on `vox-world`, `vox-core`, `vox-art`, `vox-settings`, `vox-support` and, on the desktop, `vox-dist`.[^s5]

# Two targets

- **Desktop:** `vox-client --token <launch code> [--world <ws url>]`.[^s2]
- **Browser:** the same code built to WebAssembly with WebGPU by `tools/dev/build_web.sh` and started by the site.[^s1][^s5][^s10] It takes no resource packs and has no settings file.[^s2] It has no voice.[^s9]

# Starting

The default world is `wss://vox.fail/w/7780/ws` (the code calls it the Void; that port is now Limbo's).[^s3][^s11] The token comes from `--token` or `VOX_TOKEN`, a `vox://login/<code>` link, or the saved code.[^s2][^s6] Without one, `--model` and `--name` join as a guest where allowed.[^s2]

| Flags | Use |
| --- | --- |
| `--detail`, `--quality`, `--render-scale`, `--upscaler`, `--aa`, `--frame-generation`, `--far-<key>` | drawing |
| `--watch` | look without joining |
| `--pack <dir>`, `--data-dir <path>`, `--no-intro` | packs, the player's folder, the intro |
| `--steam-sign-in` | Steam ticket sign-in (feature `steam`) |
| `--witness`, `--script`, `--play-login` | scripted test runs |

[^s2][^s4]

A flag or environment variable wins over `settings.toml`.[^s2] Edit mode is for the browser page only.[^s4]

# Build features

`dlss`, `steam`, `tracy` and `system-names`, all off by default.[^s5]

# Diagnosis

The desktop writes `vox.log` and crash records, and `--support-bundle <file>` zips them.[^s7][^s2][^s12] `VOX_FRAME_LOG` writes a CSV row per frame for performance work.[^s8]

[^s1]: [What the crate adds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1-L8)
[^s2]: [Desktop flags and startup](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L1-L96)
[^s3]: [Default world and directory](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L95-L99)
[^s4]: [Start options](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L155-L210)
[^s5]: [Dependencies and features](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml)
[^s6]: [Saved launch code](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/launch.rs#L1-L17)
[^s7]: [Log and crash records](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/applog.rs#L1-L12)
[^s8]: [Frame logging](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/measure.rs#L1-L5)
[^s9]: [No voice in the browser](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu/rows.rs#L80-L85)
[^s10]: [Browser build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh)
[^s11]: [Port 7780 is Limbo](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L39)
[^s12]: [The --support-bundle flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L116-L117)

## Related

- depends-on: [vox-dist](../crates/vox-dist.md)
- uses: [Steamworks](../technologies/steamworks.md)
- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-art](../crates/vox-art.md)
- depends-on: [vox-settings](../crates/vox-settings.md)
- depends-on: [vox-support](../crates/vox-support.md)
- uses: [Bevy 0.20.1](../technologies/bevy.md)
- uses: [WebAssembly and WebGPU](../technologies/webassembly-and-webgpu.md)
- depends-on: [vox-world](../crates/vox-world.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
