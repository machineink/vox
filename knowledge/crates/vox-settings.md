---
type: Crate
id: vox-settings
title: vox-settings
description: Reads and writes the player's settings files (settings.toml, controls.json, voice.json) the same way for the desktop client and the launcher, leniently and atomically.
tags:
  - crate
  - settings
  - launcher
  - client
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/src/lib.rs#L1-L21"
    title: Files and rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/src/lib.rs#L31-L93"
    title: Allowed values, size cap and atomic write
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/src/lib.rs#L270-L285"
    title: Saving keeps unknown tables
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L823-L832"
    title: The test that copied names still match
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/Cargo.toml
    title: Dependencies
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L185-L195"
    title: Vox Stream's use of the atomic write
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/settings.rs#L1-L9"
    title: The launcher's settings page backend
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L1-L8"
    title: The game's controls file
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/settings.rs#L93-L104"
    title: The sections the launcher page edits
links:
  - rel: supports
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: controls-and-camera
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-settings` is one engine-free crate for the player's settings files, so the [client](../programs/vox-client.md) and the [launcher](../programs/vox-launcher.md) cannot drift apart. It depends on no other Vox crate.[^s1][^s5]

| File | Holds |
| --- | --- |
| `settings.toml` | `[graphics]` defaults (detail, intro, far-field overrides, upscaler, anti-aliasing, frame generation) and `[display]` (window mode, frame limit, brightness) |
| `controls.json` | Key, mouse and gamepad bindings by name, and how controls feel |
| `voice.json` | Voice chat settings |

[^s1][^s2][^s8]

## Rules

- Every file is read leniently: a missing or unreadable file, or a wrong value, keeps the default and never stops the game. A file over 1 MiB is ignored.[^s1][^s2]
- Writes go to a temporary file that is renamed into place.[^s2]
- Flags and environment variables win over `settings.toml`.[^s1]
- Frame limits are 30, 60, 144 or 0 (none). Brightness is -2 to 2 stops.[^s2]
- Saving keeps tables this version does not know, but replaces `[graphics]` whole and drops comments.[^s3]
- It cannot depend on `vox-world`, so names such as detail profiles and far-field keys are copied here; a test in `vox-world` checks that they match.[^s1][^s4]
- In the browser the file calls return defaults or errors; the browser keeps controls in local storage.[^s1]

## Other users

Vox Stream uses `write_atomic` for its own hand-kept files.[^s6] The launcher edits graphics, display, controls and voice settings through this crate.[^s7][^s9]

[^s1]: [Files and rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/src/lib.rs#L1-L21)
[^s2]: [Allowed values, size cap and atomic write](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/src/lib.rs#L31-L93)
[^s3]: [Saving keeps unknown tables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/src/lib.rs#L270-L285)
[^s4]: [The test that copied names still match](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L823-L832)
[^s5]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-settings/Cargo.toml)
[^s6]: [Vox Stream's use of the atomic write](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L185-L195)
[^s7]: [The launcher's settings page backend](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/settings.rs#L1-L9)
[^s8]: [The game's controls file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/input/bindings.rs#L1-L8)
[^s9]: [The sections the launcher page edits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/settings.rs#L93-L104)

## Related

- supports: [Launcher](../systems/launcher-system.md)
- supports: [Controls and camera](../systems/controls-and-camera.md)
- part-of: [Vox](../project/vox.md)
