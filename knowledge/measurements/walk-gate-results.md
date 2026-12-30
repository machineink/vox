---
type: Measurement
id: walk-gate-results
title: Walk gate results
description: "How far the server's walk drifted from the real client's, by release: 2.93 m before 0.9.0, mostly under 0.05 m at 0.9.0, and 0.0000 m in 10 scripted runs at 0.9.2."
tags:
  - movement
  - testing
  - networking
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L272"
    title: The real-client gate runs
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L1-L17"
    title: What the gate script does and its pass mark
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L26-L33"
    title: The 0.9.2 gate and known issues
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L14-L30"
    title: "0.9.3 movement fixes and known issues"
links:
  - rel: describes
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: describes
    to: client-prediction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: measures
  - rel: relates-to
    to: accept-the-m1-quest
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Method

`tools/dev/walk_gate.sh` starts a local host with the server's walk in shadow mode, joins Home with the real client as a guest, and keeps the worst difference. It passes below 0.05 m with no reseed. A run with no pose measured says nothing.[^s2] The recorded runs pressed keys by script for 150 s a run on one machine.[^s1]

# Results on Home

| Date, release | Result |
| --- | --- |
| 2026-12-23, before 0.9.0 | Failed: worst 2.93 m, up to 3 reseeds[^s1] |
| 2026-12-25, 0.9.0 | 14 of 18 runs at 0.0003 to 0.044 m; 4 at 0.053 to 0.054 m with one correction. The owner accepted this[^s1] |
| 2026-12-28, 0.9.2 | 10 of 10 at 0.0000 m, no reseed, correction or dropped command; 3,191 to 3,910 poses a run[^s1][^s3] |

At 0.9.0 the town gave 0, 0 and 0.048 m.[^s1]

# With the server in charge

| Release | Signed-in client crossing worlds |
| --- | --- |
| 0.9.0 | worst 0.15 m, no snap[^s1] |
| 0.9.2 | 7 runs, no snap, worst 0.075 m arriving in orbit, with 10 to 12 commands dropped there[^s1] |
| 0.9.1 on one side or both | 3 of 4 runs had one snap; the logged one was 28 m, cause not traced[^s1] |

Bots sharing courses differed by 0.25 m on 0.9.1 and 0 on 0.9.2.[^s1]

# What it does not show

No person at the keys, no real network, no second machine.[^s1] No gate figures are recorded for 0.9.3, which changed how knock-backs and first steps on arrival are handled.[^s4][^s1] At 0.9.3 a step or two is still, rarely, lost on arriving, and players on a neighbouring tile can still nudge you out of step.[^s4]

[^s1]: [The real-client gate runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L272)
[^s2]: [What the gate script does and its pass mark](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L1-L17)
[^s3]: [The 0.9.2 gate and known issues](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L26-L33)
[^s4]: [0.9.3 movement fixes and known issues](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L14-L30)

## Related

- measures: [Server-authoritative movement](../systems/authoritative-movement.md)
- measures: [Client prediction](../systems/client-prediction.md)
- relates-to: [Run the quest acceptance and the walk gate](../playbooks/accept-the-m1-quest.md)
- supports: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
