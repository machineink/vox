---
type: System
id: avatar-control
title: Vox Stream control
description: "How Vox Stream is driven: one text command language, a local control page and HTTP API on port 7777, keys, Windows global hotkeys, the settings file and the user folder."
tags:
  - vox-stream
  - control
  - api
  - settings
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L1-L9"
    title: The control server
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L420-L545"
    title: Routes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L643-L656"
    title: Origin guard
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L85-L92"
    title: Page tabs
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/commands.rs#L200-L245"
    title: Keys
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L1-L22"
    title: Global hotkeys
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L22-L32"
    title: Default hotkeys
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/settings.rs#L20-L48"
    title: Saving settings
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L1-L22"
    title: Folder and log
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md
    title: The manual and command list
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/commands.rs#L1-L2"
    title: One command set
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L6-L7"
    title: Throw command with a viewer name
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/cli.rs#L78"
    title: Default control port
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L29-L31"
    title: Log size cap
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L92"
    title: Settings file name
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L506"
    title: Ctrl+Alt is AltGr
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/control-surfaces.md#L21-L25"
    title: Older names
links:
  - rel: part-of
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-runtime
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: viewer-questions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-altgr-hotkeys
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# One command language

Every action is text, `verb` or `verb:argument`, for example `face:2`, `play:Victory` or `throw:tomato:Name`. The control page, `GET /cmd/...`, Stream Deck buttons, keys and hotkeys share it.[^s1][^s5][^s6][^s11][^s12] The full list is in the manual.[^s10]

# Control server

It listens on 127.0.0.1, port 7777 unless `--port` says otherwise.[^s1][^s2][^s13]

| route | gives |
| --- | --- |
| `/` | the page, with tabs Stream, Chat, Questions, Show, Clips, Hotkeys |
| `/cmd/<command>` | runs a command |
| `/state`, `/mics`, `/checks` | JSON |
| `/questions`, `/q/<id>.wav` | the question queue; fetching a recording marks it as heard |
| `/preview.jpg` | the shorts camera, while recording |

[^s2][^s4]

**Guard:** a request is refused if `Host` names anything but this machine at this port, or if `Sec-Fetch-Site` says it came from another site. Requests with neither header pass, so curl and Stream Deck work.[^s3] There is no login: any local program can drive the app and fetch recordings.[^s2][^s3]

# Hotkeys

Windows only. `hotkeys.txt` maps a key combination to one command. The defaults use Ctrl+Alt, which is AltGr on many European layouts.[^s6][^s7][^s16] See [the risk](../risks/risk-altgr-hotkeys.md).

# Files

Settings are `key=value` lines in `stream_settings.txt`. Saving updates only the given keys, strips control characters and replaces the file atomically.[^s8][^s15]

The folder is `VOX_STREAM_HOME` if set, else the program folder for a portable copy or a source run (if it is writable and `VOX_HOME` is not set), else a `Stream` folder inside the Vox folder. The log is `stream.log`, capped at 8 MB.[^s9][^s14]

Older notes named `avatar_settings.txt`, `avatar.log` and a `Vox Avatar` folder. All three were renamed.[^s9][^s8][^s15][^s17]

[^s1]: [The control server](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L1-L9)
[^s2]: [Routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L420-L545)
[^s3]: [Origin guard](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L643-L656)
[^s4]: [Page tabs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L85-L92)
[^s5]: [Keys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/commands.rs#L200-L245)
[^s6]: [Global hotkeys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L1-L22)
[^s7]: [Default hotkeys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L22-L32)
[^s8]: [Saving settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/settings.rs#L20-L48)
[^s9]: [Folder and log](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L1-L22)
[^s10]: [The manual and command list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md)
[^s11]: [One command set](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/commands.rs#L1-L2)
[^s12]: [Throw command with a viewer name](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/chat/mod.rs#L6-L7)
[^s13]: [Default control port](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/cli.rs#L78)
[^s14]: [Log size cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/applog.rs#L29-L31)
[^s15]: [Settings file name](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L92)
[^s16]: [Ctrl+Alt is AltGr](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L506)
[^s17]: [Older names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/control-surfaces.md#L21-L25)

## Related

- part-of: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [Vox Stream runtime](avatar-runtime.md)
- relates-to: [Viewer questions](viewer-questions.md)
- relates-to: [Launcher](launcher-system.md)
- relates-to: [Default hotkeys can steal AltGr characters](../risks/risk-altgr-hotkeys.md)
