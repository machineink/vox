---
type: Decision
title: "The performance overlay is vox_hud, a separate crate"
description: "vox-client's F3 overlay is the vox_hud crate, a pinned git dependency; overlay.rs only fills its game rows."
generated: { by: agent/cli, at: "2026-12-10T02:13:26Z" }
status: stable
---

# The performance overlay is vox_hud, a separate crate

**Context.** 0.5.5 added an F3 text overlay in `vox-client` (`overlay.rs`). The owner asked for a fuller, game-style overlay (FPS, frame-time graph, lows, CPU, GPU, VRAM, memory breakdown) and had it built as its own crate, `vox_hud`, in the repository machineink/vox-hud.

**Decision.** `vox-client` takes `vox_hud` as a workspace git dependency pinned to a commit. The overlay is the only F3 panel: `overlay.rs` now just fills its game rows (mesh, incoming, link, far backlog) from `perf.rs`'s last second through `PerfHudExtras`. It starts compact for players and is left out for watchers, frame-log runs and `VOX_SCREENSHOT` runs, so measurements and pictures stay comparable.

**Consequences.** The overlay changes in its own repository; bumping the pinned `rev` brings changes in. machineink/vox-hud must use SHA-1 objects: cargo cannot fetch a SHA-256 repository (it was re-created as SHA-1 on 2026-12-09 for this). If that repository goes private, CI needs access to fetch it.

# Related Concepts
- [Current State of main (as of 2026-12-06)](../status/current-state.md): the release that shipped it
