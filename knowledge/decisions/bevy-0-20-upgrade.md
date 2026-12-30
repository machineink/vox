---
type: Decision
id: bevy-0-20-upgrade
title: Upgrade to Bevy 0.20.1, and stay there
description: On the owner's word (2026-11-27) the workspace moved from Bevy 0.19.1 to 0.20.1. Upgrading again needs the owner's approval.
tags:
  - bevy
  - dependencies
  - upgrade
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/bevy-0-20-upgrade.md
    title: "Old note: the decision and what was checked"
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/bevy-0-19-1-pin.md
    title: "Old note: the earlier pin"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35-L35"
    title: The workspace's Bevy version
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L47-L61"
    title: The upgrade question
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L548-L553"
    title: The hard constraint
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L172-L173"
    title: Shader languages today
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L19-L24"
    title: The summary that still says to stay on 0.19.1
links:
  - rel: relates-to
    to: stay-on-bevy-0-20-1
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: webassembly-and-webgpu
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: engine-free-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The workspace is on Bevy 0.20.1, up from 0.19.1. The owner said "Do the upgrade" on 2026-11-27. Stay on this version, and upgrade again only with the owner's say-so.[^s1][^s3][^s5]

# Why

Before this, the owner required 0.19.1, because Bevy changes its API at each minor release and custom shaders and render details would break. On 2026-11-26 he said an upgrade was not ruled out. An analysis advised waiting. A trial then showed the work was small, and he approved it.[^s2][^s4]

# Alternatives

Staying on 0.19.1. Six ecosystem crates had no 0.20 release then. None had been adopted, so nothing was lost.[^s4][^s1]

# Today

- `Cargo.toml` pins `bevy = "0.20.1"`.[^s3]
- The upgrade moved the shaders to WESL, changed menu hover and click handling, and replaced `Tonemapping::None` with `Linear` to keep the look.[^s1][^s4]
- Shaders are `.wesl`, except the far-march pass, which is plain WGSL.[^s6]
- At the upgrade, the workspace and browser client type-checked, 290 tests passed and the worlds screenshot the same within a mean difference of 1/255.[^s1]

The analysis document's summary still says to stay on 0.19.1. Its own "upgrade question" section records the upgrade as done.[^s7][^s4]

The rule itself is in [Stay on Bevy 0.20.1](../constraints/stay-on-bevy-0-20-1.md).[^s5]

[^s1]: [Old note: the decision and what was checked](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/bevy-0-20-upgrade.md)
[^s2]: [Old note: the earlier pin](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/bevy-0-19-1-pin.md)
[^s3]: [The workspace's Bevy version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35-L35)
[^s4]: [The upgrade question](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L47-L61)
[^s5]: [The hard constraint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L548-L553)
[^s6]: [Shader languages today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L172-L173)
[^s7]: [The summary that still says to stay on 0.19.1](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/bevy-ecosystem.md#L19-L24)

## Related

- relates-to: [Stay on Bevy 0.20.1](../constraints/stay-on-bevy-0-20-1.md)
- relates-to: [Bevy 0.20.1](../technologies/bevy.md)
- relates-to: [WebAssembly and WebGPU](../technologies/webassembly-and-webgpu.md)
- relates-to: [vox-core stays free of Bevy](engine-free-core.md)
