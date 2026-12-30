---
type: Constraint
id: stay-on-bevy-0-20-1
title: Stay on Bevy 0.20.1
description: The project stays on Bevy 0.20.1. Any upgrade needs the owner's say-so; the move from 0.19.1 was approved on 2026-11-27.
tags:
  - constraints
  - bevy
  - dependencies
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L57-L58"
    title: No further upgrade without the owner
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35"
    title: Bevy version requirement
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.lock#L724-L727"
    title: Locked version
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L61-L70"
    title: CI builds with the lock file
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L47-L62"
    title: The 0.20 upgrade
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/far_march.wgsl#L7-L25"
    title: A hand copy of Bevy's View struct
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L796-L850"
    title: What the shader tests check
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L115-L120"
    title: The march is off by default
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L444-L447"
    title: The march override
links:
  - rel: relates-to
    to: bevy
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
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: references
    to: bevy-0-20-upgrade
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The rule

Stay on Bevy 0.20.1. Do not upgrade without the owner's say-so.[^s1][^s2] The owner approved one move, from 0.19.1 to 0.20.1, on 2026-11-27.[^s1] [The upgrade decision](../decisions/bevy-0-20-upgrade.md) records what it took.[^s6]

# What pins it

- The workspace `Cargo.toml` says `bevy = "0.20.1"`. In Cargo that is a caret requirement, so it would accept a later 0.20 patch.[^s3]
- `Cargo.lock` holds exactly 0.20.1.[^s4]
- CI runs its tests and checks with `--locked`, so it uses the lock file as committed.[^s5]

The lock file is what keeps the version still. A broad `cargo update` could move it.[^s3][^s4]

# Exceptions

None.[^s1][^s2]

# How to follow it

- Do not edit the Bevy version, and do not commit a lock file change that moves it.[^s1][^s4]
- Before adding a Bevy ecosystem crate, check that it has a release for 0.20. Some crates had none at the time of the study.[^s6]
- If a task seems to need a newer Bevy, stop and ask the owner.[^s1]
- At any upgrade, compare the `View` struct in `assets/shaders/far_march.wgsl` with Bevy's by hand: it is a copy whose layout must match exactly.[^s7] The tests check that the shader is valid WGSL, not that it matches Bevy, so an upgrade can break it without a failing test.[^s8] The march is off by default (`march=1` turns it on).[^s9][^s10]

[^s1]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s2]: [No further upgrade without the owner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L57-L58)
[^s3]: [Bevy version requirement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35)
[^s4]: [Locked version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.lock#L724-L727)
[^s5]: [CI builds with the lock file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L61-L70)
[^s6]: [The 0.20 upgrade](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L47-L62)
[^s7]: [A hand copy of Bevy's View struct](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/far_march.wgsl#L7-L25)
[^s8]: [What the shader tests check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L796-L850)
[^s9]: [The march is off by default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L115-L120)
[^s10]: [The march override](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L444-L447)

## Related

- governs: [Bevy 0.20.1](../technologies/bevy.md)
- governs: [vox-world](../crates/vox-world.md)
- governs: [vox-client](../programs/vox-client.md)
- governs: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- references: [Upgrade to Bevy 0.20.1, and stay there](../decisions/bevy-0-20-upgrade.md)
