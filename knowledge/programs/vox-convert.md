---
type: Program
id: vox-convert
title: vox-convert
description: A tool that turns JSON levels in data/levels into world folders in data/worlds, reads each one back, and can halve a world's block size.
tags:
  - tools
  - world-format
  - data
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L1-L24"
    title: Module doc
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L115-L206"
    title: Paths, defaults and the three jobs
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L208-L261"
    title: Halving and converting, with read-back
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L372-L406"
    title: Tests that fail when a committed folder is stale
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/requests.rs#L1-L11"
    title: Template requests from a generated world
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/draw.rs#L1-L12"
    title: Answering a request with a recipe
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/preview.rs#L1-L5"
    title: Top-down preview
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/Cargo.toml
    title: Dependencies
links:
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: level-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: derived-from
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
---

# What it is for

`vox-convert` turns a JSON level into a world folder, the format `vox_format::level::Level` reads and writes. It is the conversion step of ADR 0008's "levels as files".[^s1]

```
vox-convert <level.json> <out dir> [--blocks <file>]
vox-convert --all [--levels <folder>] [--out <folder>] [--blocks <file>]
vox-convert --half <world folder> <out dir>
```

Paths default to the repository's `data/levels`, `data/worlds` and `data/blocks.json`. `--all` converts every `*.json` under the levels folder and keeps subfolders.[^s1][^s2]

# Rules

- Every folder is read back and compared with what was written. A difference is an error.[^s3]
- Block names are looked up in `data/blocks.json`, and the folder keeps that list, so ids match.[^s1]
- A level's scripts are in `<stem>.scripts/` and its agent files in `<stem>.agents/` beside the JSON. A placed agent must be one of the definitions there.[^s1]
- `--half` turns a folder of quarter-metre blocks into half-metre blocks. Each 2 x 2 x 2 cube becomes the block most of it was.[^s1]

# After editing a level

Run `cargo run -p vox-convert -- --all`. A test fails if any folder in `data/worlds` differs from its level. Another fails if `data/worlds/sea-half` is not the halved `sea`; rebuild it with `--half data/worlds/sea data/worlds/sea-half`.[^s4]

# Examples in the crate

`requests` lists the building templates a generated world wanted and did not have. `draw` answers one request with a recipe and writes a template folder. `preview` writes a top-down picture of a world folder. None of them calls a model.[^s5][^s6][^s7]

It depends on `vox-core` and `vox-format`; `vox-art` and `vox-graph` are used only in tests and examples.[^s8]

[^s1]: [Module doc](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L1-L24)
[^s2]: [Paths, defaults and the three jobs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L115-L206)
[^s3]: [Halving and converting, with read-back](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L208-L261)
[^s4]: [Tests that fail when a committed folder is stale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L372-L406)
[^s5]: [Template requests from a generated world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/requests.rs#L1-L11)
[^s6]: [Answering a request with a recipe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/draw.rs#L1-L12)
[^s7]: [Top-down preview](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/preview.rs#L1-L5)
[^s8]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/Cargo.toml)

## Related

- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-format](../crates/vox-format.md)
- uses: [Level file (JSON)](../formats/level-file.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
- implements: [ADR 0008: The planet, Limbo, and worlds as files](../decisions/adr-0008-the-planet-and-limbo.md)
