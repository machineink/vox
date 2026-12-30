---
type: Decision
id: loading-changes-g3
title: Loading work in 0.5.5
description: Release 0.5.5 made the view lead a fast flight, sent an edit's light first, crossfaded plants and added an F3 overlay, server stats and a perf script. Load time did not move on the dev machine.
tags:
  - loading
  - performance
  - streaming
  - light
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.5.md
    title: "0.5.5 release notes and measurements"
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/loading-g3.md
    title: "Old note: the decisions behind 0.5.5"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md#L1-L73"
    title: Earlier loading work on a fast desktop
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md#L10-L23"
    title: The playtest's six goals
links:
  - rel: relates-to
    to: world-loading
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: streaming-by-view
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: light-in-three-parts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: playtest-plan-in-six-goals
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The third playtest goal, 0.5.5, worked on loading and on making its cost visible. The wire protocol stayed at 18.[^s1][^s2][^s4]

- Faster than a run, the view is centred where the body will be in one second, up to 2 chunks (64 blocks) ahead. The desktop asks for 16 Mb/s.[^s1][^s2]
- A player's single-block edit is relit and sent ahead of a backlog of larger relights, unless a whole-chunk relight is owed beside it.[^s2]
- Plants crossfade between near and far looks and reach 96 m on the desktop, 40 m in the browser.[^s1][^s2]
- F3 shows frame, mesh, arrival and connection numbers. The host serves per-player stream numbers behind the world secret. Tracy and tokio-console are opt-in builds.[^s1]
- `tools/dev/perf_bench.sh` is the measure, with a load pass and a fly pass on the landing tile.[^s1]

# Why

The playtest of 2026-12-06 is planned as six goals, and this was the loading one.[^s2][^s4] Meshing off the main thread had already been done before it, and had cut full detail on a fast desktop from 43 s to 5 s.[^s1][^s3]

# Result

On the development machine (a Radeon 890M, one run each):[^s1]

| | Before | After |
| --- | --- | --- |
| Load, seconds to settled | 34.2 | 34.3 |
| Flight frames over 33 ms, of 900 | 294 | 190 |
| Flight worst frame | 661 ms | 916 ms |

# Today

The release notes leave two things open: the very long single frames in flight are not explained, and the figures on the owner's faster desktop were not taken.[^s1] This note did not find a later record of either.[^s1][^s2]

[^s1]: [0.5.5 release notes and measurements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.5.md)
[^s2]: [Old note: the decisions behind 0.5.5](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/loading-g3.md)
[^s3]: [Earlier loading work on a fast desktop](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md#L1-L73)
[^s4]: [The playtest's six goals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md#L10-L23)

## Related

- relates-to: [World loading and reconnecting](../systems/world-loading.md)
- relates-to: [Streaming by view radius](streaming-by-view.md)
- relates-to: [Light in three parts](light-in-three-parts.md)
- relates-to: [The 2026-12-06 playtest in six goals](playtest-plan-in-six-goals.md)
