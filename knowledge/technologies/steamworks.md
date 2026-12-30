---
type: Technology
id: steamworks
title: Steamworks
description: Steam ticket sign-in sits behind an off-by-default steam feature in the client and launcher; a tagged release also builds Steam depots and can upload them.
tags:
  - technology
  - steam
  - release
  - sign-in
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L30-L52"
    title: Optional steamworks in the client
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/steam.rs#L1-L22"
    title: Ticket sign-in and presence
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L492-L512"
    title: Turning sign-in on
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L514-L523"
    title: Not done
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L58-L91"
    title: Uploads and depot layout
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L25-L58"
    title: When the workflow runs
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L318-L327"
    title: macOS not checked
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L20-L27"
    title: Optional steamworks in the launcher
links:
  - rel: derived-from
    to: steamworks-behind-a-feature
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Sign-in

The `steamworks` 0.13 crate (the Steam SDK) is optional in `vox-client` and the launcher, behind the `steam` feature, off by default. It is not in the browser build.[^s1][^s8] The client gets a ticket for the identity `vox-directory`, posts it to `/api/steam/ticket` and receives a launch token. Rich presence is off unless `VOX_STEAM_PRESENCE=on`.[^s2]

It needs Steam's API library beside the program, and on Linux a way to find it at run time, which is not done.[^s3] Shipped builds do not enable the feature and do not stage the library, so a Steam player signs in through the browser in the launcher.[^s4] The directory needs `VOX_STEAM_PUBLISHER_KEY` and `VOX_STEAM_APP_IDS` to check tickets.[^s4]

# Depots

Each depot holds the launcher at the top, the game in `game/`, and on Windows and Linux Vox Stream in `stream/`.[^s5] `steam.yml` runs on `v*` tags. The launcher build and the upload run only when the repository variable `STEAM_APP_ID` is set.[^s6] A build goes to the `beta` branch; making it live is done by hand.[^s5]

# Not checked

Nothing here was run against the macOS tools or Steam's macOS client.[^s7] Whether the Steam upload is configured on GitHub is not visible from the repository.[^s6]

[^s1]: [Optional steamworks in the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L30-L52)
[^s2]: [Ticket sign-in and presence](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/steam.rs#L1-L22)
[^s3]: [Turning sign-in on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L492-L512)
[^s4]: [Not done](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L514-L523)
[^s5]: [Uploads and depot layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L58-L91)
[^s6]: [When the workflow runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L25-L58)
[^s7]: [macOS not checked](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L318-L327)
[^s8]: [Optional steamworks in the launcher](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L20-L27)

## Related

- implements: [Steamworks is an optional feature](../decisions/steamworks-behind-a-feature.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox-client](../programs/vox-client.md)
- relates-to: [vox-launcher](../programs/vox-launcher.md)
- relates-to: [Release Vox](../playbooks/release-vox.md)
