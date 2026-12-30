---
type: Decision
id: launcher-is-the-front-door
title: The launcher is the one front door
description: "The launcher is the one front door for Vox and Vox Stream, for Steam players too: it installs, updates and starts both, with one Settings page and presence off by default."
tags:
  - launcher
  - steam
  - settings
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L1-L44"
    title: The change and the owner's ten decisions, 2026-12-06
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L74-L99"
    title: Why and how the launcher runs on Steam
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L196-L219"
    title: Shared settings and installations
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L333-L409"
    title: As built and known gaps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L77-L95"
    title: The depot's layout
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L443-L446"
    title: The site's download buttons
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/Character.tsx#L1-L6"
    title: The launcher saves the character
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.4.md
    title: Reports and Diagnostics move to the launcher
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L28-L29"
    title: Vox Avatar renamed Vox Stream
links:
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0007-launcher-updates-and-links
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: tauri
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The owner decided on 2026-12-06 that the launcher is the one front door for everything Vox ships, Vox and Vox Stream (earlier called Vox Avatar).[^s1][^s9]

- Everyone uses it, Steam players included.
- One set of settings covers everything. An installation keeps only its channel, start world and packs.
- It installs and updates Vox Stream from a signed index of its own.
- Steam has one app, with Vox Stream as a tool inside it.
- Presence is off until the player turns it on.
- The launcher must run on Steam on every platform. There is no fallback that skips it.[^s1]
- No release tag without the owner.[^s1]

# Why

The owner's answers are recorded, not the reasons.[^s1] One limit comes from Steam: an app must download what it needs to start through Steam. So the depot carries the client, and in Steam mode the launcher downloads no game version and does not update itself.[^s2]

# Alternatives

A Steam fallback that starts the client without the launcher was ruled out.[^s2][^s1]

# Today

- Each depot holds the launcher, `game/` and `steam.json`, and on Windows and Linux `stream/`.[^s5]
- Graphics settings moved from launcher profiles into `settings.toml`. An installation with its own game folder has its own settings.[^s3]
- The site's download buttons offer the launcher's installers.[^s6]
- The character can be made and changed in the launcher.[^s7] The design's "As built" also still says it is only edited on vox.fail, which is out of date.[^s4][^s7]
- Crash and performance reports are sent from its Diagnostics page.[^s8]
- Steam ticket sign-in is behind a feature that is not shipped, so Steam players sign in through the browser.[^s4]
- Not checked: the owner's Steam Deck tests (overlay, Game Mode, on-screen keyboard).[^s4]

See [the launcher](../systems/launcher-system.md).[^s1]

[^s1]: [The change and the owner's ten decisions, 2026-12-06](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L1-L44)
[^s2]: [Why and how the launcher runs on Steam](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L74-L99)
[^s3]: [Shared settings and installations](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L196-L219)
[^s4]: [As built and known gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher-v2.md#L333-L409)
[^s5]: [The depot's layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L77-L95)
[^s6]: [The site's download buttons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L443-L446)
[^s7]: [The launcher saves the character](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/Character.tsx#L1-L6)
[^s8]: [Reports and Diagnostics move to the launcher](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.4.md)
[^s9]: [Vox Avatar renamed Vox Stream](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L28-L29)

## Related

- relates-to: [Launcher](../systems/launcher-system.md)
- relates-to: [vox-launcher](../programs/vox-launcher.md)
- relates-to: [Launcher downloads (/dl/)](../services/download-channel.md)
- relates-to: [ADR 0007: The launcher's release key and vox://](adr-0007-launcher-updates-and-links.md)
- relates-to: [Tauri](../technologies/tauri.md)
