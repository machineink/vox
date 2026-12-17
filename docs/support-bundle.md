# The support bundle

What a report is, file by file: one zip, made by the client or the launcher when the player sends
or saves a report, read by a person or an AI that debugs it. This page is the contract between the
code that makes a bundle (`crates/vox-support`, the client and the launcher), the code that keeps
it (the edge Worker's `apps/edge/src/support.ts` and the directory's `support` module) and
whoever reads it (the moderator's reader, `tools/dev/journal_summary.py`, and the MCP tools to
come). The design is in [design/support-bundles.md](design/support-bundles.md); the performance
journal's how and why is in [dev/profiling.md](dev/profiling.md).

Names, folders, tokens and addresses are scrubbed from every text before it goes in
(`vox_support::scrub`), and the journal is scrubbed again as a whole when the bundle is built.

## The zip

One file, at most 2 MiB (`bundle::MAX_FILE`), at most 8 MiB unpacked (`MAX_UNPACKED`) and 16
entries (`MAX_ENTRIES`). Deflate only, one fixed time on every entry, so the same input makes the
same bytes. Entry names are fixed: any other name is refused by the Worker and the reader
(`bundle::allowed_name`, `apps/edge/src/support.ts` `FIXED_NAMES`; a test keeps them in step).

| Entry | Cap (unpacked) | What it is |
| --- | --- | --- |
| `manifest.json` | 16 KiB | The build (version, commit, protocol, target, profile, whether it is the Steam build), the machine (OS, architecture, CPU count), how the last run ended (`last_exit`), when it started and when the bundle was made. Always there. |
| `summary.txt` | 8 KiB | The same, as a few lines for a person. |
| `log.txt`, `log.prev.txt` | 256 KiB each | The end of the game's log, and of the run before it. Whole lines. Dropped first when the bundle is too big. |
| `crash/<time>.json` | 64 KiB each, the newest three | A crash record: the panic or signal, the backtrace with module and offset, the log tail at that moment. |
| `perf.json` | 256 KiB | The session's performance record: each second's frame and link numbers, and events (`vox_support::perf`). |
| `capture.json` | 64 KiB | A timed performance capture: the run's numbers, the frame histogram and the worst frames, with the device (`vox_support::capture`). |
| `journal.jsonl` | 4 MiB | The capture's journal, below. Only in a bundle that has a `capture.json`; the first thing dropped when the zip would be over 2 MiB. |
| `flags.txt` | 8 KiB | A server's command-line flags, secrets removed. Only in a server's bundle. |

The launcher makes the bundle (the game has no report screen of its own and sends nothing itself;
`vox-client --support-bundle <file>` writes the same zip by hand): it reads the game's Vox folder
(`VOX_HOME`) after the run.

## `journal.jsonl`

One JSON object a line; `k` is the kind. Schema 1 (`vox_support::journal::SCHEMA`). The first line is
always `meta`; a line of an unknown kind makes the whole file refused. It is written only while a
capture runs (30 s, started by `VOX_PERF_CAPTURE`, or 60 s after the world settles when the
launcher asks with `VOX_AUTO_REPORT=1`: its "Send reports automatically" switch, or "Capture
performance on next launch", both on its Diagnostics page).

| `k` | How many | Fields |
| --- | --- | --- |
| `meta` | 1 | `schema`, `started_by` (`menu`, `env`, `auto`), `device` (as `capture.json`), `world`, `spans` (whether Bevy's spans were on). |
| `system` | 1 | The machine, at the start: `os` (family, `name`, `id`, `version`, `variant`, `build`, `kernel`, `session`, `desktop`, `wayland`, `gamescope`), `cpu` (`model`, `logical`, `cores`, `governor`, `max_mhz`, `min_mhz`), `memory` (`ram_mb`, `swap_mb`, `zram`, `overcommit`, `swappiness`), `gpu` (`name`, `vendor`, `device`, `type`, `backend`, `driver`, `driver_info`, `limits`, `features`, `vram_total_mb`, `gtt_total_mb`), `display` (`window`, `ui_scale`, `monitors`), `power` (`supplies`: batteries with `status` and `capacity_pct`, mains with `online`; `profile`), `versions` (`game`, `bevy`, `protocol`), `locale`, `env`. |
| `memory` | 3 | At the `start`, `mid` and `end` of the window (`at`, `t` seconds): `process` (`rss_mb`, `peak_mb`, `anon_mb`, `file_mb`, `shmem_mb`, `swap_mb`, `virtual_mb`), `heap` (the game's counted allocations: `live_mb`, `allocs`, `frees`), `assets` (`images`: `count`, `mb`, `by_format` as `[format, count, mb]`; `meshes`: `count`, `gpu_only` (chunk meshes that live only on the GPU), `vertices`, `cpu_mb`), `vram` (`used_mb`, `total_mb`, `gtt_used_mb`, from the amdgpu driver where it has them), `gpu_allocator` (`allocated_mb`, `reserved_mb`, `blocks`, `allocations`, where the backend reports them: Vulkan and Direct3D 12). |
| `textures` | 1, at the end | `images`: the 40 largest as `[name, w, h, layers, format, mips, mb]` (`images_cols` names the columns); `meshes`: the 20 largest the game still holds on the CPU as `[name, vertices, mb]`. |
| `allocator` | 1, at the end | The GPU allocator's `totals`, `blocks_mb` and its 30 largest groups of allocations by name as `[name, count, mb]` (Bevy's mesh slabs, textures, shadow maps, render targets). Absent where the backend gives no report. |
| `frame` | one a frame | `n`, `t`, `ms`, `gpu`, the far and mesh counters, `p` the render passes' times `[[path, ms], ..]`, `s` the costliest spans `[[name, us, count, max_us], ..]`. Stops at 3 MB; `end` says so. |
| `sample` | one a second | `t` and `g`, an object of gauges: the machine's (`cpu_system_pct`, `cpu_process_pct`, `rss_mb`, `rss_peak_mb`, `heap_mb`, `heap_peak_mb`, `allocs_s`, `frees_s`, `threads`, `ram_used_mb`, `swap_used_mb`, `psi_*`, `cpu_mhz_*`, `cpu_temp_c`, `fan_rpm`, `gpu_busy_pct`, `vram_used_mb`, `gtt_used_mb`, `gpu_mhz`, `gpu_mem_mhz`, `gpu_temp_c`, `gpu_power_w`, `gpu_power_cap_w`, battery and AC) and the game's own (`fps`, `frame_ms_max`, `net_in_kb`, `chunks_in`, the far and mesh backlogs and counts, `mesh_assets`, `image_assets`) and where the player was (`pos_x`, `pos_y`, `pos_z`, `chunk_x`, `chunk_z`, `vel_*`, `speed`, `cam_yaw`, `cam_pitch`, `flying`, `grounded`, `view_m`, `lod_rings`, `hour`, `clouds`). A gauge the machine does not give is left out. |
| `event` | up to 200 | `n` (frame), `what`, `detail`. `slow` events say where a frame over 33 ms happened: the world's id (a planet tile's id says its atlas cell), position, chunk, speed, whether the player was on the ground. |
| `slow` | the 24 slowest frames | `n`, `ms`, `tree`: `[[thread, name, start_us, dur_us], ..]` in start order. |
| `end` | 1 | `frames`, `spans`, `truncated`. |

`python3 tools/dev/journal_summary.py journal.jsonl` prints all of it: the machine, memory over the
run, the largest images and GPU allocations, spans, render passes, gauges and what they correlate
with, and slow frames by place.

## The upload

`POST <base>/api/support`, body the zip, `Content-Type: application/zip`; vox.fail answers with an
id (`S-` and eight Crockford base32 letters). It needs no sign-in: a player is never sent to a
browser to finish a report, and the launcher's automatic reports (`VOX_AUTO_REPORT=1`) send on their
own when the game stops. The launcher shows the id and a link where the player can add a note.

## What is not built yet

These belong to the server side (the "Tie support bundles to users with MCP access" work), and the
bundle is made so they can be added without changing it:

- **Ownership (done, 0.8.4).** A report sent while signed in carries the account that sent it: the
  launcher sends its device credential as `Authorization: Bearer`, the Worker passes it to the
  directory's admit check (`/api/support/admit`), which records the account's id with the bundle's id.
  Signed out, the bundle is a guest's. The game sends nothing itself, so no report is a guest's
  while signed in.
- **Reading and deleting through MCP.** Tools on the vox MCP server for a person's own bundles
  (list, read an entry, summarise with the journal summary, delete) and, for the witness, a way to
  fetch a bundle by id. The reader to use is `bundle::read` (`crates/vox-support`), which checks
  every cap above; `tools/dev/support_fetch.sh` reads one from the private bucket today.
- **Retention.** Deleting a bundle after an age, past a count per account and past a total size.
  The numbers are for the server's owner to set; nothing in a bundle depends on them.
