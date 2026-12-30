---
type: Constraint
id: shared-code-builds-for-wasm
title: Shared code must work on wasm32
description: "Code shared with vox-world or vox-core also runs in the browser: no threads, blocking I/O or std::time clocks, and no unchecked arithmetic on untrusted sizes."
tags:
  - constraints
  - wasm
  - browser
  - engineering
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L176-L178"
    title: The engineering rule
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L69-L70"
    title: CI type checks the browser client
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L34-L46"
    title: Native-only and browser-only dependencies
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L80"
    title: Bevy's portable clock
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/mod.rs#L16-L18"
    title: A native-only module
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L6-L7"
    title: A value passed in because wasm32 lacks it
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh
    title: Builds the browser client
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/Cargo.toml#L5"
    title: What vox-link is
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/device.rs#L1-L2"
    title: The voice device thread
links:
  - rel: relates-to
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: webassembly-and-webgpu
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: network-input-is-untrusted
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The rule

The client also compiles to wasm32. In code shared with `vox-world` or `vox-core`, do not use threads, blocking I/O, `std::time` clocks, or unchecked arithmetic on untrusted sizes.[^s1]

# Why

The browser lacks what these need, and `usize` is 32 bits there. Release builds on wasm32 wrap on overflow.[^s1]

# Patterns in the code

- Native-only and browser-only dependencies sit in `target.'cfg(...)'` tables. `vox-link` (a WebSocket kept open on its own thread), the HTTP client and `cpal` are native only.[^s3][^s8]
- Native-only modules, such as the voice device thread, are behind `#[cfg(not(target_arch = "wasm32"))]`.[^s5][^s9]
- For time, the world client uses `bevy::platform::time::Instant`.[^s4]
- A value the browser cannot supply can be passed in: the log scrubber takes the temp folder as an argument.[^s6]

# How to check

```
cargo check -p vox-client --target wasm32-unknown-unknown --locked
```

CI runs this on the browser client, which covers what it depends on.[^s2] It is a type check. It cannot show that a call which compiles will also work when run in a browser, so follow the rule when writing the code.[^s1][^s2] `tools/dev/build_web.sh` builds the real browser client.[^s7]

[^s1]: [The engineering rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L176-L178)
[^s2]: [CI type checks the browser client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L69-L70)
[^s3]: [Native-only and browser-only dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L34-L46)
[^s4]: [Bevy's portable clock](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L80)
[^s5]: [A native-only module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/mod.rs#L16-L18)
[^s6]: [A value passed in because wasm32 lacks it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L6-L7)
[^s7]: [Builds the browser client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh)
[^s8]: [What vox-link is](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/Cargo.toml#L5)
[^s9]: [The voice device thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/device.rs#L1-L2)

## Related

- governs: [vox-core](../crates/vox-core.md)
- governs: [vox-world](../crates/vox-world.md)
- governs: [vox-client](../programs/vox-client.md)
- governs: [WebAssembly and WebGPU](../technologies/webassembly-and-webgpu.md)
- relates-to: [Everything from the network is untrusted](network-input-is-untrusted.md)
