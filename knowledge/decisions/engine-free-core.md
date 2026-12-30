---
type: Decision
id: engine-free-core
title: vox-core stays free of Bevy
description: vox-core holds the shared game rules and has no Bevy dependency, so servers, the desktop client and the browser run the same code. Drawing lives in vox-world.
tags:
  - architecture
  - vox-core
  - bevy
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/core-without-bevy.md
    title: "Old note: context and consequences"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/Cargo.toml#L1-L23"
    title: The dependencies
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L1-L50"
    title: What the crate holds
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Rules go in vox-core, rendering in vox-world
  - id: s5
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci
    title: The CI scripts
links:
  - rel: relates-to
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shared-code-builds-for-wasm
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: rust
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: built
---

# Decision

`vox-core` holds the rules every part of Vox shares, with no engine in them: blocks and edits, raycasts, walking, the wire format, sign-in tokens and more.[^s3] Rules go in `vox-core` and rendering goes in `vox-world`.[^s4]

# Why

The same rules must give the same answer on the server, in the desktop client and in the browser.[^s1] The client predicts its own edits with the server's rules. Servers also build without an engine, and unit tests run fast.[^s1]

The cost is a line between simulation and drawing that has to be kept.[^s1]

# Today

The crate's dependencies are `serde`, `serde_json`, `postcard`, `ed25519-dalek`, `base64`, `blake3` and `vox-art`, which depends on nothing of ours. None of them is Bevy.[^s2][^s4] The crate description says "No Bevy, so the app, the server and (later) pocket worlds all run the same code."[^s2] The older note listed only four dependencies.[^s1]

Of the shared crates, only `vox-world` depends on Bevy.[^s4] A search of the CI scripts found no check that enforces this rule.[^s5]

See [vox-core](../crates/vox-core.md) and [vox-world](../crates/vox-world.md).[^s3]

[^s1]: [Old note: context and consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/core-without-bevy.md)
[^s2]: [The dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/Cargo.toml#L1-L23)
[^s3]: [What the crate holds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L1-L50)
[^s4]: [Rules go in vox-core, rendering in vox-world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s5]: [The CI scripts](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/ci)

## Related

- relates-to: [vox-core](../crates/vox-core.md)
- relates-to: [vox-world](../crates/vox-world.md)
- relates-to: [Bevy 0.20.1](../technologies/bevy.md)
- relates-to: [Shared code must work on wasm32](../constraints/shared-code-builds-for-wasm.md)
- uses: [Rust and the Cargo workspace](../technologies/rust.md)
