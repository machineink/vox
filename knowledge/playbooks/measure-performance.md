---
type: Playbook
id: measure-performance
title: Measure performance
description: loadtest.sh measures server cost with bots; perf_bench, topdown_bench and far_bench measure frame times with the real client, which needs a display and a GPU.
tags:
  - playbook
  - performance
  - measurement
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/loadtest.sh#L1-L31"
    title: Load test
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/perf_bench.sh#L1-L13"
    title: Loading and flying
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/topdown_bench.sh#L1-L20"
    title: Top-down camera bench
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/far_bench.sh#L1-L13"
    title: Far field bench
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L17-L40"
    title: How a baseline was recorded
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/framegen_bench.sh#L1-L12"
    title: Frame generation bench
links:
  - rel: relates-to
    to: player-capacity
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: topdown-frame-times
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-bots
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-player-caps-unmeasured
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Pick the tool

| Question | Command | Needs |
| --- | --- | --- |
| What do many players cost the server? | `tools/dev/loadtest.sh --sweep "16 30 50 100" --secs 30` | nothing[^s1] |
| Loading and flying on Home | `tools/dev/perf_bench.sh [out] [label]` | display[^s2] |
| Top-down camera frame times | `tools/dev/topdown_bench.sh [out] [views]` | display, GPU[^s3] |
| Far field: off, rings, ray march | `tools/dev/far_bench.sh [out] [views]` | display, GPU[^s4] |
| Frame generation on and off | `tools/dev/framegen_bench.sh [out] [label]` | display[^s6] |

# Steps

1. Note the machine, date, commit and load average (`uptime`) before and after. One run on a busy machine is noise.[^s5]
2. For server load, add `--view-radius-m 128` to send what a desktop client sends. Without it every pose goes to every bot, the worst case.[^s1]
3. For movement cost use `--input shadow` or `authoritative`. The bots' `walk_diverge_max_m` is not the gate; that needs a real client ([walk gate](accept-the-m1-quest.md)).[^s1]
4. Run the same commands before and after a change, with a label for each.[^s2]
5. Record results in a measurement note or a file in `docs/design/`, with what was not measured.[^s5]

# It worked if

`loadtest.sh` exits 0 (no bot dropped, no world warning).[^s1] The benches write a CSV and a summary per run.[^s2][^s4]

`far_bench.sh` writes to `/tmp/far_bench` by default; give it another folder to avoid filling a tmpfs. A software renderer says nothing about a real GPU.[^s4]

[^s1]: [Load test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/loadtest.sh#L1-L31)
[^s2]: [Loading and flying](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/perf_bench.sh#L1-L13)
[^s3]: [Top-down camera bench](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/topdown_bench.sh#L1-L20)
[^s4]: [Far field bench](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/far_bench.sh#L1-L13)
[^s5]: [How a baseline was recorded](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L17-L40)
[^s6]: [Frame generation bench](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/framegen_bench.sh#L1-L12)

## Related

- relates-to: [Player capacity with bots](../measurements/player-capacity.md)
- relates-to: [Frame times in the view from above](../measurements/topdown-frame-times.md)
- relates-to: [vox-bots](../programs/vox-bots.md)
- relates-to: [Far field](../systems/far-field.md)
- relates-to: [Production player caps are estimates](../risks/risk-player-caps-unmeasured.md)
