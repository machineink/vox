---
type: Technology
id: bevy
title: Bevy 0.20.1
description: Bevy 0.20.1 is the engine for the game, the browser client and Vox Stream; shaders are WESL, shared rules stay engine-free, and upgrades need the owner.
tags:
  - technology
  - bevy
  - rendering
  - ecs
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35"
    title: Bevy version requirement
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.lock#L724-L727"
    title: Locked version
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Which crates depend on Bevy
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L172-L173"
    title: Shader language
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L38-L61"
    title: Trace, Tracy and webgpu features
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/lighting.rs#L729-L757"
    title: Bloom and HDR on overlay cameras
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L118-L146"
    title: Face systems run after animation
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L15-L16"
    title: cpal kept in step with Bevy's audio
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L47-L62"
    title: The 0.20 upgrade
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L1-L45"
    title: Ecosystem crate verdicts
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/bevy-0-20-upgrade.md#L25"
    title: Tonemapping change
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L14-L14"
    title: vox-world depends on Bevy
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L15-L23"
    title: The client depends on vox-world and Bevy
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L8-L10"
    title: Vox Stream depends on Bevy and vox-world
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L302-L303"
    title: The four verdicts on 42 crates
links:
  - rel: derived-from
    to: bevy-0-20-upgrade
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: engine-free-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: stay-on-bevy-0-20-1
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: rust
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Bevy is the game engine. `vox-world` draws worlds with it, and the apps built on it are `vox-client` (desktop and browser) and Vox Stream. The server and the other shared crates do not depend on it: rules go in `vox-core`, drawing goes in `vox-world`.[^s3][^s13][^s14][^s15]

# The rule

Stay on Bevy 0.20.1. The owner approved the move from 0.19.1 on 2026-11-27, and a further upgrade needs the owner again.[^s5][^s10] `Cargo.toml` says `bevy = "0.20.1"`, which is a caret requirement, and the lock file holds exactly 0.20.1. A `cargo update` could take a later 0.20 patch.[^s1][^s2]

# Shaders

Shaders in `assets/shaders/` are WESL (`import` lines, `@if(...)`, `constants::MATERIAL_BIND_GROUP`), as Bevy 0.20 requires. The far-march pass alone is plain WGSL.[^s4]

# Quirks that shaped the code

| Quirk | What the code does |
| --- | --- |
| Bloom needs HDR. 2D overlay cameras on the same target must match, or the window stops updating | Vox Stream adds and removes `Hdr` on both together[^s7] |
| Animation clips overwrite face and jiggle writes | Those systems run in `PostUpdate` after `AnimationSystems`[^s8] |
| `Tonemapping::None` became a full passthrough in 0.20 | The old look is `Tonemapping::Linear`[^s10][^s12] |
| Bevy's audio brings its own backend | `cpal` stays at 0.17 so both share one[^s9] |

The browser build turns on Bevy's `webgpu` feature. The native client turns on `trace` for its performance journal, and Tracy is opt-in.[^s6]

# Ecosystem crates

A 2026-11-26 study gave verdicts (use, copy the pattern, watch, skip) on 42 crates. It adopted none. Its summary still says to stay on 0.19.1; a later section in the same file records the upgrade.[^s11][^s10][^s16]

[^s1]: [Bevy version requirement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35)
[^s2]: [Locked version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.lock#L724-L727)
[^s3]: [Which crates depend on Bevy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s4]: [Shader language](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L172-L173)
[^s5]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s6]: [Trace, Tracy and webgpu features](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L38-L61)
[^s7]: [Bloom and HDR on overlay cameras](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/lighting.rs#L729-L757)
[^s8]: [Face systems run after animation](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L118-L146)
[^s9]: [cpal kept in step with Bevy's audio](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L15-L16)
[^s10]: [The 0.20 upgrade](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L47-L62)
[^s11]: [Ecosystem crate verdicts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L1-L45)
[^s12]: [Tonemapping change](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/bevy-0-20-upgrade.md#L25)
[^s13]: [vox-world depends on Bevy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L14-L14)
[^s14]: [The client depends on vox-world and Bevy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/Cargo.toml#L15-L23)
[^s15]: [Vox Stream depends on Bevy and vox-world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L8-L10)
[^s16]: [The four verdicts on 42 crates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L302-L303)

## Related

- implements: [Upgrade to Bevy 0.20.1, and stay there](../decisions/bevy-0-20-upgrade.md)
- implements: [vox-core stays free of Bevy](../decisions/engine-free-core.md)
- relates-to: [Stay on Bevy 0.20.1](../constraints/stay-on-bevy-0-20-1.md)
- relates-to: [Rust and the Cargo workspace](rust.md)
