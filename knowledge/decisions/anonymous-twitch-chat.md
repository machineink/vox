---
type: Decision
id: anonymous-twitch-chat
title: Read Twitch chat anonymously
description: Vox Stream reads Twitch chat over IRC as a read-only anonymous user, so a streamer sets only a channel name. It cannot send messages. Not tried against live Twitch.
tags:
  - twitch
  - chat
  - privacy
  - vox-stream
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L1-L7"
    title: The chat module
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/twitch.rs#L25-L30"
    title: The anonymous login
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/anonymous-twitch-irc.md
    title: "Old note: context and consequences"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/login.rs#L168-L225"
    title: "Viewer sign-in: read the name, revoke the token"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L484-L490"
    title: Live Twitch is untested
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/streamchat.rs#L1-L12"
    title: YouTube and Kick
links:
  - rel: relates-to
    to: audience-interaction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: viewer-questions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: local-first-avatar-app
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Vox Stream connects to Twitch IRC as a `justinfan` user. There is no login and no OAuth. The only setting is the channel name.[^s1][^s2]

# Why

Most streamer tools need OAuth and a token with chat scopes. Anonymous reading needs no setup and stores no credential, so there is none to leak.[^s3]

The cost: the app cannot send chat messages or use channel point redemptions.[^s3]

# Today

The one Twitch sign-in is for viewer questions. It uses the device code flow with a public client id and no secret. The app reads the username, then revokes the token.[^s3][^s4]

Other platforms work differently. YouTube needs the streamer's own API key. Kick uses an unofficial route that may change without notice.[^s6] A chat bot can also send commands to the local control server.[^s1]

Live Twitch chat and sign-in had not been tested when the project document was written.[^s5]

[^s1]: [The chat module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L1-L7)
[^s2]: [The anonymous login](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/twitch.rs#L25-L30)
[^s3]: [Old note: context and consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/anonymous-twitch-irc.md)
[^s4]: [Viewer sign-in: read the name, revoke the token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/login.rs#L168-L225)
[^s5]: [Live Twitch is untested](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L484-L490)
[^s6]: [YouTube and Kick](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/streamchat.rs#L1-L12)

## Related

- relates-to: [Audience interaction](../systems/audience-interaction.md)
- relates-to: [Viewer questions](../systems/viewer-questions.md)
- relates-to: [Vox Stream is local-first and voice-first](local-first-avatar-app.md)
- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
