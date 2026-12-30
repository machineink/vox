---
type: Decision
id: light-in-three-parts
title: Light in three parts
description: Light shipped as authored values and grading in 0.5.0, then a sky and block light field in 0.5.1. The server lights only the columns players can see, on its own thread.
tags:
  - light
  - rendering
  - performance
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L1-L21"
    title: "Light design: the three parts"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L310-L340"
    title: Light follows the players
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/light.rs#L1-L45"
    title: The column worker and its caps
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/light.rs#L1072-L1082"
    title: Edit relight budget
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L514-L520"
    title: How the light reaches the screen
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/light-in-parts.md
    title: "Old note: what was decided and the measurements"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L199-L200"
    title: "0.5.0 has no sky or block light"
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.1.md#L1-L30"
    title: "0.5.1 brings the light field"
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L802-L802"
    title: The far field keeps the old shading
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L55-L67"
    title: The ambient fill finding
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/light_test.py#L1-L103"
    title: The light's end-to-end test
  - id: s21
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows
    title: CI workflows, none of which names light_test
  - id: s22
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.1.md#L57-L61"
    title: Why the test exists
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lighting.rs#L75-L120"
    title: Relighting on the world thread
links:
  - rel: relates-to
    to: lighting-and-post
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: loading-changes-g3
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: streaming-by-view
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Light was planned as three parts that ship separately: authored values (ambient, hour, sky and fog colours), grading and framing (exposure, a colour grade, bloom, depth of field), and a per-cell field of sky light and block light.[^s1] The first two shipped in 0.5.0 and the field in 0.5.1, without a protocol bump.[^s7][^s8] An old note says all three shipped in 0.5.0; that is wrong.[^s6][^s7]

# Why

The dark worlds were filled brighter than a sunny afternoon (the islands about twice as brightly), so moons and lamps could not be seen to light anything.[^s10] The order was deliberate: the first two parts are cheap to undo, the light field changes the wire protocol and zone format.[^s1]

# The change of shape

The first build of the field lit every chunk a world held. A planet tile wanted 17,453 chunks, needed 5.7 GB and had not finished in seven minutes.[^s2] So the lit set is now what players can see. The unit of work is a column of chunks inside a streaming radius, lit on a worker thread and dropped with the view.[^s2][^s3]

# Today

- Nothing about lighting a column runs on the world thread. The world thread only copies chunks to the worker, at most 32 a tick, and the queue holds at most 2,048 columns.[^s3]
- Edits relight on the world thread, within 4,096 cells a tick.[^s4][^s13] Settled chunks are sent at a paced rate.[^s3]
- A chunk with no light yet reads as open sky.[^s3]
- The shader draws the larger of sky light times daylight and block light.[^s5]
- The far field is not lit.[^s9]

# Test it by hand

After changing the light field, build `vox-server` and `vox-client` in release mode and run `tools/test/light_test.py`; no CI workflow runs it.[^s20][^s21] It runs a real server and the real client on two sealed rooms and judges the pixels.[^s20] Every task of the light field passed review with all tests green while the feature did nothing, because no test covered the pieces joined together.[^s6][^s20][^s22]

# Measured

On a Radeon 890M, a 128 m radius lit in 9.0 s and the field added about 1 ms a frame on the islands. These are an old note's numbers from 2026-12 and were not re-measured.[^s6]

The design's status line still says part 2 is not built. That is out of date.[^s1][^s3]

[^s1]: [Light design: the three parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L1-L21)
[^s2]: [Light follows the players](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L310-L340)
[^s3]: [The column worker and its caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/light.rs#L1-L45)
[^s4]: [Edit relight budget](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/light.rs#L1072-L1082)
[^s5]: [How the light reaches the screen](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L514-L520)
[^s6]: [Old note: what was decided and the measurements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/light-in-parts.md)
[^s7]: [0.5.0 has no sky or block light](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L199-L200)
[^s8]: [0.5.1 brings the light field](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.1.md#L1-L30)
[^s9]: [The far field keeps the old shading](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L802-L802)
[^s10]: [The ambient fill finding](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/light.md#L55-L67)
[^s20]: [The light's end-to-end test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/light_test.py#L1-L103)
[^s21]: [CI workflows, none of which names light_test](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows)
[^s22]: [Why the test exists](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.1.md#L57-L61)
[^s13]: [Relighting on the world thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lighting.rs#L75-L120)

## Related

- relates-to: [Lighting and post-processing](../systems/lighting-and-post.md)
- relates-to: [Loading work in 0.5.5](loading-changes-g3.md)
- relates-to: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [Streaming by view radius](streaming-by-view.md)
