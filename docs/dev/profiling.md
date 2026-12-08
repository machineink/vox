# Profiling builds

Two developer builds for finding where time goes. Both are opt-in Cargo features and are off by
default. Neither is in a release, the servers' image or any workflow.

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

## Not in production

Nothing in the release path turns these on. Checked at this commit:

- `deploy/docker/Dockerfile` builds the servers with `cargo build --release --locked -p vox-server -p vox-host -p vox-directory`. No `--features`, no `RUSTFLAGS`.
- `.github/workflows/servers.yml` builds the servers and the relay with no features and no `RUSTFLAGS`.
- `.github/workflows/steam.yml` builds `vox-client` with no features (its `steam` feature is not on
  by default either).
- No workflow passes `tracy`, `console` or `tokio_unstable`.

Keep it that way: do not add either feature to a workflow, the Dockerfile or a default `[features]` list.
