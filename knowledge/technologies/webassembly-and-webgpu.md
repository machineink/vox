---
type: Technology
id: webassembly-and-webgpu
title: WebAssembly and WebGPU
description: The game client also builds to WebAssembly and draws with WebGPU only; no threads in shared code, and frame rates were measured on one desktop GPU.
tags:
  - technology
  - wasm
  - webgpu
  - browser
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh
    title: The browser build
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L77-L83"
    title: The wasm-release profile
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L60-L67"
    title: wasm32 dependencies
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/game/wasm.ts#L134-L177"
    title: WebGPU check and live-view conditions
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L164-L212"
    title: Serving the compressed client
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L176-L178"
    title: Rules for code shared with wasm32
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/jobs.rs#L19-L50"
    title: Jobs run in place in the browser
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/browser-measurements-2026-12-01.md
    title: Browser measurements
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L16"
    title: Native and wasm determinism check
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L485-L486"
    title: Meshing runs as these jobs
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/webassembly-webgpu.md#L14-L16"
    title: The older note on size and software rendering
links:
  - rel: relates-to
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: shared-code-builds-for-wasm
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: rust
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-generation-must-match-everywhere
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-client` compiles to `wasm32-unknown-unknown` and runs in the browser, drawing through WebGPU with Bevy's `webgpu` feature.[^s1][^s3]

# Building it

`tools/dev/build_web.sh` builds the library with the `wasm-release` profile and `getrandom_backend="wasm_js"`, runs `wasm-bindgen` (its CLI version must match the crate), runs `wasm-opt` if present, and writes gzip and brotli copies into `apps/site/public/pkg`.[^s1][^s2] The `.wasm` is bigger than a Worker's file limit, so the edge Worker serves only the compressed copies.[^s5]

# Limits

- WebGPU only. The site checks for an adapter first and tells the player what to do when there is none.[^s4]
- No threads, blocking I/O or `std::time` clocks in code shared with `vox-world` or `vox-core`. `usize` is 32 bits and release arithmetic wraps.[^s6]
- Meshing jobs run in place on the main thread.[^s7][^s10]
- The front page's live view is skipped on narrow screens, with data saver or with reduced motion.[^s4]

# Measured

On 2026-12-01, Chrome 158 on Linux with a Radeon 890M, local servers: about 60 fps in the sea, yard and islands, and 51.5 fps in the void. Wasm memory allocated was 96 to 162 MB, but 402 MB in the void (837 MB with the desktop detail profile). The download was 55.59 MB uncompressed. Weak GPUs, phones, a real network and other browsers were not measured.[^s8]

# Determinism

A browser client must generate the same ground as the server. `tools/dev/wasm_golden.sh` compares seven planet generator hashes between native and wasm (it needs node).[^s9]

Older notes gave about 50 MB and tests only on a software renderer. The 2026-12-01 run used a real GPU.[^s8][^s11]

[^s1]: [The browser build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh)
[^s2]: [The wasm-release profile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L77-L83)
[^s3]: [wasm32 dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L60-L67)
[^s4]: [WebGPU check and live-view conditions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/game/wasm.ts#L134-L177)
[^s5]: [Serving the compressed client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L164-L212)
[^s6]: [Rules for code shared with wasm32](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L176-L178)
[^s7]: [Jobs run in place in the browser](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/jobs.rs#L19-L50)
[^s8]: [Browser measurements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/browser-measurements-2026-12-01.md)
[^s9]: [Native and wasm determinism check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L16)
[^s10]: [Meshing runs as these jobs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L485-L486)
[^s11]: [The older note on size and software rendering](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/webassembly-webgpu.md#L14-L16)

## Related

- relates-to: [Bevy 0.20.1](bevy.md)
- supports: [Shared code must work on wasm32](../constraints/shared-code-builds-for-wasm.md)
- depends-on: [Rust and the Cargo workspace](rust.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- relates-to: [Generated ground must be identical on every machine](../risks/risk-generation-must-match-everywhere.md)
