---
type: Program
id: vox-bots
title: vox-bots
description: "A headless load tester: bots join a Vox world, walk, send poses at 30 Hz, and a table and CSV report what that load costs."
tags:
  - tools
  - load-test
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/main.rs#L1-L49"
    title: Module doc and usage
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/main.rs#L50-L72"
    title: Pose size, rate and spread limits
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/main.rs#L610-L706"
    title: Flags and the in-process world
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/input.rs#L1-L10"
    title: What the input modes' divergence figure means
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/loadtest.sh#L1-L14"
    title: The wrapper script
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/Cargo.toml
    title: Dependencies
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L31-L33"
    title: The load baseline taken with the bots
links:
  - rel: depends-on
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
---

# What it is for

`vox-bots` measures what a number of players costs a world. Each bot joins, walks at random inside a square, sends a `Pose` 30 times a second like the real client, and counts what the world sends back. It prints one row per interval and a total, and can write the same as CSV.[^s1][^s5]

Without `--world` it starts a `vox-server` in its own process on a flat floor, and reads that world's tick times. With `--world <ws url>` it only drives bots, and the server columns stay blank.[^s1] It depends on `vox-core`, `vox-server` and `vox-art` (for the seeded random walk).[^s6]

# Running it

`tools/dev/loadtest.sh --players N --secs S` builds a release and runs it. `--sweep "16 30 50 100"` runs each size in turn.[^s5]

| Flag | Meaning |
| --- | --- |
| `--bots` | 1 to 2000, default 8 |
| `--seconds` | time measured, default 30 |
| `--spread-m` | half-side of the square, default 40 m, at most 60 m |
| `--view-radius-m` | send a view as a desktop client does; without it the world sends every pose, the worst case |
| `--input off\|shadow\|authoritative` | signed-in bots also send move commands to a world that checks them |
| `--shadow-walk on\|off` | compare cost with the server's shadow walk on or off |

[^s1][^s2][^s3][^s5]

The input modes work only with the in-process world, because the bots sign their own tokens.[^s3]

# Exit status

0 only if no bot was dropped and the in-process world logged no warning. A lost reliable message to a slow client shows up only as a warning.[^s1]

# What it does not prove

`walk_diverge_max_m` from the bots is a load figure. The bots model the server with its own movement step, so it is not the check for turning on server-decided movement. That needs a real client.[^s4] The sim times cover the tick only, not message handling or pose relay, as the load baseline notes.[^s7]

[^s1]: [Module doc and usage](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/main.rs#L1-L49)
[^s2]: [Pose size, rate and spread limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/main.rs#L50-L72)
[^s3]: [Flags and the in-process world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/main.rs#L610-L706)
[^s4]: [What the input modes' divergence figure means](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/src/input.rs#L1-L10)
[^s5]: [The wrapper script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/loadtest.sh#L1-L14)
[^s6]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/Cargo.toml)
[^s7]: [The load baseline taken with the bots](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L31-L33)

## Related

- depends-on: [vox-server](vox-server.md)
- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-art](../crates/vox-art.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
