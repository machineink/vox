---
type: Decision
title: "Decision: Loading Work in 0.5.5 (G3) and How It Is Measured"
description: "G3 (0.5.5): the view leads a flight, a player's edit is relit and sent ahead of a fill's backlog (only when no whole relight is owed beside it), plants crossfade with VisibilityRange and reach 96 m on the desktop, an F3 overlay, per-world stream and light stats behind the world secret, opt-in Tracy and tokio-console; tools/dev/perf_bench.sh is the measure."
tags: [decision, performance, loading, light, streaming, plants, g3]
generated: { by: agent/mcp, at: "2026-12-08T02:56:33Z" }
status: stable
---

# Loading work in 0.5.5 (G3)

Epic `vox-0br`; notes `docs/releases/0.5.5.md`. Meshing off the main thread was already done before G3 (commit 97fbf671, `docs/design/load-performance.md`).

## Decisions
- **The view leads a flight.** Faster than a run (6.5 m/s) and with the world ready, the client's View centre is the body plus its horizontal velocity for 1 s, at most 2 chunks. Walking, arrivals, the editor's focus and watching are not led. No wire change: the server already streams nearest the centre first. Desktop asks 16 Mb/s (`far_kbps` 4000).
- **Edits' light first.** In `vox_core::light::LightQueue`, the next item is a single-cell edit unless a whole-chunk relight is owed in its 3x3 columns (it reads that light); an item in progress is never interrupted; one cell budget. An edit's chunk is marked lit as soon as nothing owes it and is sent from its own queue (16 a call, 32 a tick) ahead of the fills' sends. Light correctness first: settled with the sonnet writer and the lead at two decision points.
- **Plants crossfade.** `VisibilityRange` on every plant mesh: near fades out over 16-20 m while far fades in; far fades out over the last 8 m of 96 m (desktop; browser 40 m). The far size is always held because Bevy's range is 3D. Ground cover fades before its reach.
- **Seeing it:** F3 overlay (off by default); `/api/host/stats` behind the world secret and `/healthz`; `--features tracy` and `--features console` (with `--cfg tokio_unstable`), never in release builds (`docs/dev/profiling.md`).
- **Measuring it:** `tools/dev/perf_bench.sh` (load and fly passes on the landing tile). On the integrated-GPU dev machine fly frames over 33 ms fell from 294 to 190 of 900; loading time did not move there; the worst single frame is unexplained. The owner's 9800X3D/5080 numbers are owed from the playtest checklist.

## Related
- [Modularization rules](modularization-rules.md): G2, which these changes were placed by.
- [The playtest's plan](playtest-2026-12-06-plan.md)
