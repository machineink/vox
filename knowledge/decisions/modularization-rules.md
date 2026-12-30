---
type: Decision
id: modularization-rules
title: Modularization rules
description: "Code layout rules from release 0.5.4: one concern to a file, a 1,200-line CI ceiling that only ratchets down, tests beside modules, verbatim moves, tracing in servers and a pinned toolchain."
tags:
  - engineering
  - modularization
  - lints
  - ci
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/modularization.md#L1-L36"
    title: The status and seven rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/file_budget.sh#L1-L58"
    title: The file-size check
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L78-L88"
    title: CI runs the check and clippy
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L23-L23"
    title: The servers' lint denials
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/rust-toolchain.toml
    title: The pinned toolchain
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/file_budget.txt
    title: The files over the ceiling
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs
    title: The world thread's root file
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/modularization.md#L82-L101"
    title: The client split and what is left
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/modularization-rules.md
    title: Old note
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L28-L28"
    title: vox-host's lint denials
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L33-L33"
    title: vox-directory's lint denials
links:
  - rel: relates-to
    to: rust
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: test-and-check-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: crates-bins-apps-layout
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

1. A file holds one concern, about 800 lines at most; a function about 150. CI fails a non-test Rust file over 1,200 lines. Files already over are listed with their size and may only shrink.[^s1][^s2]
2. Tests sit beside the module once they pass about 150 lines.[^s1]
3. A move changes only where code lives and the visibility it needs. Behaviour changes go in other commits.[^s1]
4. New code goes in the module of its concern. `world.rs` and `client/mod.rs` get no net growth.[^s1]
5. Servers log through `tracing`; `vox-server`, `vox-host` and `vox-directory` deny `unwrap`, `println!` and `eprintln!` outside tests.[^s1]
6. Workspace lints apply to every member, and new clippy warnings on a pull request's lines fail CI.[^s1]
7. The toolchain is pinned to the Dockerfile's Rust version.[^s1]

# Why

The audit of 2026-12-05 found a world server file of about 13,000 lines and bare prints throughout the three servers.[^s1]

# Today

- The check and clippy run in CI. The check skips test files and `bins/vox-launcher`.[^s2][^s3]
- The deny attribute is at the server crates' roots.[^s4][^s10][^s11]
- Rust is pinned to 1.100.[^s5]
- The list of oversized files has shrunk from 36 but is not empty. `client/mod.rs` is still on it.[^s1][^s6]
- `world.rs` was cut from 17,731 lines to 446. At 0.9.3 it is about 600, so rule 4 has not held exactly.[^s1][^s7]
- The client's connection rules moved into a clock-free state machine, `client/session.rs`.[^s8][^s9]

[^s1]: [The status and seven rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/modularization.md#L1-L36)
[^s2]: [The file-size check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/file_budget.sh#L1-L58)
[^s3]: [CI runs the check and clippy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L78-L88)
[^s4]: [The servers' lint denials](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L23-L23)
[^s5]: [The pinned toolchain](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/rust-toolchain.toml)
[^s6]: [The files over the ceiling](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci/file_budget.txt)
[^s7]: [The world thread's root file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs)
[^s8]: [The client split and what is left](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/modularization.md#L82-L101)
[^s9]: [Old note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/modularization-rules.md)
[^s10]: [vox-host's lint denials](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L28-L28)
[^s11]: [vox-directory's lint denials](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L33-L33)

## Related

- relates-to: [Rust and the Cargo workspace](../technologies/rust.md)
- relates-to: [Test and check a change](../playbooks/test-and-check-changes.md)
- relates-to: [GitHub Actions](../technologies/github-actions.md)
- relates-to: [vox-server](../programs/vox-server.md)
- relates-to: [Libraries in crates, programs in bins, web apps in apps](crates-bins-apps-layout.md)
