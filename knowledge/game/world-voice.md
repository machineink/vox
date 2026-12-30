---
type: Game System
id: world-voice
title: Voice chat in worlds
description: "Voice in a world is relayed by the world server: nearby voice within 16 m by default, party voice to raid party members in that world. Desktop only, off until turned on."
tags:
  - voice
  - server
  - audio
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/voice.md
    title: Player guide
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/voice.rs#L11-L45"
    title: Who hears a packet
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L404-L437"
    title: Relay rules
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L357-L364"
    title: Packet format
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L136-L137"
    title: Rate limit
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L238"
    title: Default radius
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/mod.rs#L13-L20"
    title: Native-only modules
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/laws.rs#L1-L12"
    title: Voice is asked of the laws
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/bounding-volume-hierarchy.md
    title: Analysis of spatial indexes, 2026-11-28
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/mix.rs#L55-L69"
    title: How nearby voice is panned
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L56-L98"
    title: Default voice buttons
links:
  - rel: derived-from
    to: world-voice-chat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adpcm-network-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: friends-groups-and-raids
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Channels

| Channel | Who hears it |
| --- | --- |
| Nearby | players within 16 m (64 blocks) by default, in three dimensions, fading with distance |
| Party | members of your raid party in the same world, at any distance |

[^s1][^s2][^s6]

Guests have no party, so they have only nearby. On a planet, nearby voice also reaches players over a tile's edge.[^s1][^s3]

Nearby voice is panned by bearing with no minimum level in the far ear, so someone exactly to your left or right is heard in one ear only.[^s9]

# Relay rules

A packet is 20 ms of 16 kHz ADPCM, 160 bytes.[^s4] The server checks the player's rate (60 packets a second, bursts of 100) and the packet's shape before anything else. A sender never hears their own packet.[^s5][^s3][^s2] It relays the packet as it is, does not store or log it, and drops it for a player whose queue is full. Witnesses hear nothing.[^s3] A world's laws may refuse speech in a place.[^s8]

Nearby voice checks every player for each 20 ms packet.[^s3] If crowds make that slow, use a grid of player positions, not a bounding volume hierarchy, because players move every tick. This is a recommendation; nothing is adopted.[^s10]

# On the player's side

Voice is off by default and nothing opens the microphone until it is turned on. Push to talk is the default (V, or right stick click); open mic is the other mode. N, or Select, switches channel. Players can be muted, but mutes are not saved. `docs/help/voice.md` still gives the old buttons.[^s1][^s11]

Voice is in the desktop client only. The browser does not have it.[^s1][^s7]

[^s1]: [Player guide](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/voice.md)
[^s2]: [Who hears a packet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/voice.rs#L11-L45)
[^s3]: [Relay rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L404-L437)
[^s4]: [Packet format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L357-L364)
[^s5]: [Rate limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L136-L137)
[^s6]: [Default radius](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L238)
[^s7]: [Native-only modules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/mod.rs#L13-L20)
[^s8]: [Voice is asked of the laws](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/laws.rs#L1-L12)
[^s10]: [Analysis of spatial indexes, 2026-11-28](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/bounding-volume-hierarchy.md)
[^s9]: [How nearby voice is panned](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/mix.rs#L55-L69)
[^s11]: [Default voice buttons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L56-L98)

## Related

- implements: [World voice is relayed by the world server](../decisions/world-voice-chat.md)
- implements: [ADPCM for network voice](../decisions/adpcm-network-voice.md)
- relates-to: [Friends, groups and raid parties](friends-groups-and-raids.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- part-of: [vox-server](../programs/vox-server.md)
