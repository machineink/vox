---
type: Decision
id: world-voice-chat
title: World voice is relayed by the world server
description: Players talk to those nearby or to their raid party. The world server alone decides who hears each ADPCM packet, and never stores or logs it. No voice in the browser yet.
tags:
  - voice
  - networking
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/world-voice-chat.md
    title: "Old note: decision, limits and device test"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/voice.rs#L13-L44"
    title: Who hears a packet
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L403-L428"
    title: Checks, audience and export to neighbours
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L238-L238"
    title: Default voice radius
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L136-L137"
    title: Packet rate and burst per player
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/ghosts.rs#L527-L532"
    title: Nearby voice across a tile edge
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L372-L387"
    title: The voice packet
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/voice.md#L40-L58"
    title: "Player help: privacy and the browser"
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L100-L107"
    title: The voice radius flag takes blocks
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L112"
    title: A block is 0.25 m; metres to blocks
links:
  - rel: relates-to
    to: world-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adpcm-network-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: shared-code-for-avatar-and-game
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: audio-stack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: built
---

# Decision

World voice reuses the avatar app's IMA ADPCM voice, moved into the pure crate [vox-voice](../crates/vox-voice.md). Packets are 320 samples at 16 kHz mono, travel as droppable wire messages, and go through the world server.[^s1][^s7]

The server decides who hears, from state it knows itself:[^s2]

| Channel | Who hears |
| --- | --- |
| Nearby | Other players within the voice radius, 16 m by default[^s2][^s4] |
| Party | Other players in this world in the sender's raid party, at any distance. Guests are in no party[^s2][^s3] |

Watchers neither send nor receive. The sender never hears their own packet.[^s1][^s2]

# Why

ADPCM keeps a talker at about 8 KB/s and was already proven. Working out the audience on the server stops a client from listening where it should not, or from sending to everyone.[^s1]

# Today

- A bad or too frequent packet is dropped silently. The rate is 60 a second with a burst of 100.[^s3][^s5]
- Nearby voice also crosses a linked planet tile edge. Party voice stays in one world.[^s3][^s6]
- Voice is relayed, not recorded or logged. The microphone is off until the player turns it on.[^s3][^s8]
- There is no voice in the browser.[^s8]

An old note records one test on real speakers and a microphone on 2026-11-27. It led to a DC blocker and a gate that follows the room's noise. The speaker-to-microphone loop was not tried.[^s1] Older notes said the default radius was 32 blocks; it is now 64 blocks (16 m). `--voice-radius` takes blocks, not metres.[^s1][^s4][^s9][^s10]

[^s1]: [Old note: decision, limits and device test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/world-voice-chat.md)
[^s2]: [Who hears a packet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/voice.rs#L13-L44)
[^s3]: [Checks, audience and export to neighbours](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L403-L428)
[^s4]: [Default voice radius](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L238-L238)
[^s5]: [Packet rate and burst per player](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L136-L137)
[^s6]: [Nearby voice across a tile edge](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/ghosts.rs#L527-L532)
[^s7]: [The voice packet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L372-L387)
[^s8]: [Player help: privacy and the browser](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/voice.md#L40-L58)
[^s9]: [The voice radius flag takes blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L100-L107)
[^s10]: [A block is 0.25 m; metres to blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L112)

## Related

- relates-to: [Voice chat in worlds](../game/world-voice.md)
- relates-to: [ADPCM for network voice](adpcm-network-voice.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [The avatar app and the game share one codebase](shared-code-for-avatar-and-game.md)
- uses: [Audio and speech](../technologies/audio-stack.md)
