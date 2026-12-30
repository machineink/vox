---
type: Decision
id: adr-0021-indirect-light-probes
title: "ADR 0021: Indirect light probes (archived)"
description: Archived plan to add bounced light from a probe field traced through the 64-tree. Only engine-free groundwork in vox-core was written, nothing draws it, and it has not yet been moved out of the engine.
tags:
  - decision
  - lighting
  - rendering
  - archived
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0021-indirect-light-probes-through-the-64-tree.md
    title: ADR 0021
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L1-L15"
    title: The probe groundwork
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L144-L145"
    title: "Release note: nothing draws the probes"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L73-L81"
    title: ADR 0024 archives it
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L41"
    title: The detail keys
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L7"
    title: Workspace members
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L80"
    title: The probes module is still exported
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L112-L121"
    title: The far march is off by default
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L508-L515"
    title: The layouts fit their caps
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L18-L21"
    title: "The probe caps: 32 MB desktop, 8 MB browser"
links:
  - rel: relates-to
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: lighting-and-post
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: light-in-three-parts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: archived
---

# Decision

Sky light, block light and corner shading stay the baseline on every profile. Bounced light would come from a camera-centred probe field whose rays march the GPU 64-tree, behind a `gi` detail key and `--gi`, off by default. Bevy's ray-traced lighting (Solari) was not adopted.[^s1]

Archived on 2026-12-19 by [ADR 0024](adr-0024-planet-scale.md), with the far march, as a research track.[^s1][^s4]

# Why

The light field has no bounce: a red wall does not tint the floor. The cost of a fix had to be a fixed budget that does not grow with resolution or world size, with a second scene format avoided.[^s1]

# Alternatives

A per-pixel cone trace (cost follows resolution), a voxel clipmap (memory and leaks), Solari (desktop only, experimental, needs other mesh formats), 3D radiance cascades and screen-space GI were rejected or put off.[^s1]

# Today

- `vox_core::probes` holds the layouts, scheduler and a CPU reference trace. Nothing draws it.[^s2][^s3]
- There is no `gi` detail key.[^s5]
- ADR 0024 says to tag the code and move it to a research area outside the workspace. That has not happened: the module is still in `vox-core`, and the workspace members are `bins/*` and `crates/*`.[^s4][^s7][^s6]
- The far march is still in the engine too, off by default.[^s8]

A unit test holds the starting layouts' computed sizes under the record's GPU budgets (32 MB desktop, 8 MB browser).[^s9][^s10] Nothing draws the probes, so real GPU memory and the frame-time gate have not been measured.[^s1][^s3]

[^s1]: [ADR 0021](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0021-indirect-light-probes-through-the-64-tree.md)
[^s2]: [The probe groundwork](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L1-L15)
[^s3]: [Release note: nothing draws the probes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L144-L145)
[^s4]: [ADR 0024 archives it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L73-L81)
[^s5]: [The detail keys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L41)
[^s6]: [Workspace members](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L7)
[^s7]: [The probes module is still exported](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L80)
[^s8]: [The far march is off by default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L112-L121)
[^s9]: [The layouts fit their caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L508-L515)
[^s10]: [The probe caps: 32 MB desktop, 8 MB browser](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L18-L21)

## Related

- relates-to: [ADR 0024: Planet scale](adr-0024-planet-scale.md)
- relates-to: [Lighting and post-processing](../systems/lighting-and-post.md)
- relates-to: [Far field](../systems/far-field.md)
- relates-to: [Light in three parts](light-in-three-parts.md)
