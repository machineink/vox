---
type: Decision
id: planet-graph-and-vocabularies
title: A planet graph from vocabularies (proposed)
description: A proposal for generated sites with roles from a world's vocabulary, Claude refining them, and weather only where players are. Generator 5 built roles as planet data; most of the rest is not built.
tags:
  - planet
  - procgen
  - world-graph
  - proposed
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-graph.md#L1-L75"
    title: Planet graph design and decisions
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/planet-graph-and-vocabularies.md
    title: "Old note: decisions with the owner"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L325-L390"
    title: "Generator 5: roles as data, villages"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L192-L210"
    title: Planet settings for generator and vocabulary
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/request.rs#L1-L12"
    title: Template requests for a model to draw
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L316-L319"
    title: "Step 7: what is not built"
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/weather.rs
    title: The world server weather code
links:
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-settlements-g5
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: settlements
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

The owner took these choices on 2026-12-05. The design is marked proposed.[^s1][^s2]

- The planet generator emits sites: groups and members with roles, as a pure function of seed, map and vocabulary. Never stored.
- A blacksmith is a role on a house node, not a new kind.
- Each world names a vocabulary file. The generator knows only terrain, group structure and sizes.
- Every role has a stock recipe. Claude refines sites ahead of players, in the background, with a person reviewing at first. Results are stored once per planet.
- A tile runs local weather only while players are in it, under a regime the vocabulary picks.[^s1]

# Why

The role should be a gameplay fact, known before any art is drawn, and a marker should never be empty or wait for a model.[^s1]

# Today

| Part | State |
| --- | --- |
| Roles and chances as data | Built for generator 5, as a `vocabulary` inside `planet.ron`: farmstead, cabin and ruin chances, and places such as village and town[^s3][^s4] |
| A vocabulary file per world, with groups, members and needs | Not as designed. The data is part of the planet settings[^s3][^s4] |
| Requests for a model to draw a missing building | The request and answer format exists for the city and dungeon generators. Nothing in the game calls a model[^s5] |
| Review page and automatic acceptance | Not built[^s6] |
| Weather by presence and regimes | Not built as far as a search for `regime` in `crates/` and `bins/` shows: no match[^s7] |

The design says nothing is built. That is out of date for the first row.[^s1][^s3] See [planet settlements](planet-settlements-g5.md).[^s3]

[^s1]: [Planet graph design and decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-graph.md#L1-L75)
[^s2]: [Old note: decisions with the owner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/planet-graph-and-vocabularies.md)
[^s3]: [Generator 5: roles as data, villages](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L325-L390)
[^s4]: [Planet settings for generator and vocabulary](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L192-L210)
[^s5]: [Template requests for a model to draw](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/request.rs#L1-L12)
[^s6]: [Step 7: what is not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L316-L319)
[^s7]: [The world server weather code](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/weather.rs)

## Related

- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [Generated settlements in 0.5.7](planet-settlements-g5.md)
- relates-to: [Settlements](../game/settlements.md)
- relates-to: [Weather](../game/weather.md)
