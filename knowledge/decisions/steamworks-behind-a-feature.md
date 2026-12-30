---
type: Decision
id: steamworks-behind-a-feature
title: Steamworks is an optional feature
description: The Steam SDK is an optional Cargo feature named steam, off by default, in both vox-client and vox-launcher. No shipped build turns it on yet.
tags:
  - steam
  - dependency
  - launcher
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/steamworks-crate-optional-feature.md
    title: "Old note: the decision"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L30-L52"
    title: The dependency and feature
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/steam.rs#L1-L111"
    title: Ticket sign-in, when it runs, and presence
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L21-L27"
    title: The launcher's feature
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L490-L511"
    title: Library to ship, run-time path
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L75-L150"
    title: Release builds pass dlss only
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L143-L146"
    title: CI checks the launcher's feature
links:
  - rel: relates-to
    to: steamworks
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
    to: launcher-is-the-front-door
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

`steamworks` 0.13 is an optional dependency behind the Cargo feature `steam`, off by default. It is not compiled for the browser build. The client also uses `ureq` for the one request that trades a Steam ticket for a launch token.[^s1][^s2][^s3]

# Why

The default build, the browser build and the workspace check then never compile the Steam SDK. Shipping Steam's library also falls under the Steamworks SDK licence.[^s1][^s5]

# Today

- The launcher has the same feature.[^s4]
- The release workflow builds the client with `dlss`, not `steam`.[^s6] The launcher ships without it too, and CI only checks that it compiles.[^s7]
- Without the feature, a Steam sign-in attempt says so and the player starts as a guest.[^s5][^s3]
- With the feature, the client signs in with a Web API ticket when started with `--steam-sign-in` or by Steam, and can show Steam rich presence. Presence is off unless `VOX_STEAM_PRESENCE=on`.[^s3]
- Not done before it can ship: put Steam's API library in the depot, and give the Linux build a run path or wrapper to find it.[^s5]
- A feature build was checked locally with Steam not running. It has not been run against real Steam.[^s1]

[^s1]: [Old note: the decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/steamworks-crate-optional-feature.md)
[^s2]: [The dependency and feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L30-L52)
[^s3]: [Ticket sign-in, when it runs, and presence](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/steam.rs#L1-L111)
[^s4]: [The launcher's feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L21-L27)
[^s5]: [Library to ship, run-time path](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L490-L511)
[^s6]: [Release builds pass dlss only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L75-L150)
[^s7]: [CI checks the launcher's feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L143-L146)

## Related

- relates-to: [Steamworks](../technologies/steamworks.md)
- relates-to: [vox-client](../programs/vox-client.md)
- relates-to: [vox-launcher](../programs/vox-launcher.md)
- relates-to: [The launcher is the one front door](launcher-is-the-front-door.md)
