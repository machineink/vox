---
type: Decision
id: local-first-avatar-app
title: Vox Stream is local-first and voice-first
description: "Vox Stream's principles: the microphone drives everything, one local program with no account or cloud, every feature is a text command, and failures are shown without stopping it."
tags:
  - principles
  - vox-stream
  - privacy
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L43-L49"
    title: Design principles
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/local-first-single-binary-avatar.md
    title: Old note
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L18-L20"
    title: The log file
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L426"
    title: The control server binds to this machine only
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L313"
    title: Flags that reach other machines
links:
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-control
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: anonymous-twitch-chat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shared-code-for-avatar-and-game
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

1. **Voice first.** The microphone drives everything by default. Keys, the control page, chat and hotkeys only add to it.[^s1]
2. **One program, local first.** No account, no cloud service, no server to run. The app serves its own two web pages.[^s1]
3. **No setup for Twitch chat.** Chat is read anonymously; only viewer questions use a sign-in.[^s1]
4. **One command path.** Every feature is a text command, shared by keyboard, control page, hotkeys, chat gags and outside bots.[^s1]
5. **Fail visibly, keep running.** A missing optional piece disables one feature, not the app.[^s1]

# Why

No webcam, rig or VTuber toolchain should be needed to stream with it.[^s2]

# Today

Problems go to `stream.log` and to the control page. The principles text and older notes call the file `avatar.log`.[^s3][^s1][^s2] The control server listens on 127.0.0.1 only.[^s4]

Network features (a world, watching or joining a show) are optional and chosen by flag.[^s5] The online Vox game, with its accounts and servers, is the exception to "no account", not part of the app's core.[^s2]

[^s1]: [Design principles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L43-L49)
[^s2]: [Old note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/local-first-single-binary-avatar.md)
[^s3]: [The log file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L18-L20)
[^s4]: [The control server binds to this machine only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L426)
[^s5]: [Flags that reach other machines](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L313)

## Related

- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [Vox Stream control](../systems/avatar-control.md)
- relates-to: [Read Twitch chat anonymously](anonymous-twitch-chat.md)
- relates-to: [The avatar app and the game share one codebase](shared-code-for-avatar-and-game.md)
