---
type: Organization
id: machine-ink
title: Machine Ink
description: Machine Ink is the studio name the game shows and the GitHub organization that holds Vox. The repository says little else about it, and has no licence file.
tags:
  - organization
  - studio
  - owner
  - publisher
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/studio-intro.md#L1-L6"
    title: The studio name in the game's intro
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu/scenes.rs#L314"
    title: The title screen's line
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0009-vox-directory.md#L3-L27"
    title: Machine Ink's other apps and staff
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/SECURITY.md
    title: Security policy of the machineink organization
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json
    title: The launcher's publisher field
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/README.md#L73-L79"
    title: The repository's address
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml
    title: Workspace manifest, which names no licence
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/intro/mod.rs#L1-L7"
    title: The game plays the intro at start
links:
  - rel: relates-to
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: product-family
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0009-vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What the repository says

Machine Ink is the studio name. The desktop game shows it in a short intro at start, and the title screen reads "Machine Ink · vox.fail".[^s1][^s2][^s8]

It also appears as:

- the GitHub organization `machineink`, which holds the repository (`machineink/vox`) and whose security policy covers its public projects;[^s4][^s6]
- in ADR 0009 (proposed), as the maker of other apps that need the same sign-in as Vox, and as the staff who may issue alpha codes without limit.[^s3]

The launcher's publisher field says `vox.fail`, not Machine Ink.[^s5]

## Not stated

- The repository does not give a legal entity, an address or who makes up the studio.
- I found no licence file, and the workspace manifest names no licence.[^s7] What others may do with the code is for the owner to say.
- `SECURITY.md` asks some reporters to write to "the Honeycomb security team", which looks like text carried over from another project's template. Only the owner can confirm the contact.[^s4]

"The owner" in decisions and design documents is the person who decides for the project. See [Decisions waiting for the owner](../status/owner-decisions-waiting.md).

[^s1]: [The studio name in the game's intro](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/studio-intro.md#L1-L6)
[^s2]: [The title screen's line](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu/scenes.rs#L314)
[^s3]: [Machine Ink's other apps and staff](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0009-vox-directory.md#L3-L27)
[^s4]: [Security policy of the machineink organization](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/SECURITY.md)
[^s5]: [The launcher's publisher field](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json)
[^s6]: [The repository's address](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/README.md#L73-L79)
[^s7]: [Workspace manifest, which names no licence](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml)
[^s8]: [The game plays the intro at start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/intro/mod.rs#L1-L7)

## Related

- relates-to: [Vox](vox.md)
- relates-to: [The product family](product-family.md)
- relates-to: [ADR 0009: vox.directory, built on vox-directory](../decisions/adr-0009-vox-directory.md)
