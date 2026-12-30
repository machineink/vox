---
type: Technology
id: rust
title: Rust and the Cargo workspace
description: Vox is Rust 2024 in one Cargo workspace (bins and crates), toolchain 1.100, with a separate workspace for the launcher and a wasm build profile.
tags:
  - technology
  - rust
  - cargo
  - build
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L61"
    title: Workspace members, lints, shared dependencies
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L63-L83"
    title: Build profiles
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/rust-toolchain.toml
    title: Pinned toolchain
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L1-L23"
    title: The launcher's own workspace and feature
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L48-L58"
    title: Client features
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L17-L49"
    title: Vox Stream features and platform code
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L12-L32"
    title: Rust version and server build in the image
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L98-L102"
    title: Workspace commands
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L36-L40"
    title: The console feature
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L17-L21"
    title: Crates referenced by path
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L23-L27"
    title: The host's console feature
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L33-L41"
    title: The server's console feature
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/rust-workspace.md#L13-L13"
    title: The older note saying no pinned file
links:
  - rel: derived-from
    to: crates-bins-apps-layout
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: modularization-rules
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: repository-layout
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: shared-code-builds-for-wasm
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

All of Vox's programs and libraries are Rust, edition 2024, with one shared version number. The root `Cargo.toml` is a virtual workspace: no package of its own, members `bins/*` (programs) and `crates/*` (libraries), resolver 3. `cargo build` builds everything; `-p <name>` builds one.[^s1][^s8]

Shared dependency versions live once in `[workspace.dependencies]`; members write `name.workspace = true`. Some crates, such as `vox-art`, `vox-dist` and `vox-graph`, are still referenced by path instead.[^s1][^s10]

The launcher (`bins/vox-launcher`) is excluded. It is a Tauri app with its own workspace and its own version, so root commands skip it.[^s1][^s4]

# Toolchain

`rust-toolchain.toml` pins channel 1.100 with clippy, rustfmt and the `wasm32-unknown-unknown` target. The Dockerfile's `RUST_VERSION` is 1.100 too; the file says to bump them together.[^s3][^s7]

# Lints

Members that opt in get `unused_must_use = "deny"`, and clippy `dbg_macro` and `todo` as warnings.[^s1]

# Profiles

| Profile | Settings | Use |
| --- | --- | --- |
| `dev` | opt-level 1, dependencies 3 | Local work; Bevy stays usable |
| `release` | 16 codegen units | Releases |
| `release-sym` | release plus line tables | The Steam client, symbols kept aside |
| `wasm-release` | opt-level `s`, thin LTO, stripped | Browser client |

[^s2]

# Cargo features

| Crate | Feature | Effect |
| --- | --- | --- |
| `vox-client` | `dlss`, `steam`, `tracy`, `system-names` | DLSS upscaler, Steam sign-in, Tracy profiler, system names in traces |
| `vox_stream` | `whisper` | Built-in speech to text |
| `vox-directory`, `vox-host`, `vox-server` | `console` | tokio-console, needs `--cfg tokio_unstable` |

All are off by default.[^s5][^s6][^s9][^s11][^s12] Vox Stream also allows a `winchk` cfg so Windows code can be type-checked on Linux.[^s6]

Older notes said there was no pinned toolchain file. There is one now.[^s3][^s13]

[^s1]: [Workspace members, lints, shared dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L61)
[^s2]: [Build profiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L63-L83)
[^s3]: [Pinned toolchain](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/rust-toolchain.toml)
[^s4]: [The launcher's own workspace and feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L1-L23)
[^s5]: [Client features](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L48-L58)
[^s6]: [Vox Stream features and platform code](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L17-L49)
[^s7]: [Rust version and server build in the image](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L12-L32)
[^s8]: [Workspace commands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L98-L102)
[^s9]: [The console feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L36-L40)
[^s10]: [Crates referenced by path](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L17-L21)
[^s11]: [The host's console feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L23-L27)
[^s12]: [The server's console feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L33-L41)
[^s13]: [The older note saying no pinned file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/rust-workspace.md#L13-L13)

## Related

- implements: [Libraries in crates, programs in bins, web apps in apps](../decisions/crates-bins-apps-layout.md)
- implements: [Modularization rules](../decisions/modularization-rules.md)
- relates-to: [Repository layout](../project/repository-layout.md)
- supports: [Shared code must work on wasm32](../constraints/shared-code-builds-for-wasm.md)
