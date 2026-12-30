---
type: Decision
id: crates-bins-apps-layout
title: Libraries in crates, programs in bins, web apps in apps
description: Rust libraries live in crates/, Rust programs in bins/ and Bun web apps in apps/, under a virtual Cargo workspace with shared dependency versions. Done on 2026-11-26.
tags:
  - repository
  - layout
  - rust
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/repo-structure.md#L1-L33"
    title: The problem and status
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/repo-structure.md#L30-L53"
    title: The six principles
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L8"
    title: The workspace
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/package.json
    title: The Bun workspace
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/repo-structure.md#L97-L109"
    title: Crate and Bun workspace rules
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: The rule in force
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/restructure-into-crates-bins-apps.md
    title: Old note
links:
  - rel: relates-to
    to: repository-layout
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: rust
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bun-and-web-stack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: modularization-rules
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Three kinds of code get three folders: libraries in `crates/`, programs in `bins/`, Bun and TypeScript web apps in `apps/`. The root is a virtual workspace, so `cargo build` builds everything and shared versions are declared once in `[workspace.dependencies]`.[^s2]

A crate is split off only when two programs share it, it must build without Bevy, or it must build for wasm. Inside a crate, use module folders, one Bevy plugin to a folder. `assets/` and `data/` stay at the root. Files move with `git mv`, one buildable step at a time.[^s2]

# Why

The root had been both the workspace and the stream app, so a bare `cargo build` built only that app. Folders gave no hint which were libraries, programs or data.[^s1]

# Today

- Done, in a series of restructure commits now on main.[^s1][^s7] `Cargo.toml` takes `bins/*` and `crates/*` as members.[^s3]
- `package.json` takes `apps/*`.[^s4] Neither tool looks inside the other's folders.[^s5]
- One program is outside the root workspace: `bins/vox-launcher`, a Tauri app with its own.[^s3]
- The rule still stands for new code.[^s6]

The design's text is partly history: the `avatar-voice` crate it planned was later folded into `vox-voice`.[^s1]

See [the repository layout](../project/repository-layout.md).[^s6]

[^s1]: [The problem and status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/repo-structure.md#L1-L33)
[^s2]: [The six principles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/repo-structure.md#L30-L53)
[^s3]: [The workspace](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L8)
[^s4]: [The Bun workspace](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/package.json)
[^s5]: [Crate and Bun workspace rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/repo-structure.md#L97-L109)
[^s6]: [The rule in force](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s7]: [Old note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/restructure-into-crates-bins-apps.md)

## Related

- relates-to: [Repository layout](../project/repository-layout.md)
- relates-to: [Rust and the Cargo workspace](../technologies/rust.md)
- relates-to: [Bun and the web stack](../technologies/bun-and-web-stack.md)
- relates-to: [Modularization rules](modularization-rules.md)
