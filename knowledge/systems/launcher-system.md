---
type: System
id: launcher-system
title: Launcher
description: "The Tauri launcher as built: a rail of two games, installations, shared settings, sign-in by browser or phone code, signed updates, a Steam mode and a SteamOS AppImage."
tags:
  - launcher
  - updates
  - steam
  - client
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/launcher.md
    title: Player help for the launcher
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L1-L75"
    title: Design and layout
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1-L9"
    title: The Tauri shell
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/steam_mode.rs#L1-L15"
    title: Steam mode
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/profiles.rs#L1-L9"
    title: Installations on disk
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L1-L13"
    title: Sign-in and keychain
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L353-L410"
    title: As built differences and known gaps
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L8"
    title: The launcher is outside the workspace
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L12-L30"
    title: Steam depot layout
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L105-L108"
    title: WebView2 and the Windows depot
links:
  - rel: part-of
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: launcher-is-the-front-door
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0007-launcher-updates-and-links
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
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
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launcher-page
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it does

The launcher installs, updates and starts Vox and Vox Stream, signs you in and holds the settings.[^s1]

| place | what is there |
| --- | --- |
| Rail | Vox, Vox Stream, Friends, Character, Diagnostics, Settings, your account |
| Vox page | Play, installation and detail pickers, patch notes, installations and collections |
| Settings | graphics, controls, voice, stream and OBS, account and privacy, launcher updates |

[^s1][^s7] An installation is a name, a channel (stable or beta), a world, a game folder and resource packs. Graphics, controls and voice are shared across installations.[^s1][^s5]

# Updates and trust

Downloads come from `/dl/` with an index signed by a release key built into the launcher.[^s2] The launcher updates itself and waits until no game is running. If vox.fail cannot be reached, it starts an installed version whose record is unchanged.[^s1] The page can call only the launcher's own commands, and all network access is in Rust.[^s3][^s2] The crate is its own Cargo workspace.[^s8]

# Sign-in

Sign-in is in the browser, or with a phone by a code at `vox.fail/pair`. The credential goes in the system keychain, or in a private file on Linux without one.[^s1][^s6]

# Steam and SteamOS

A `steam.json` beside the program turns on Steam mode: it starts `game/` or `stream/` from the depot, downloads no game or stream version and does not update itself.[^s4][^s9] On SteamOS outside Steam, an AppImage installs itself into the home folder.[^s1]

# Not done

- Steam sign-in is behind a `steam` feature that the release build does not turn on.[^s7]
- The Steam Deck checks (Game Mode, on-screen keyboard, overlay, the stream under the Steam runtime) have not been run.[^s7][^s1]
- Steam's own rich presence cannot be switched on from the launcher.[^s7]
- The Windows installer has no Windows certificate.[^s1]
- The Steam depot ships the bare Windows launcher, which needs Microsoft's WebView2 runtime on the machine. Adding WebView2 as a Steam redistributable is not done.[^s10][^s7]
- A player with old Block Avatar settings starts from defaults outside Steam.[^s7]

Whether a Steam build is live was not checked. The depot jobs run only when the repository sets a Steam app id.[^s9]

[^s1]: [Player help for the launcher](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/launcher.md)
[^s2]: [Design and layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L1-L75)
[^s3]: [The Tauri shell](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1-L9)
[^s4]: [Steam mode](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/steam_mode.rs#L1-L15)
[^s5]: [Installations on disk](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/profiles.rs#L1-L9)
[^s6]: [Sign-in and keychain](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L1-L13)
[^s7]: [As built differences and known gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L353-L410)
[^s8]: [The launcher is outside the workspace](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L8)
[^s9]: [Steam depot layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L12-L30)
[^s10]: [WebView2 and the Windows depot](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L105-L108)

## Related

- part-of: [vox-launcher](../programs/vox-launcher.md)
- implements: [The launcher is the one front door](../decisions/launcher-is-the-front-door.md)
- implements: [ADR 0007: The launcher's release key and vox://](../decisions/adr-0007-launcher-updates-and-links.md)
- uses: [Tauri](../technologies/tauri.md)
- uses: [Launcher download index](../formats/download-index.md)
- relates-to: [Launcher downloads (/dl/)](../services/download-channel.md)
- relates-to: [Launcher page (apps/launcher)](../apps/launcher-page.md)
