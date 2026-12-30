---
type: Risk
id: risk-generation-must-match-everywhere
title: Generated ground must be identical on every machine
description: Planet ground is generated, not stored, so every machine must produce the same blocks; the WebAssembly check is manual and ARM64 is not checked, and M2 relies on it more.
tags:
  - planet
  - determinism
  - testing
  - wasm
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/ground.rs#L23-L25"
    title: Ground is decided by integer arithmetic
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/tests.rs#L69-L86"
    title: The pinned golden hashes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L10"
    title: The native against WebAssembly check
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L57-L70"
    title: What CI runs for Rust
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L82-L96"
    title: M2's client-generated ground and its spike
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L65-L66"
    title: Generator versions stay in the client
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L173-L174"
    title: Only changed blocks are stored
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/village_tests.rs#L55-L112"
    title: Generator 5's ground and village pins
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L23-L27"
    title: Home uses generator 5
links:
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: m2-globe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: medium
---

# What could happen

A planet tile stores only the blocks that differ from generation.[^s7] If two machines generate different ground, stored edits sit in the wrong surroundings, a client draws a different world from the server, and two hosts disagree at a shared edge.[^s3][^s7]

# What protects it today

- The ground code uses whole numbers only for heights and biomes.[^s1]
- A test pins seven golden hashes of the generator (continents, map, climate, columns, sky, water, chunks).[^s2] CI runs the workspace tests on Linux x86-64.[^s4]
- `tools/dev/wasm_golden.sh` compares the same seven hashes between native and WebAssembly.[^s3]

# The gap

CI does not run the WebAssembly comparison. It only checks that the browser client compiles.[^s4] I found no check of the hashes on ARM64.[^s4] The WebAssembly script does not compare generator 5's villages, which Home uses; only a native test pins them.[^s3][^s8][^s9]

# Why M2 raises it

[ADR 0024](../decisions/adr-0024-planet-scale.md) and its design are proposed, not built. They would have the client generate ground by default, with the server sending only a version, a hash and edits. A mismatched hash would fall back to sending the zone. Their first step is a spike that checks byte-identical output across x86-64, ARM64 and wasm32.[^s5] Each generator version would ship in the client for good, unless the world is baked.[^s6]

# What would close it

Run `wasm_golden.sh` in CI when `vox-core` changes, and run the golden test on an ARM64 runner.[^s3][^s4] Add generator 5's villages to the WebAssembly comparison.[^s3][^s8]

[^s1]: [Ground is decided by integer arithmetic](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/ground.rs#L23-L25)
[^s2]: [The pinned golden hashes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/tests.rs#L69-L86)
[^s3]: [The native against WebAssembly check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L10)
[^s4]: [What CI runs for Rust](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L57-L70)
[^s5]: [M2's client-generated ground and its spike](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L82-L96)
[^s6]: [Generator versions stay in the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L65-L66)
[^s7]: [Only changed blocks are stored](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L173-L174)
[^s8]: [Generator 5's ground and village pins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/village_tests.rs#L55-L112)
[^s9]: [Home uses generator 5](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L23-L27)

## Related

- threatens: [Planet generator](../systems/planet-generator.md)
- threatens: [M2: the cube-sphere globe](../status/m2-globe.md)
- relates-to: [ADR 0024: Planet scale](../decisions/adr-0024-planet-scale.md)
