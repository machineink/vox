---
type: Program
id: vox-stream
title: Vox Stream (vox-stream)
description: "Vox Stream is the streaming app: a microphone-driven block character for OBS and video calls, formerly Block Avatar and Vox Avatar."
tags:
  - stream
  - avatar
  - obs
  - audio
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L4-L60"
    title: Module doc and module groups
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L9-L52"
    title: Features
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L76-L134"
    title: Install, files and the old name
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L203-L291"
    title: Control page, hotkeys and virtual cameras
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L731-L755"
    title: Network shows
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L1-L75"
    title: Virtual camera backends
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml
    title: Dependencies and features
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L27-L29"
    title: The rename
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/cli.rs#L85-L96"
    title: World and show flags
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml
    title: Release workflow
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L1100-L1104"
    title: Windows camera writer not run
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L481-L497"
    title: The /dl/ allow-list
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L42-L91"
    title: Which folder it uses
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L145-L156"
    title: The launcher's /dl/stream/ paths
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/cli.rs#L40-L41"
    title: What --world does
links:
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-settings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-link
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: show-relay-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: derived-from
    to: shared-code-for-avatar-and-game
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: local-first-avatar-app
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: avatar-runtime
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

Vox Stream (crate `vox_stream`, `bins/vox-stream`) turns your microphone into a block-style character for streams and videos. It was called Block Avatar, then Vox Avatar; it was renamed before its first release.[^s1][^s3][^s8] The old `BLOCK_AVATAR_*` variables still work, and old user files are moved on first start.[^s3]

# Feature areas

| Area | What it does | Modules |
| --- | --- | --- |
| Voice to character | lip sync in five styles, nods, blinks, shout, sleep, laugh and sing reactions, expressions and emotes | `sound`, `character` |
| Scene | sets or a plain or transparent background, studio light, auto-director, speech bubbles, chat crowd | `scene` |
| Audience | chat throws and dress-up, Twitch raids, subs and bits, polls, viewer questions, live co-host | `audience` |
| Output | virtual camera, vertical shorts and comic strips | `output` |
| Control | keys, a control page on `127.0.0.1:7777`, Windows global hotkeys | `controls` |
| Network | host, watch or guest a show through [vox-relay](vox-relay.md); enter a Vox world with `--world` | `network` |

[^s1][^s2][^s4][^s5][^s9][^s15]

The voice analysis itself is the `vox-voice` crate. It also depends on `vox-world`, `vox-core`, `vox-link`, `vox-art` and `vox-settings`. Speech-to-text is the optional `whisper` feature.[^s1][^s7]

# Platforms

The virtual camera writes to the OBS Virtual Camera driver on Windows and to a v4l2loopback device on Linux.[^s4][^s6] The manual's install section still says the Linux build has no virtual webcam; the code has the Linux writer.[^s3][^s6] The manual says the Windows camera writer has not been run on Windows.[^s11] Global hotkeys are Windows only.[^s4]

# Files and release

An installed copy keeps settings and clips in the `Stream` folder of the Vox folder. A portable copy, or one run from source, keeps them in the program's folder if that is writable and `VOX_HOME` is not set. `VOX_STREAM_HOME` overrides the choice.[^s13] The manual still calls the folder `Avatar`.[^s3] It releases on its own `stream-v*` tags, apart from the game.[^s10] The edge Worker does not yet serve the `/dl/stream/` paths the launcher asks for; see [download channel](../services/download-channel.md).[^s12][^s14]

[^s1]: [Module doc and module groups](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L4-L60)
[^s2]: [Features](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L9-L52)
[^s3]: [Install, files and the old name](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L76-L134)
[^s4]: [Control page, hotkeys and virtual cameras](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L203-L291)
[^s5]: [Network shows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L731-L755)
[^s6]: [Virtual camera backends](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L1-L75)
[^s7]: [Dependencies and features](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml)
[^s8]: [The rename](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L27-L29)
[^s9]: [World and show flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/cli.rs#L85-L96)
[^s10]: [Release workflow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml)
[^s11]: [Windows camera writer not run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L1100-L1104)
[^s12]: [The /dl/ allow-list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L481-L497)
[^s13]: [Which folder it uses](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L42-L91)
[^s14]: [The launcher's /dl/stream/ paths](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L145-L156)
[^s15]: [What --world does](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/cli.rs#L40-L41)

## Related

- depends-on: [vox-art](../crates/vox-art.md)
- depends-on: [vox-settings](../crates/vox-settings.md)
- uses: [Bevy 0.20.1](../technologies/bevy.md)
- depends-on: [vox-world](../crates/vox-world.md)
- depends-on: [vox-voice](../crates/vox-voice.md)
- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-link](../crates/vox-link.md)
- speaks: [Show relay protocol](../protocols/show-relay-protocol.md)
- implements: [The avatar app and the game share one codebase](../decisions/shared-code-for-avatar-and-game.md)
- implements: [Vox Stream is local-first and voice-first](../decisions/local-first-avatar-app.md)
- relates-to: [Vox Stream runtime](../systems/avatar-runtime.md)
