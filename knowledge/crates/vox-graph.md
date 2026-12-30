---
type: Crate
id: vox-graph
title: vox-graph
description: "The world graph crate: nodes with detail levels, links, placement rules and recipe expansion. Today only expansion is used, by the server's Build and the editor's preview."
tags:
  - crate
  - world-graph
  - editor
  - building
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/lib.rs#L1-L30"
    title: Module list
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/Cargo.toml
    title: Dependencies
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/node.rs#L10-L112"
    title: Kinds, detail levels and caps
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/graph.rs#L11-L19"
    title: Graph caps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/constraints.rs#L1-L20"
    title: Placement rules
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/expand.rs#L20-L60"
    title: Expansion
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/builds.rs#L626-L660"
    title: The server's Build step
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/node.rs#L1-L14"
    title: The editor's preview
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/draw.rs#L1-L26"
    title: Drawn templates
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/export/level.rs#L11-L11"
    title: Build cap
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/draw.rs#L34-L34"
    title: The only caller of drawn templates outside tests
links:
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-generators
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-graph` models things in a world (a house, a road, a well) as nodes, each refined from a bare intent to a recipe of blocks, with links between them. It has no Bevy, threads, clocks or file system.[^s1] It depends on [vox-art](vox-art.md) and [vox-core](vox-core.md).[^s2]

## Parts

- **Nodes** have a kind from a closed list (house, tower, wall, road and so on), a box footprint of at most 64 blocks a side, a detail level (intent, layout, massing, structure, dressing), a recipe and a seed.[^s3]
- **Graph** holds at most 4,096 nodes and 16,384 links, read from at most 1 MiB of JSON.[^s4]
- **Constraints** report every broken rule: children inside parents, siblings not overlapping, a recipe at structure detail and above, links that agree with parents. Only `contains` links are enforced.[^s1][^s5]
- **Expand** builds one node's world-scale recipe into named block cells. The recipe's size must equal the footprint, and the node's seed is used.[^s6] A build is at most 32,768 cells.[^s10]
- **Draw** turns a recipe answering a generator's template request into a checked template.[^s9]

## What uses it today

| Use | Caller |
| --- | --- |
| Build a `Node` entity into blocks | The world server, which also checks bounds, plots and pack block ids[^s7] |
| Ghost preview of the selected node | The editor in [vox-world](vox-world.md)[^s8] |
| Draw a template from a recipe | An example program in `vox-convert`[^s9][^s11] |

The `Graph` type, its links and `constraints::check` have no caller outside this crate (searched in `bins/` and `crates/` at 0.9.3). So the server does not apply the placement rules to nodes today.[^s7][^s8][^s5]

[^s1]: [Module list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/lib.rs#L1-L30)
[^s2]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/Cargo.toml)
[^s3]: [Kinds, detail levels and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/node.rs#L10-L112)
[^s4]: [Graph caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/graph.rs#L11-L19)
[^s5]: [Placement rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/constraints.rs#L1-L20)
[^s6]: [Expansion](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/expand.rs#L20-L60)
[^s7]: [The server's Build step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/builds.rs#L626-L660)
[^s8]: [The editor's preview](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/node.rs#L1-L14)
[^s9]: [Drawn templates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/draw.rs#L1-L26)
[^s10]: [Build cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/export/level.rs#L11-L11)
[^s11]: [The only caller of drawn templates outside tests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/examples/draw.rs#L34-L34)

## Related

- depends-on: [vox-art](vox-art.md)
- depends-on: [vox-core](vox-core.md)
- supports: [World editor](../game/world-editor.md)
- supports: [World generators](../systems/world-generators.md)
