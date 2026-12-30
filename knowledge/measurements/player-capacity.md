---
type: Measurement
id: player-capacity
title: Player capacity with bots
description: Bot load tests of 2026-12-20 and 2026-12-23 put 100 players in one world on one machine with none dropped; production hardware, real networks and real clients are unmeasured.
tags:
  - performance
  - capacity
  - load-test
  - networking
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L15-L36"
    title: Method and machine of the first run
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L110-L153"
    title: The 2026-12-23 results after interest and the server's walk
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L154-L188"
    title: The interest filter's effect
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L190-L211"
    title: Walk cost and what was not measured
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-23.csv
    title: The total rows of the 2026-12-23 runs
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L38-L48"
    title: The baseline before the changes
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L105-L106"
    title: Bots and server share one process
links:
  - rel: describes
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: describes
    to: interest-and-replication
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: describes
    to: world-tick
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: relates-to
    to: vox-bots
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: risk-player-caps-unmeasured
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Method

`tools/dev/loadtest.sh` with `vox-bots`, release build, bots and one world in one process on an AMD Ryzen AI 9 HX PRO 370 (24 logical CPUs, 57 GB RAM), Linux, 30 s a run, one run each.[^s1][^s2][^s7]

# Results, 2026-12-23

Server-decided movement, bots sending no view (every pose goes to everyone, the worst case):[^s2][^s5]

| Bots | Received per bot | Pose age p50 / p95 | Sim tick average / max | Fast tick average |
| --- | --- | --- | --- | --- |
| 16 | 811 kbit/s | 19.0 / 33.7 ms | 1.93 / 13.9 ms | 1.6 ms |
| 30 | 1,475 kbit/s | 20.1 / 34.8 ms | 2.12 / 14.6 ms | 2.6 ms |
| 50 | 2,423 kbit/s | 21.6 / 36.4 ms | 2.12 / 19.3 ms | 4.1 ms |
| 100 | 4,786 kbit/s | 26.3 / 41.4 ms | 2.08 / 36.4 ms | 9.9 ms |

No bot was dropped. The fast tick has 40 ms between ticks.[^s2]

With the desktop's 128 m view and bots within 40 m, each bot received 1,615 kbit/s at 50 and 3,087 at 100, with `--input off`.[^s3] On 2026-12-20, before interest, the figures were 2,910 and 5,783.[^s6]

The server's walk costs about 2.9 ms of each fast tick at 50 players on open ground, and 4.1 ms in a forest.[^s4]

# What it does not show

- Nothing above 100 bots, more than one world, or a real network.[^s4]
- Nothing on the production container.[^s2]
- Nothing about real clients drawing a crowd: these are bots with no graphics.[^s1]
- The bots' small flat floors do not load the light queues of a planet tile.[^s4]

So 100 is the limit of the sweep, not a proven capacity. See [the caps risk](../risks/risk-player-caps-unmeasured.md).[^s4]

[^s1]: [Method and machine of the first run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L15-L36)
[^s2]: [The 2026-12-23 results after interest and the server's walk](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L110-L153)
[^s3]: [The interest filter's effect](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L154-L188)
[^s4]: [Walk cost and what was not measured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L190-L211)
[^s5]: [The total rows of the 2026-12-23 runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-23.csv)
[^s6]: [The baseline before the changes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L38-L48)
[^s7]: [Bots and server share one process](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L105-L106)

## Related

- measures: [vox-server](../programs/vox-server.md)
- measures: [Interest and replication](../systems/interest-and-replication.md)
- measures: [World tick and governor](../systems/world-tick.md)
- relates-to: [vox-bots](../programs/vox-bots.md)
- supports: [Production player caps are estimates](../risks/risk-player-caps-unmeasured.md)
