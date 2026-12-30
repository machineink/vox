---
type: System
id: audience-interaction
title: Audience interaction
description: "Twitch, YouTube and Kick chat in Vox Stream: throws, dress-up, polls, a small crowd, raid and sub moments, a co-host, and the limits that stop spam taking over."
tags:
  - vox-stream
  - chat
  - twitch
  - audience
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L1-L9"
    title: Chat-thrown props
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/streamchat.rs#L1-L13"
    title: YouTube and Kick
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L138-L235"
    title: Who may act and the throw gate
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/wardrobe.rs#L1-L8"
    title: Dress-up
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/wardrobe.rs#L322-L332"
    title: Dress-up cooldown
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L328-L340"
    title: Dress-up defaults
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/poll.rs#L1-L8"
    title: Polls
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/crowd.rs#L1-L24"
    title: The crowd
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/events.rs#L1-L8"
    title: Raids and subs
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/throws.rs#L215-L222"
    title: Bits
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L255-L265"
    title: Muted viewers
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/cohost.rs#L1-L9"
    title: Co-host
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L468-L485"
    title: The clip command
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/wardrobe.rs#L338-L356"
    title: The broadcaster skips the dress-up cooldown
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/throws.rs#L105-L116"
    title: Chat throws pass the limits
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/throws.rs#L70-L75"
    title: Chat throws queue under the sender's name
links:
  - rel: part-of
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: anonymous-twitch-chat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: viewer-questions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-control
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Chat sources

- **Twitch:** read anonymously over IRC as a `justinfan` user. Only the channel name is set.[^s1]
- **YouTube:** the Data API with the streamer's own key and video id, polled every 8 s by default, which fits the free daily quota for about a 4-hour stream. Super Chats count as bits and new members as subs.[^s2]
- **Kick:** the websocket Kick's own page uses. It is unofficial and may break.[^s2]
- A bot can send `GET /cmd/throw:tomato:Name` to the local control port.[^s1]

# What viewers can do

| feature | how | limits |
| --- | --- | --- |
| Throws | `!tomato`, `!egg`, `!confetti` | one per viewer per 12 s, 0.6 s between any two, 3 in the air[^s1][^s3] |
| Dress-up | `!hat`, `!glasses`, `!hold`, `!wear` | 30 s per viewer; comes off after 10 min; everyone, subs and VIPs, or mods (default everyone)[^s4][^s5][^s6] |
| Polls | `!1`, `!2` | one vote each, can change[^s7] |
| Crowd | chatting; `!me dog` | 8 at once; leave after 3 quiet minutes[^s8] |
| Clip | `!clip` | moderators and the broadcaster[^s13] |

The broadcaster may always dress the character up, with no cooldown. Throws typed in chat are limited for everyone.[^s3][^s14][^s15][^s16]

# Moments

A raid brings 3 to 16 small characters, one per 10 raiders. A sub or gift brings confetti and a celebration.[^s9] Bits become tomatoes, one per 100 up to 8, with a giant one from 500.[^s10]

# Moderation

The app keeps bans and timeouts from the platforms and ignores those viewers for that time.[^s11] A banned viewer leaves the crowd.[^s8]

# Co-host

A second microphone can drive a second character, for a friend in the room or on a call.[^s12]

[^s1]: [Chat-thrown props](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L1-L9)
[^s2]: [YouTube and Kick](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/streamchat.rs#L1-L13)
[^s3]: [Who may act and the throw gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L138-L235)
[^s4]: [Dress-up](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/wardrobe.rs#L1-L8)
[^s5]: [Dress-up cooldown](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/wardrobe.rs#L322-L332)
[^s6]: [Dress-up defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L328-L340)
[^s7]: [Polls](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/poll.rs#L1-L8)
[^s8]: [The crowd](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/crowd.rs#L1-L24)
[^s9]: [Raids and subs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/events.rs#L1-L8)
[^s10]: [Bits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/throws.rs#L215-L222)
[^s11]: [Muted viewers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L255-L265)
[^s12]: [Co-host](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/cohost.rs#L1-L9)
[^s13]: [The clip command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L468-L485)
[^s14]: [The broadcaster skips the dress-up cooldown](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/wardrobe.rs#L338-L356)
[^s15]: [Chat throws pass the limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/throws.rs#L105-L116)
[^s16]: [Chat throws queue under the sender's name](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/throws.rs#L70-L75)

## Related

- part-of: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- implements: [Read Twitch chat anonymously](../decisions/anonymous-twitch-chat.md)
- relates-to: [Viewer questions](viewer-questions.md)
- relates-to: [Vox Stream control](avatar-control.md)
- relates-to: [Vox Stream rendering and outputs](avatar-rendering.md)
