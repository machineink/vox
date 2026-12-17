# Profiling builds

Two developer builds for finding where time goes. Both are opt-in Cargo features and are off by
default. Neither is in a release, the servers' image or any workflow. (The performance journal below is in every client.)

| Build | Feature | For | Looks at |
| --- | --- | --- | --- |
| Tracy | `vox-client --features tracy` | the desktop client's frames | Bevy's spans and frames, in the Tracy profiler |
| tokio-console | `vox-host`, `vox-server`, `vox-directory` `--features console` | the servers | the async tasks, live, in the `tokio-console` app |

## Tracy for the client

Build and run the client with the feature:

```bash
cargo run --release -p vox-client --features tracy
```

Start the Tracy profiler (its GUI, from the Tracy project) and connect it to the client. The client
waits for the GUI on port 8086 by default (`tracy-client-sys` reads `TRACY_PORT` to change it). Use a Tracy GUI from the same release as the client's Tracy code: `tracy-client-sys`
0.31 speaks protocol 83. A GUI from another release may not connect.

The feature turns on Bevy's `trace_tracy`, which includes Bevy's `trace` feature (its system,
render and task spans) and `debug`; the Tracy layer comes from `LogPlugin`. Memory tracking is
Bevy's separate `trace_tracy_memory` feature.

## tokio-console for the servers

The servers run on tokio. `tokio-console` shows their tasks and what each one waits on.

Console support needs tokio built with `--cfg tokio_unstable`. Set it on the command line for
each build, and give the build its own target folder: changing `RUSTFLAGS` rebuilds everything.

```bash
RUSTFLAGS="--cfg tokio_unstable" CARGO_TARGET_DIR=$HOME/.cache/voxtmp/target-console \
  cargo run -p vox-host --features console -- --listen 127.0.0.1:7790 --world limbo@7780
```

In another terminal, run the `tokio-console` app. It connects to the server at `127.0.0.1:6669`.
The console app is not part of this repository (install it from the tokio-console project).

- The server listens on `127.0.0.1:6669` only. That is the default of `console-subscriber`; do
  not set `TOKIO_CONSOLE_BIND` to an address other people can reach.
- Without `--cfg tokio_unstable` the build compiles, and the server then panics at start with a
  message saying tokio needs it. The cfg is not in `.cargo/config.toml` on purpose, so every
  other build of the workspace stays as it is.
- The same feature works for `vox-server` and `vox-directory`: `cargo run -p vox-server --features console -- ...`.
- Logging is unchanged: `RUST_LOG` still filters the log on stderr. The console layer gets all
  events, so `RUST_LOG` does not limit what the console shows.

## The performance journal (in every release)

Build with `--features system-names` to have the journal's spans name each Bevy system (`system:bevy_render::view::window::prepare_windows`); without it they are all `system` (the feature turns on Bevy's `debug`, which rebuilds every Bevy crate, so it is not in the release build until the CI cache can take it).

A capture (`VOX_PERF_CAPTURE=<s>`, the report screen's Capture performance, or the launcher's automatic
reports) writes `journal.jsonl` beside `capture.json` in the Vox folder, and a support bundle
carries it with the capture (`journal.jsonl`, at most 4 MiB unpacked, well under the 2 MiB file once
deflated). It is where the time went: one JSON object a line (`crates/vox-support/src/journal.rs`
lists the records).

- A `frame` line for every frame of the window: its time, the GPU time, the far-ring and mesh
  counters, each render pass's GPU and CPU time (`render/<pass>/elapsed_gpu`), and its 16 costliest
  spans (name, microseconds in total, calls, longest).
- The spans are Bevy's own (`trace`: every system, schedule, render stage and task), heard by a
  tracing layer (`bins/vox-client/src/journal.rs`) only while the window is open. The 24 slowest
  frames also keep a `slow` line with their spans in start order, by thread.
- A `sample` line each second: gauges of the machine and the game (`bins/vox-client/src/gauges.rs`).
  On Linux: CPU use (system and the game), clocks (average, lowest and highest core), CPU and GPU
  temperatures, GPU busy share, clocks, power and its cap, VRAM and GTT use, RAM and swap, pressure
  stalls (PSI), the battery's draw and whether it is discharging, the Deck's fan, threads and
  resident memory; and the game's own: fps, slowest frame, bytes and chunks in, far-ring
  and mesh backlogs, ring entities, mesh and image asset counts. A gauge the machine does not give
  is left out. Not read: draw calls and triangle counts (the renderer does not report them without a
  heavier diagnostic), network round-trip time (the link does not time one) and, off Linux, the
  system gauges.
- Where the player was: each `sample` also carries position, chunk, velocity and speed, the camera's
  turn and tilt, flying and grounded, the view the profile draws, the hour and the clouds; a frame
  over 33 ms writes a `slow` event with the world's id (a planet tile's id says the atlas cell), the
  position, chunk, speed and whether the player was on the ground. The summary groups slow frames by
  chunk.
- Read one with `tools/dev/journal_summary.py journal.jsonl` (or a bundle's `.zip`): the frame times,
  the spans by total and p99 time, the render passes, the far and mesh counters, and the worst frames.

What it costs. Spans exist only in a run started with `VOX_AUTO_REPORT=1` (the launcher's automatic
reports) or `VOX_PERF_CAPTURE`; any other run turns Bevy's span-heavy crates down to `warn`, so a
capture started from the menu in a plain run has frames and render passes but no spans.
`VOX_JOURNAL_SPANS=0` keeps them off in a run that would have them. With the spans on, the window's
frames carry the cost of recording them (a few milliseconds of CPU a frame on a 24-thread desktop,
more on four cores), so read a journal's frame times as slightly slower than the player's.

The servers are traced with tokio-console, not this journal.

## Not in production

Nothing in the release path turns these on. Checked at this commit:

- `deploy/docker/Dockerfile` builds the servers with `cargo build --release --locked -p vox-server -p vox-host -p vox-directory`. No `--features`, no `RUSTFLAGS`.
- `.github/workflows/servers.yml` builds the servers and the relay with no features and no `RUSTFLAGS`.
- `.github/workflows/steam.yml` builds `vox-client` with no features (its `steam` feature is not on
  by default either).
- No workflow passes `tracy`, `console` or `tokio_unstable`.

Keep it that way: do not add either feature to a workflow, the Dockerfile or a default `[features]` list.
