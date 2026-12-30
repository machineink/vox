---
type: Catalogue
id: prop-catalogue
title: Props catalogue
description: Five props are built in data/props (barrel, crate, stool, car body and wheel). The design proposes seventy with a first wave of twelve; most are not built.
tags:
  - props
  - content
  - assets
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/catalogue.json
    title: The accepted props
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/README.md
    title: The accepted props folder and how it is built
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L11"
    title: What of the design is built
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L402-L540"
    title: The proposed seventy and the first wave
  - id: s5
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props
    title: The prop recipes
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L31-L36"
    title: The avatar app's props
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136"
    title: The builder leaves behaviours empty
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/prop-catalogue.md#L13-L13"
    title: The older note saying proposed, not built
links:
  - rel: relates-to
    to: props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: prop-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: author-a-prop
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: fastback-likeness-exception
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What is built

The world server accepts the props in `data/props/catalogue.json`:[^s1][^s2]

| Prop | Tags |
| --- | --- |
| `barrel` | container, furniture |
| `crate` | container, furniture |
| `stool` | seat, furniture |
| `fastback_body` | vehicle |
| `fastback_wheel` | vehicle, part |

[^s1]

The folder is generated, not edited: `cargo run -p vox-props -- --source source/props --out data/props`.[^s2] `vox-props` writes every prop with no behaviours, and a source file has no field for them. So none of these five gives light or moves, and a tag such as `seat` does not let you sit.[^s3][^s5][^s7]

# What is proposed

`docs/design/props.md` lists seventy props by place (light, home, nature, sea, station, islands, dungeon, void) with a first wave of twelve.[^s4] Of the first wave, only the barrel and crate are in the catalogue. Bench, signpost, street lamp, brazier, door, lever, pine, console, lantern and rowboat are not.[^s1][^s4]

Placing, collision, and the `light` and `motion` behaviours are built. The `use` behaviours (seat, door, switch, readable, sound, marker) are not.[^s3]

An older note called the whole catalogue "proposed, not built". The pipeline and these five props are built.[^s1][^s3][^s8]

This is not the same set as the avatar app's `.glb` props in `assets/props/`.[^s6]

[^s1]: [The accepted props](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/catalogue.json)
[^s2]: [The accepted props folder and how it is built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/README.md)
[^s3]: [What of the design is built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L11)
[^s4]: [The proposed seventy and the first wave](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L402-L540)
[^s5]: [The prop recipes](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props)
[^s6]: [The avatar app's props](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L31-L36)
[^s7]: [The builder leaves behaviours empty](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136)
[^s8]: [The older note saying proposed, not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/prop-catalogue.md#L13-L13)

## Related

- relates-to: [Props](../game/props.md)
- uses: [Prop file (VOXP) and prop definition](../formats/prop-file.md)
- relates-to: [Author a prop](../playbooks/author-a-prop.md)
- relates-to: [The Fastback follows a real car's shape](../decisions/fastback-likeness-exception.md)
- part-of: [Vox](../project/vox.md)
