---
type: Analysis
title: "Player Capacity: Measured with Bots (2026-12-23), and the First Estimate"
description: "Load-tested with bots on one laptop after M1: 100 in one world with none dropped and a 2 to 3 ms simulation tick, about 1.6 Mbit/s a client at 50 and 3.1 at 100 with poses sent by interest; the production container, a real network and real clients are not measured, so the 2026-11-28 arithmetic (10 to 20 across the live site) still stands there."
tags: [status, analysis, scaling, performance, vox-server, networking]
generated: { by: agent/cli, at: "2026-12-27T15:18:58Z" }
status: draft
stale_after: 2027-01-28
---

# Player Capacity: An Estimate from the Code (2026-11-28)

The first sections are arithmetic from the code on 2026-11-28; the measured numbers are next.

## Measured (2026-12-23, after M1)
`tools/dev/loadtest.sh` (`bins/vox-bots`), bots and world in one process on one AMD laptop, over loopback, 30 s a run; `docs/design/load-test-2026-12-20.md` has the tables.

- **100 bots in one world: none dropped,** simulation tick 2 to 3 ms on average (39 ms at most) of its 100 ms, no server warning. That is the sweep's limit, not the world's.
- **Poses go by interest** (`vox-p2k.14`, `world/replicate.rs`) on a 25 Hz fast tick: with the desktop's 128 m view and bots within 40 m, each bot receives 1.6 Mbit/s at 50 and 3.1 Mbit/s at 100, where it was 2.9 and 5.8 before.
- **The price is pose age:** about 17 to 21 ms at the median (the wait for the fast tick), under 1 ms before.
- **The server's own walk** (`--authoritative-moves`, on by default since 0.9.0, or `--shadow-walk`, off by default) costs 3 to 4 ms of each 40 ms fast tick at 50 players.
- **Not measured:** the production container (a quarter of a vCPU), a real network, real clients drawing the crowd, several busy worlds in one host. The live site's estimate below still stands on arithmetic.

## Update (2026-12-19, before M1)
Re-read for `status/engine-rendering-audit-2026-12-19`: poses are still relayed to every other player and watcher with no interest filter (now at `bins/vox-server/src/world/message.rs:312`), and there is still no load tester. The follow-ups are `vox-p2k.3` (bot load tester, with `vox-6iq.1.17`) and `vox-p2k.14` (poses by interest, with `vox-6iq.1.16`). The line numbers below are from 2026-11-28.

## As built
About **25 to 40 players in one world on a full core**, and about **10 to 20 across the whole live site** on the container the hosting design calls for.

The configured cap is 100 a world (`max_players`, `bins/vox-server/src/lib.rs:178`), but pose relay runs out first. A pose is about 233 bytes, sent 30 times a second (`POSE_HZ`, `crates/vox-world/src/proto.rs:23`; about 7 KB/s a player, `proto.rs:330`). The server relays each accepted pose to every other player and watcher in the world with no distance filter (`broadcast`, `bins/vox-server/src/world.rs:390`, called from the `Pose` arm near `:2064`). Cost grows with the square of the player count, on the one thread that owns the world:

| Players in one world | Each client receives | Server sends | Sends a second |
|---|---|---|---|
| 16 | 105 KB/s | 13 Mbit/s | 7,200 |
| 30 | 203 KB/s | 49 Mbit/s | 26,100 |
| 50 | 343 KB/s | 137 Mbit/s | 73,500 |
| 100 | 693 KB/s | 554 Mbit/s | 297,000 |

## Other limits, in the order they are likely to bite
- **The production box:** a "basic" Cloudflare container (a quarter of a vCPU, 1 GiB) holds the directory and every running world (`docs/design/cloudflare-hosting.md:53`, `:187`).
- **Join bursts:** each player's chunk stream defaults to 1 MB/s (`DEFAULT_KBPS`, `bins/vox-server/src/interest.rs`), so 30 arriving together ask for 30 MB/s.
- **The browser:** each visible player is a rigged, animated model; 40 to 60 on screen is a guess at the client's limit, unmeasured.
- **Voice** is not a limit: 8 KB/s a speaker, nearby only (16 m), though the audience is found by scanning every player for each packet.
- **The directory** is not a limit: worlds report to it once a minute.

## Where it could go
- **150 to 300 a world on a core** with poses sent by interest: only to players within view, at a lower rate with distance (`vox-6iq.1.16`). Edits and chunks are already filtered this way (`interest.rs`).
- **Thousands on one map:** an atlas is a grid of 256 m tiles, each its own world on its own thread, so a multi-core host spreads players across tiles. One crowded tile still has the per-world limit, and neighbours' border forwarding (ADR 0005, `docs/design/gateway.md`) adds cost per hop.

## What would change these numbers
A measured bot run (`vox-6iq.1.17`); a larger container; a smaller or delta-coded pose; a per-world thread budget in `vox-host`.

Related: `status/project-audit-2026-11-28`, `architecture/chunk-streaming-design`, `architecture/world-scaling-design`.

# Related Concepts
- [Plan (proposed): Scaling vox.fail in Production](../architecture/production-scaling-plan.md): The four-step plan to raise these numbers on vox.fail, with costs.
