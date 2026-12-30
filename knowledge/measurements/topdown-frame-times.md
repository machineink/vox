---
type: Measurement
id: topdown-frame-times
title: Frame times in the view from above
description: "Frame times for the view from above on a Radeon 890M: Home fell from 28.1 ms on 2026-12-19 to about 9 ms after the top-down profile, with unexplained slow runs near 16 ms."
tags:
  - performance
  - rendering
  - camera
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-19-engine-rendering.md#L486-L516"
    title: Machine and method of the first run
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-19-engine-rendering.md#L518-L578"
    title: The first results
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-19-engine-rendering.md#L580-L625"
    title: The quality and window size comparison
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L220-L233"
    title: Before and after the top-down work
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L235-L285"
    title: The M1 performance gate
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/topdown_bench.sh#L1-L22"
    title: The bench script
links:
  - rel: describes
    to: world-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: describes
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: describes
    to: lighting-and-post
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: relates-to
    to: audit-2026-12-19
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Method

The real desktop client in measurement mode, release build, vsync off, 600 frames after a warm-up, on one AMD Radeon 890M laptop (Linux, Vulkan), window 1280 x 720.[^s1][^s5] Single runs: read them as a direction, with no error bar.[^s4] The script is now `tools/dev/topdown_bench.sh`.[^s6]

# Before, 2026-12-19 (`c9a8c530`)

Frame time median, zoom 13, High and Low quality:[^s2]

| World | High | Low |
| --- | --- | --- |
| Home | 28.1 ms | 12.3 ms |
| Islands | 16.5 ms | 7.6 ms |
| Sea | 17.7 ms | 8.0 ms |
| Town | 8.5 ms | 4.0 ms |
| Yard | 7.7 ms | 4.7 ms |

On Home, turning the far rings off gave 14.0 ms, though the camera never sees them.[^s2][^s3] On islands at 1920 x 1080, High took 29.3 ms and Low 11.3 ms; about 14 ms of the gap was per-pixel post and anti-aliasing work.[^s3]

# After, 2026-12-23 to 25 (M1)

| View, default quality | Frame median |
| --- | --- |
| Home, zoom 13, five runs | 8.6 to 15.9 ms[^s5] |
| Home, zoom 13, after merging 0.8.6 | 9.0 to 10.1 ms[^s5] |
| Generated dungeon boss room, zoom 13 | 5.3 to 5.7 ms[^s5] |

The far rings count was 0 in every run.[^s5] The M1 target of 16.7 ms passed; it is a proposed target and the owner sets the real one.[^s5]

# What it does not show

- No browser or WebAssembly timing, and no weaker GPU, phone or Steam Deck.[^s1][^s3]
- No monster was in view in the dungeon, and no crowd of characters.[^s5][^s3]
- The cause of the slow Home runs is unknown. One run after the merge had a p95 of 92.6 ms.[^s5]

[^s1]: [Machine and method of the first run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-19-engine-rendering.md#L486-L516)
[^s2]: [The first results](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-19-engine-rendering.md#L518-L578)
[^s3]: [The quality and window size comparison](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-19-engine-rendering.md#L580-L625)
[^s4]: [Before and after the top-down work](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L220-L233)
[^s5]: [The M1 performance gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L235-L285)
[^s6]: [The bench script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/topdown_bench.sh#L1-L22)

## Related

- measures: [Drawing a world](../systems/world-rendering.md)
- measures: [Far field](../systems/far-field.md)
- measures: [Lighting and post-processing](../systems/lighting-and-post.md)
- relates-to: [Engine and rendering audit of 2026-12-19](audit-2026-12-19.md)
