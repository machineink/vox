---
type: Status
title: "Frame Times for the Top-down Camera, 2026-12-19 (Radeon 890M)"
description: "Measured on an AMD Radeon 890M: the Diablo camera with the far field off halves the planet's frame (28.1 to 14.0 ms) though the rings are never on screen, and High quality's post and MSAA cost about 14 ms per frame at 1080p (the frame is GPU-bound and scales with pixels)."
tags: [status, performance, measurement, rendering, camera, top-down, far-field, shadows, post-processing]
generated: { by: agent/mcp, at: "2026-12-20T01:04:54Z" }
status: stable
stale_after: 2027-03-20
---

# Frame times for the top-down camera (2026-12-19)

Full write-up: `docs/design/audit-2026-12-19-engine-rendering.md` section 4. Main at `c9a8c530`, release build.

## How
AMD Radeon 890M (RADV, Mesa 26.3.2, Vulkan), 24 threads, Linux, window 1280x720 unless noted. The real client in measurement mode (`VOX_FRAME_LOG`, `bins/vox-client/src/measure.rs`): vsync off, 8 s warm-up, 600 frames. Worlds: islands, sea, yard (`vox-server --seed data/levels/<level>.json --no-snapshots --trust-moves`); Home's landing tile and the generated Town (`vox-host --world home@7981 --world town@7987 --trust-moves`). Camera through `VOX_MEASURE_DO`: `camera:diablo;zoom:13` or `zoom:45`, or first person `look:0:-3`. Configs: `--quality high|low`, `--detail browser --quality medium`, `VOX_FAR_FAR=0`, `VOX_FAR_VIEW_M=64`, `VOX_FAR_CLOUD_SHADOWS=0`, and the window size by `VOX_SCREENSHOT_SIZE`. One run each; Home's light follows the wall clock, so its runs carry noise of a few ms.

## Findings
| What | Numbers (frame ms median) |
| --- | --- |
| Far rings, Home, Diablo zoom 13, High | 28.1 with rings, 14.0 with `VOX_FAR_FAR=0`; main opaque GPU 11.6 to 2.1 ms. The camera cannot see them; the client sets no projection (Bevy's 1000 m far plane), so buried ring boxes in the frustum are likely still drawn (inference) |
| Rings on hand-built levels | islands, sea, town: within about 0.6 ms |
| High vs Low at 720p, Diablo 13 | islands 16.5 / 7.6, sea 17.7 / 8.0, town 8.5 / 4.0, yard 7.7 / 4.7 |
| Window re-test, islands, Diablo 13 | High 29.3 at 1920x1080, 9.5 at 320x240; Low 11.3 and 5.3. At 1080p High costs 18 ms more than Low, 0.7 ms of it in the main opaque pass: about 14 ms is per-pixel post and MSAA, about 4 ms resolution-independent (likely the shadow cascades) |
| First person vs Diablo 13, High | yard 16.6 / 7.7, islands 18.7 / 16.5, sea 21.5 / 17.7, town 9.1 / 8.5 |
| Cloud-shadow material churn | no visible effect (town 8.46 vs 8.00; Home noise larger) |
| Browser profile, run natively | 8 to 13 ms on these levels (not a wasm number) |

Threads (islands High): render 36 %, main 18 %, compute about 15 % each; none saturated.

## What this changes
The long-held "CPU-bound, GPU nearly idle" reading holds only for the main opaque pass; on an integrated GPU the frame is GPU-bound in untimed passes. Traps found: `--render-scale` is ignored in measurement mode (`bins/vox-client/src/lib.rs:287-289`), `VOX_PERF_CAPTURE` alone runs with vsync on (`lib.rs:309`), and the frame log times only three GPU passes (`bins/vox-client/src/perf.rs:33`).

Not measured: wasm frame times, many characters on screen, the server under many players.

# Related Concepts
- [Engine and Rendering Audit (2026-12-19): A Top-down MORPG Built Like a MUD](engine-rendering-audit-2026-12-19.md): The audit these numbers were taken for; its recommendations are epic vox-p2k.
- [Render Hot Path: Measured Meshing Costs and Follow-ups (2026-11-27)](render-hot-path.md): The earlier meshing measurements; this adds whole-frame and per-pixel numbers.
