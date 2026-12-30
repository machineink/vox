---
type: Program
id: vox-launcher
title: vox-launcher
description: "The Tauri desktop launcher: installs, checks and starts the game and Vox Stream, updates itself, signs the player in and sends reports."
tags:
  - launcher
  - desktop
  - tauri
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1-L12"
    title: Shell and modules
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml
    title: Own workspace, features, dependencies
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json
    title: Window, policy, bundles, updater
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L1-L18"
    title: Sign-in
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L1-L7"
    title: Downloads
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/game.rs#L1-L8"
    title: Starting the game
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/steam_mode.rs#L1-L11"
    title: Steam mode
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/selfinstall.rs#L1-L7"
    title: SteamOS install
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/README.md#L47-L51"
    title: Commands and release key
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/prefs.rs#L1-L12"
    title: Automatic reports
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L342-L381"
    title: Releasing the launcher
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/credfile.rs#L1-L14"
    title: The credential file on Linux
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account/pair.rs#L1-L6"
    title: Phone-code sign-in
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L70-L73"
    title: The placeholder key turns updates off
links:
  - rel: depends-on
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: steamworks
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: vox-dist
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-core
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
    to: tauri
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: download-index
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: launcher-page
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

`vox-launcher` installs, checks and starts the desktop client, and updates itself. It is a Tauri shell; its page is [apps/launcher](../apps/launcher-page.md). It has its own Cargo workspace, so Tauri's dependencies stay out of the game's.[^s1][^s2] It depends on `vox-dist`, `vox-core`, `vox-format`, `vox-settings` and `vox-support`.[^s2]

# Parts

| Module | Job |
| --- | --- |
| `dl` | the signed index, manifests and files[^s5] |
| `game` | run one game at a time as a child process, never through a shell, and keep its output[^s6] |
| `account` | browser or phone-code sign-in; device credential in the OS keychain, or on Linux without a reachable keyring in a file only the player can read[^s4][^s12][^s13] |
| `profiles`, `settings`, `packs` | how the game starts, its settings files, resource packs[^s1] |
| `stream_settings` | Vox Stream's settings file[^s1] |
| `selfinstall` | install the AppImage in the home folder, for SteamOS[^s8] |
| `steam_mode` | run as Steam's launch entry when a `steam.json` is beside it: no downloads or self-update; Steam ticket sign-in needs the `steam` feature (off by default)[^s7][^s2] |

# Rules

- The page reaches no network. It can call only the listed commands; plugins and downloads run in Rust.[^s1]
- A release build trusts only the release key built into it and downloads only from `https://vox.fail`.[^s9]
- Credentials and launch tokens are never logged.[^s4]
- Error reports are sent without asking only if the player turns that on; the default is off.[^s10]

# Shipping

It releases on its own `launcher-v*` tag, as an NSIS installer, a macOS disk image, an AppImage and a deb. It checks `https://vox.fail/dl/launcher/latest.json` for updates, signed with Tauri's own key.[^s3][^s11] The key in `tauri.conf.json` is a placeholder that the release workflow replaces; with the placeholder, updates are off.[^s3][^s11][^s14] Windows builds are not Authenticode signed.[^s11]

[^s1]: [Shell and modules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1-L12)
[^s2]: [Own workspace, features, dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml)
[^s3]: [Window, policy, bundles, updater](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json)
[^s4]: [Sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L1-L18)
[^s5]: [Downloads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L1-L7)
[^s6]: [Starting the game](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/game.rs#L1-L8)
[^s7]: [Steam mode](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/steam_mode.rs#L1-L11)
[^s8]: [SteamOS install](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/selfinstall.rs#L1-L7)
[^s9]: [Commands and release key](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/README.md#L47-L51)
[^s10]: [Automatic reports](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/prefs.rs#L1-L12)
[^s11]: [Releasing the launcher](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L342-L381)
[^s12]: [The credential file on Linux](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/credfile.rs#L1-L14)
[^s13]: [Phone-code sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account/pair.rs#L1-L6)
[^s14]: [The placeholder key turns updates off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L70-L73)

## Related

- depends-on: [vox-format](../crates/vox-format.md)
- uses: [Steamworks](../technologies/steamworks.md)
- depends-on: [vox-dist](../crates/vox-dist.md)
- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-settings](../crates/vox-settings.md)
- depends-on: [vox-support](../crates/vox-support.md)
- uses: [Tauri](../technologies/tauri.md)
- uses: [Launcher download index](../formats/download-index.md)
- relates-to: [Launcher page (apps/launcher)](../apps/launcher-page.md)
- relates-to: [Launcher](../systems/launcher-system.md)
