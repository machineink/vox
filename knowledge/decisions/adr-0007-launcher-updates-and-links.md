---
type: Decision
id: adr-0007-launcher-updates-and-links
title: "ADR 0007: The launcher's release key and vox://"
description: "ADR 0007, accepted and built: an Ed25519 release key signs the launcher's download index, and only the launcher owns vox://, taking sign-in links with a state it issued."
tags:
  - decision
  - adr
  - launcher
  - release
  - signing
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md#L1-L21"
    title: ADR 0007, context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md#L23-L43"
    title: ADR 0007, decision and alternatives
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md#L45-L52"
    title: ADR 0007, consequences
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L100-L128"
    title: Signature check before parsing
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L655-L713"
    title: The job that signs and publishes the index
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L174-L183"
    title: Deep link with a matching state
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L50-L60"
    title: The vox scheme and updater endpoint
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/game.rs#L85-L100"
    title: Passing the launch code to the client
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L253-L262"
    title: Which builds register vox://
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/launch.rs#L1-L45"
    title: The client still parses the link
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/desktop-launcher.md#L28-L32"
    title: "Old note: the owner's approval of offline start"
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L194-L202"
    title: Offline start rules
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L704-L717"
    title: Only a network failure starts offline
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/selfinstall.rs#L156-L173"
    title: The AppImage's install registers vox://
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L475-L478"
    title: Who registers the scheme on Windows and Linux
links:
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-links
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: signed-release-downloads
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Dated 2026-12-01, accepted.[^s1]

1. An **Ed25519 release key** signs the launcher's download index, `/dl/index.json`. Its public key is built into the launcher. The index pins each platform's manifest by SHA-256, and each manifest pins its files. The private key is a CI secret. Cosign signatures and attestations stay for people checking by hand.[^s2]
2. **The launcher owns `vox://`.** It is the only app that declares the scheme. It accepts a sign-in link only with a `state` it issued and is waiting on.[^s2]

# Why

The launcher installs and updates the client with no person checking, so it needs its own way to trust a download. Checking Sigstore signatures inside an app is a large dependency. Before this, any installed app could claim `vox://login`, and on macOS the client never received it.[^s1]

# Alternatives

Rejected: verifying cosign bundles in the launcher (heavy, needs a trust root and the network), and leaving `vox://` with the client, which had no state to check a link against.[^s2]

# Today

Built.

- The index is parsed only after its signature verifies.[^s4] A separate publishing job holds the `VOX_RELEASE_KEY` secret.[^s5]
- The launcher declares the `vox` scheme.[^s7] A link must be `vox://login/cb` with the expected state.[^s6]
- The launch code goes to the client in `VOX_TOKEN` with `VOX_TOKEN_NOSAVE=1`.[^s8]
- The client still accepts a `vox://login` link given on its command line.[^s10]
- Offline start (owner approved, 2026-12-10): only a network failure (no connection, a timeout, a 5xx answer) lets the launcher start a version without the index, never a refused signature, an index older than one seen or a 404. The version must still be installed, and its kept manifest must match the pin saved at install.[^s11][^s12][^s13]
- On Linux the `.deb` registers `vox://` when it is installed. An AppImage registers it, for that user only, when the player presses **Install on this computer**; one that is only run does not. `launcher.md` still says an AppImage never does.[^s14][^s15][^s9]
- The loopback listener is the main sign-in route and needs no registration.[^s9]

Costs to remember: this is a long-lived key. Rotating it needs a launcher update that carries the next public key, and losing it means shipping a new launcher through the OS installer path. Self-update uses Tauri's own minisign key, a second secret.[^s3]

[^s1]: [ADR 0007, context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md#L1-L21)
[^s2]: [ADR 0007, decision and alternatives](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md#L23-L43)
[^s3]: [ADR 0007, consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md#L45-L52)
[^s4]: [Signature check before parsing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L100-L128)
[^s5]: [The job that signs and publishes the index](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L655-L713)
[^s6]: [Deep link with a matching state](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L174-L183)
[^s7]: [The vox scheme and updater endpoint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L50-L60)
[^s8]: [Passing the launch code to the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/game.rs#L85-L100)
[^s9]: [Which builds register vox://](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L253-L262)
[^s10]: [The client still parses the link](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/launch.rs#L1-L45)
[^s11]: [Old note: the owner's approval of offline start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/desktop-launcher.md#L28-L32)
[^s12]: [Offline start rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L194-L202)
[^s13]: [Only a network failure starts offline](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L704-L717)
[^s14]: [The AppImage's install registers vox://](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/selfinstall.rs#L156-L173)
[^s15]: [Who registers the scheme on Windows and Linux](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L475-L478)

## Related

- relates-to: [Launcher](../systems/launcher-system.md)
- relates-to: [vox:// links](../protocols/vox-links.md)
- relates-to: [Launcher downloads (/dl/)](../services/download-channel.md)
- relates-to: [Release downloads are packed reproducibly and signed](signed-release-downloads.md)
