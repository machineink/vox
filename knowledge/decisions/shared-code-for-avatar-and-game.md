---
type: Decision
id: shared-code-for-avatar-and-game
title: The avatar app and the game share one codebase
description: Vox Stream (once Block Avatar) and the game share rendering, wardrobe, voice, logging and bevel code through the library crates, and one Vox folder on disk.
tags:
  - architecture
  - vox-stream
  - shared-code
  - rename
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/avatar-and-game-shared-code.md
    title: "Old note: what was shared and deferred"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/avatar-and-game-shared-code.md#L1-L62"
    title: The analysis and bead plan
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L9-L14"
    title: The crates Vox Stream uses
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L42-L91"
    title: Which folder it uses
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L24-L28"
    title: Installer keys, old and new
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L520-L530"
    title: Bevels in the game are opt-in
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/avatar-and-game-shared-code.md#L465-L470"
    title: World voice in the avatar deferred
links:
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: engine-free-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: local-first-avatar-app
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Epic `vox-9xt` (2026-12): rename Block Avatar, keep its files in the shared Vox folder, and merge copied code into the libraries.[^s1] Vox Stream depends on `vox-core`, `vox-world`, `vox-voice`, `vox-link`, `vox-art` and `vox-settings`.[^s3]

Shared by this work: value noise, the random number generator, block mesh parts, wardrobe placement, clip graphs, microphone and playback code, the log writer, atomic settings writes and the bevel pass.[^s1]

# Why

The app already used the game's libraries for much of its work. What remained was copy and paste at the edges, and some copies had drifted apart.[^s2]

# Today

- The app is **Vox Stream** (`vox_stream`, `bins/vox-stream/`). It was Block Avatar, then Vox Avatar.[^s1][^s2][^s5]
- An installed copy keeps its files in `Stream` inside the Vox folder. A portable copy, or one run from source, keeps them in the program's folder if that is writable and `VOX_HOME` is not set. When the Vox folder is used, an older `Avatar` folder is renamed and older Block Avatar folders are moved in. `VOX_STREAM_HOME` overrides the choice; the two older variable names still work.[^s4]
- The older note says the folder is `Avatar` and the crate `vox_avatar`.[^s1]
- Bevelled characters in the game need `--bevel on`.[^s6] The old note says the measured cost was about 3 ms a frame with 21 characters on a laptop, against a 0.3 ms gate.[^s1]
- World voice chat in Vox Stream was left out: sending a streamer's microphone to other players needs its own owner decision.[^s7]

The design document still says "proposed, nothing built". That is out of date.[^s2][^s3]

[^s1]: [Old note: what was shared and deferred](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/avatar-and-game-shared-code.md)
[^s2]: [The analysis and bead plan](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/avatar-and-game-shared-code.md#L1-L62)
[^s3]: [The crates Vox Stream uses](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L9-L14)
[^s4]: [Which folder it uses](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L42-L91)
[^s5]: [Installer keys, old and new](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L24-L28)
[^s6]: [Bevels in the game are opt-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L520-L530)
[^s7]: [World voice in the avatar deferred](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/avatar-and-game-shared-code.md#L465-L470)

## Related

- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [vox-client](../programs/vox-client.md)
- relates-to: [vox-world](../crates/vox-world.md)
- relates-to: [vox-core stays free of Bevy](engine-free-core.md)
- relates-to: [Vox Stream is local-first and voice-first](local-first-avatar-app.md)
