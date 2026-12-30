---
type: Term
id: repository-layout
title: Repository layout
description: "The repository's top-level directories and what each holds: Rust libraries in crates/, programs in bins/, web apps in apps/, plus data, assets, deploy, tools and docs."
tags:
  - term
  - repository
  - layout
  - workspace
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L40-L96"
    title: The layout table and dependency rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L7"
    title: Workspace members and the excluded launcher
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/package.json
    title: The Bun workspace
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitignore
    title: What is not kept in git
  - id: s5
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.internal
    title: An internal plan folder
  - id: s6
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/crates
    title: The library crates
  - id: s7
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/bins
    title: The programs
  - id: s8
    resource: "https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L8-L14"
    title: What the knowledge base is and its tools
  - id: s9
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release
    title: The release scripts
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L11-L14"
    title: vox-world depends on Bevy
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L518-L519"
    title: Do not edit generated assets by hand
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: crates-bins-apps-layout
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: rust
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bun-and-web-stack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: engine-free-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: test-and-check-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Top-level directories

| Path | Holds |
| --- | --- |
| `crates/` | Rust libraries: core rules, world drawing, formats, links, art, graph, voice, downloads, settings, support, OAuth checks[^s1][^s6] |
| `bins/` | Rust programs: client, server, host, directory, launcher, stream app and tools[^s1][^s7] |
| `apps/` | Bun web apps: `site` (vox.fail), `launcher` (the launcher's page), `edge` (the Cloudflare Worker)[^s1][^s3] |
| `data/` | Game data: blocks, items, quests, levels, world folders, packs[^s1] |
| `assets/` | Models, props, sets, sounds, fonts, shaders, block materials[^s1] |
| `source/` | MagicaVoxel sources, prop recipes, an example content pack[^s1] |
| `deploy/` | Cloudflare setup and container, systemd units, Helm chart, Steam depots[^s1] |
| `tools/` | Asset builders (`assets`), local runs and benches (`dev`), CI checks, release, tests, avatar review[^s1][^s9] |
| `docs/` | Player help, design documents, decision records, release notes, playtest list[^s1] |
| `testdata/` | Real recordings and visual-test references[^s1] |
| `knowledge/` | The knowledge base, used through the `akb` tools[^s1][^s8] |
| `.github/workflows/` | CI and release workflows[^s1] |
| `.pi/`, `.agents/`, `.beads/` | Agent roles and skills, and the `bd` task database (never edit by hand)[^s1] |
| `.internal/` | A dated plan kept outside `docs/`[^s5] |

`AGENTS.md` also lists a `demo/` folder; there is none at this commit.[^s1]

# Rules

- The root is a virtual workspace over `bins/*` and `crates/*`. `bins/vox-launcher` is excluded and is its own Cargo workspace.[^s2]
- Rules go in [vox-core](../crates/vox-core.md), rendering in [vox-world](../crates/vox-world.md). Of the shared crates only `vox-world` depends on Bevy.[^s1][^s6][^s10]
- Do not edit generated files by hand: `assets/models`, `apps/site/public/pkg`, `apps/site/dist`.[^s11]
- Databases, `directory.key*`, build output and built block packs stay out of git.[^s4]

[^s1]: [The layout table and dependency rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L40-L96)
[^s2]: [Workspace members and the excluded launcher](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L7)
[^s3]: [The Bun workspace](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/package.json)
[^s4]: [What is not kept in git](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitignore)
[^s5]: [An internal plan folder](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.internal)
[^s6]: [The library crates](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/crates)
[^s7]: [The programs](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/bins)
[^s8]: [What the knowledge base is and its tools](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L8-L14)
[^s9]: [The release scripts](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release)
[^s10]: [vox-world depends on Bevy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L11-L14)
[^s11]: [Do not edit generated assets by hand](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L518-L519)

## Related

- part-of: [Vox](vox.md)
- relates-to: [Libraries in crates, programs in bins, web apps in apps](../decisions/crates-bins-apps-layout.md)
- relates-to: [Rust and the Cargo workspace](../technologies/rust.md)
- relates-to: [Bun and the web stack](../technologies/bun-and-web-stack.md)
- relates-to: [vox-core stays free of Bevy](../decisions/engine-free-core.md)
- relates-to: [Test and check a change](../playbooks/test-and-check-changes.md)
