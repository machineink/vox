---
type: Data Format
id: world-folder
title: World folder (world.ron)
description: "A world as a folder under data/worlds: a readable world.ron, planet.ron for a planet, zone blobs for blocks, scripts and agent files. Templates are folders of the same shape."
tags:
  - data-format
  - worlds
  - ron
  - vox-format
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L1-L27"
    title: Folder layout
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L58-L110"
    title: File names and caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L112-L177"
    title: world.ron fields
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level/generator.rs#L7-L40"
    title: Generators
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L660-L690"
    title: Planet version check
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L762-L770"
    title: Refusals on read
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/template.rs#L1-L33"
    title: Template folders
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L200"
    title: Home
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L1-L3"
    title: Home's numbers
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L372-L456"
    title: A saved world takes later level changes
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L1-L18"
    title: Converter
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L344-L371"
    title: Design, levels as files
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L394-L406"
    title: The halved sea is generated
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L1-L4"
    title: A folder with no level file
links:
  - rel: derived-from
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: level-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-generators
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A world folder is the authored form of a world. The server seeds a new world from it. `vox_format::level` reads and writes it (native only).[^s1][^s12]

| Path | Holds |
| --- | --- |
| `world.ron` | Name, about, bounds, the block palette by name, settings, entities |
| `zones/<x>_<z>.blocks` | One zone blob each; a zone with no blocks has no file |
| `planet.ron` | A planet's numbers, only with a planet generator |
| `scripts/<hash>.luau` | Scripts that triggers name |
| `agents/` | `defs.json`, `brains/`, `profiles/`, and optionally lines, places, dialogue, professions |

[^s1][^s2]

Zone ids mean entries in the folder's `palette` (id = index + 1, 0 is air), so a build with another block order can still read it.[^s1]

## Other world.ron fields

- `generator`: `Planet`, `Flat`, `Place`, `Void`, `Dungeon` or `City`, when ground is made rather than stored.[^s3][^s4]
- `places`: hand-made world folders set into a planet tile.[^s3]
- `block_m`: 0.5 for half-metre blocks. Absent means 0.25.[^s3]
- `rules`: what may be done in the world.[^s3]

## Limits and checks

`world.ron` at most 64 MiB, 4,096 zone files, 1 GiB of zone bytes, 64 places.[^s2] A symlink, a zone file whose name does not match its key and an invalid entity are refused.[^s6] A planet's `version` must equal the build's.[^s5]

## Home

[Home](../worlds/planet-home.md) is `data/worlds/home`: seed 7, 200 x 200 tiles, with the yard as a place at tile (39, 154). Its `planet.ron` holds the numbers; changing one changes the planet.[^s8][^s9]

## Editing

A folder with a JSON [level file](level-file.md) of the same name is generated from it by `vox-convert`: edit the JSON and convert. Most folders with no level file, such as `home` and `town`, are written by hand. `sea-half` is not: `vox-convert --half` makes it from `sea`, and a test fails if it is stale.[^s11][^s13][^s8][^s14] A saved world (not a planet tile) takes some later level changes, such as settings keys and portals, when the folder's hash changes, at its next open.[^s10]

Templates are folders of the same shape, `template.ron` plus zone blobs, used by [world generators](../systems/world-generators.md).[^s7]

The design text describes per-zone `.ron` entity files. As built, entities are in `world.ron`.[^s12]

[^s1]: [Folder layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L1-L27)
[^s2]: [File names and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L58-L110)
[^s3]: [world.ron fields](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L112-L177)
[^s4]: [Generators](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level/generator.rs#L7-L40)
[^s5]: [Planet version check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L660-L690)
[^s6]: [Refusals on read](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L762-L770)
[^s7]: [Template folders](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/template.rs#L1-L33)
[^s8]: [Home](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L200)
[^s9]: [Home's numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L1-L3)
[^s10]: [A saved world takes later level changes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L372-L456)
[^s11]: [Converter](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L1-L18)
[^s12]: [Design, levels as files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L344-L371)
[^s13]: [The halved sea is generated](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L394-L406)
[^s14]: [A folder with no level file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L1-L4)

## Related

- derived-from: [ADR 0008: The planet, Limbo, and worlds as files](../decisions/adr-0008-the-planet-and-limbo.md)
- depends-on: [Level file (JSON)](level-file.md)
- supports: [World generators](../systems/world-generators.md)
- supports: [Home](../worlds/planet-home.md)
- part-of: [vox-format](../crates/vox-format.md)
