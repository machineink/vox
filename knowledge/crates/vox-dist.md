---
type: Crate
id: vox-dist
title: vox-dist
description: "The launcher's download rules with no engine and no network: the signed version index, per-platform manifests, pack.json checks, the object store and atomic installs."
tags:
  - crate
  - launcher
  - downloads
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L1-L54"
    title: Module list and limits
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/Cargo.toml
    title: Dependencies
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L100-L138"
    title: Signature check before parsing
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/pack.rs#L1-L38"
    title: pack.json rules
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L1-L16"
    title: Look parts and GLB checks
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/bin/vox-dist.rs#L1-L6"
    title: The CI command
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/store.rs#L1-L7"
    title: Object store
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/install.rs#L1-L10"
    title: Atomic install
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Who uses it
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L29-L31"
    title: A dev-dependency only
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/bin/vox-dist.rs#L56-L158"
    title: Which commands read the seed
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L15-L15"
    title: The directory depends on it
links:
  - rel: supports
    to: download-index
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-dist` checks everything the launcher downloads before it trusts it. The parsing takes bytes and returns checked values. It does no network work; the launcher does that. It depends on no other Vox crate.[^s1][^s2]

| Module | Holds |
| --- | --- |
| `index` | The signed list of versions and channels |
| `manifest` | One platform's file list, pinned by the index |
| `path` | Which relative paths may be unpacked |
| `pack` | `pack.json` rules for player and world packs, and the check of an unpacked folder |
| `look` | Caps on a pack's look files: GLBs, wardrobe, characters, emotes |
| `store`, `install` | Files kept by SHA-256, and a version unpacked into place in one step |

[^s1][^s4][^s5][^s7][^s8]

## Rules

- The Ed25519 signature is checked over the exact bytes of the index before any JSON is read.[^s3]
- Every size limit is checked before the bytes are parsed. For example the index is at most 1 MiB, a manifest 4 MiB and 20,000 files, one file 1 GiB and one version 4 GiB.[^s1]
- `store` and `install` write only under the folder they are given.[^s1]
- A version counts as installed only when its folder and its `.ok` file are both there.[^s8]

The crate also builds the `vox-dist` command that CI uses to make the release key, sign files and build and check the index. `keygen` prints the new secret seed once. `public` and `sign` read the seed from `VOX_RELEASE_KEY` and do not print it. `verify` and `index` do not need it.[^s6][^s11]

## Who uses it

The launcher, [vox-format](vox-format.md) (for content pack zips), [vox-world](vox-world.md), the client, the server and the directory. The host uses it only in tests.[^s9][^s10][^s12]

The formats are described in [the download index](../formats/download-index.md) and [content packs](../formats/content-pack-format.md).[^s1][^s4]

[^s1]: [Module list and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L1-L54)
[^s2]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/Cargo.toml)
[^s3]: [Signature check before parsing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L100-L138)
[^s4]: [pack.json rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/pack.rs#L1-L38)
[^s5]: [Look parts and GLB checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L1-L16)
[^s6]: [The CI command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/bin/vox-dist.rs#L1-L6)
[^s7]: [Object store](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/store.rs#L1-L7)
[^s8]: [Atomic install](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/install.rs#L1-L10)
[^s9]: [Who uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s10]: [A dev-dependency only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L29-L31)
[^s11]: [Which commands read the seed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/bin/vox-dist.rs#L56-L158)
[^s12]: [The directory depends on it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L15-L15)

## Related

- supports: [Launcher download index](../formats/download-index.md)
- supports: [Launcher](../systems/launcher-system.md)
- supports: [Content pack](../formats/content-pack-format.md)
- part-of: [Vox](../project/vox.md)
