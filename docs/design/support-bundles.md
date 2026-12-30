# Design: support bundles

Status: **proposed** · 2026-12-02, on the branch for 0.4.0. Nothing here is built. A lead turns each
step in section 11 into a bead for `vox-writer` (see [AGENTS.md](../../AGENTS.md), "Models and
subagents"). Numbers marked **proposed** are starting points, not measurements. Items marked **owner**
need a decision from the owner before the step that depends on them starts.

Related: [launcher.md](launcher.md) (the launcher and its "Report this" button),
[cloudflare-hosting.md](cloudflare-hosting.md) (the edge, the container, Litestream, R2),
[content-packs.md](content-packs.md) and [signed-packs.md](signed-packs.md) (what a bundle names, and the
zip limits the directory already applies).

## Summary

When the desktop client crashes today, we get what the player can copy by hand. Issue #83 is the
example: a Windows player's client panicked in `bevy_audio` (`UnrecognizedFormat`) at every start.
The report was three lines of `vox.log` pasted into the site's Report form. It had no game version,
no operating system, no GPU and no backtrace. The cause was found anyway and fixed in `d0e0d6e`, but
only because the panic message named the file. The next crash will not.

A **support bundle** is one small zip a player can make after a crash, or at any time, that holds what
we need to debug it: the build, the machine, the crash with a backtrace, the end of the logs and the
settings. It is built on the player's machine, shown to them before anything leaves it, and can always
be saved to a file. If they agree, it is sent to a private store; the public GitHub issue carries
only a short id.

Four rules hold the design together:

1. **The player sees the list and says yes.** Nothing leaves the machine on its own, and the
   "Save to file" path never needs the network.
2. **Allow-lists, not deny-lists.** The bundle holds named fields and named files. A new setting
   or log line is not in it until someone adds it on purpose.
3. **Private by default.** A bundle is never put in a public issue. Reports carry its id only.
4. **Small and boring.** One zip, a fixed list of files, a size cap, no executable content.

## 1. What exists today

Read before this design was written; each line says what is there and what is missing.

- **The desktop log** (`bins/vox-client/src/applog.rs`). `vox.log` and `vox.prev.log` live in the
  Vox folder (`applog.rs:1-15`): `VOX_HOME`, then `--data-dir`, then the program's folder if it is
  writable and not a managed install, then `%APPDATA%\Vox`, `~/Library/Application Support/Vox` or
  the XDG folder (`choose_dir`, `applog.rs:55-85`). The log has an 8 MB cap (`applog.rs:23`) and
  every line is written through without buffering (`applog.rs:133`). `open_in` moves the last
  run's log to `vox.prev.log` (`applog.rs:181-185`).
- **Its panic hook** (`applog.rs:210-222`) writes each line of `info.to_string()` as `PANIC <line>`,
  then runs the previous hook. That is the message and the location. It writes no backtrace, no
  build, no operating system and no thread name. The previous hook prints to stderr, which a
  Windows release does not have (`applog.rs:3-5`).
- **Only some output reaches the log.** `applog::init` sets the logger for `vox_world::note!` and the
  panic hook, and nothing else (`applog.rs:210-223`). Nothing in that file routes Bevy's own
  `tracing` output to `vox.log`. Bevy's renderer logs a lost GPU device with `bevy_log::error!`
  (`bevy_render-0.20.1/src/error_handler.rs:134-135`), so on Windows that message is likely to be
  nowhere. Unverified: I did not run a lost-device case.
- **The log names the player's folder.** `applog::init` ends with `note!("[log] {}", …vox.log)`
  (`applog.rs:223`): the full path, which on Windows holds the user name.
- **The launcher** (`bins/vox-launcher/src/game.rs`). It runs the game with piped stdout and stderr,
  keeps 500 lines (`game.rs:21`), and reports the exit code, "no code means a signal ended it"
  (`game.rs:113-116`). `game_log_tail` returns the last 200 lines of `vox.log`
  (`game.rs:27`, `game.rs:265`; `bins/vox-launcher/src/lib.rs:507-520`). Its `scrub` cuts query
  strings from URLs and control characters (`lib.rs:72-88`); it does not touch file paths. The
  "Report this" button opens `/?report=bug` on the site (`lib.rs:492-495`,
  `apps/launcher/src/Play.tsx:169`, `:227`). It sends no log.
- **The Report form** (`apps/site/src/components/ReportDialog.tsx`,
  `apps/site/src/report/context.ts`). The page collects the address (secrets cut out), the
  browser's user agent, the screen, the time, the site build, the world, the player's position and
  the last 20 console errors of 300 characters each (`context.ts:92-94`, `context.ts:177-194`).
  The reporter sees it before sending.
- **The directory** (`bins/vox-directory/src/reports.rs`). `POST /api/report` files a **public**
  GitHub issue. Limits: title 120, description 4000, one field 2000, 8000 characters in all
  (`reports.rs:44-50`). Text is cleaned, fenced and defused (`reports.rs:154-190`). Rate limits are
  per address, per account and for everyone (`reports.rs:286-292`). There is no attachment. This
  follows the decision `decisions/alpha-reports-to-github` (in the project's knowledge base, which the lead
  reads; not read for this note).
- **The browser client.** `bins/vox-client` sets no panic hook of its own for the browser. Bevy's
  `PanicHandlerPlugin`, part of `DefaultPlugins` (`lib.rs:226`), sets `console_error_panic_hook`
  on wasm when its `web` feature is on (`bevy_app-0.20.1/src/panic_handler.rs:36-52`). So a
  panic there goes to the browser console and, through `captureErrors`, into the page's ring of
  recent errors (`context.ts:107-155`). Whether `web` is on in our build is unverified.
- **The servers.** `vox-server` and `vox-host` write to stderr; in the container,
  `deploy/docker/start.sh` runs Litestream, which runs `vox-supervise`, which runs the directory and
  `vox-host`. Litestream replicates every `*.db` under `VOX_DATA` to R2
  (`deploy/docker/litestream.yml:12-20`) and the disk starts empty on each container start
  (`start.sh:3-4`). The servers do not hold the R2 keys (`vox-supervise:15`). A grep of
  `bins/vox-server`, `vox-host` and `vox-directory` finds `catch_unwind` in one place
  (`vox-server/src/world.rs:3676`) and no `set_hook`.
- **Release builds.** `[profile.release]` sets only `codegen-units = 16` (`Cargo.toml:50-51`).
  Only `wasm-release` sets `strip = true` (`Cargo.toml:54-59`). Desktop clients are built with
  `cargo build --release --locked -p vox-client` (`.github/workflows/steam.yml:68`, `:104`,
  `:133-134`). `bins/vox-client` has no `build.rs`, so the binary does not know its git commit. The
  site does: `VOX_BUILD` or `GITHUB_SHA` (`apps/site/build.ts:21`). What symbols the default
  release profile leaves in the binary on each target is unverified and step S1 measures it.
- **The edge** (`apps/edge/src/worker.ts`). It passes `/api/`, `/auth/` and `/w/` to the container
  (`worker.ts:59`), refuses `/api/world/` and `/api/host/` from outside (`worker.ts:61-64`), and
  holds two R2 buckets, both only read: `DL` and `PACKS` (`apps/edge/wrangler.jsonc`, `r2_buckets`).

## 2. What a bundle holds

One zip. The files are fixed; a bundle never holds anything else.

| File | What it holds | Proposed cap |
| --- | --- | --- |
| `manifest.json` | the fields below; always the first entry | 16 KiB |
| `summary.txt` | the same facts as plain text, for a person | 8 KiB |
| `crash/<n>.json` | one record per crash since the last send (panic, signal or device loss) | 64 KiB each, last 3 |
| `log.txt`, `log.prev.txt` | the end of `vox.log` and `vox.prev.log`, scrubbed | 256 KiB each (the launcher already reads 256 KiB, `game.rs:25`) |
| `perf.json` | the performance and session record (`vox_support::perf`), from `perf.json` in the player's folder; client and launcher bundles only | 256 KiB (`PERF_CAP`), left out whole if over |
| `capture.json` | a performance capture (`vox_support::capture`), from `capture.json` in the player's folder, when the player made one; client and launcher bundles only | 64 KiB (`CAPTURE_CAP`), left out whole if over or broken |
| `frames.json` | the last 60 s of frame times, as percentiles per second | 8 KiB |
| `settings.json` | an allow-listed view of `settings.toml`, `controls.json` and `voice.json` | 32 KiB |

**The manifest** has a `schema` number and these fields. Each says where its value comes from.

- **Build:** version (`Cargo.toml:10`, 0.4.0), git commit, wire protocol (`vox_core::wire::PROTOCOL`,
  `wire.rs:52`, 17), target triple, profile, whether Steam started it (`SteamAppId`, as
  `applog::user_dir` reads it, `applog.rs:114`), and the launcher's version when the launcher
  started it. The commit comes from a new `build.rs` in `bins/vox-client` that reads `VOX_BUILD`
  or `GITHUB_SHA`, as the site does (`apps/site/build.ts:21`), and says `unknown` when neither is set.
- **Machine:** operating system and version, architecture, logical CPU count, RAM, locale
  (language only). From `std` and one small crate or system call per OS; the step names it.
- **Graphics:** Bevy's `RenderAdapterInfo` (the wgpu `AdapterInfo`: name, vendor and device ids,
  driver, backend; `bevy_render-0.20.1/src/renderer/mod.rs:156`), window size and scale factor,
  present mode, the detail profile and the `--far-*` overrides in force (`vox_world::detail`,
  `crates/vox-world/src/detail.rs`), the texture pack's format and size.
- **Session:** seconds since start, the world's id (not its address), the signed and content packs
  in use by id and version, the number of players in view (a number, not names), and whether a
  directory token was present (a yes or no, never the value).
- **Last exit:** how the last run ended: `clean`, `panic`, `device-lost`, `unknown` (no clean
  marker, see section 3).

**A crash record** holds the panic message and its location (what the hook writes now,
`applog.rs:217-221`), the thread's name, a backtrace taken inside the hook, the build's commit, the time, and the last 50
lines of the log at that moment. The message is cut to 4 KiB. The backtrace takes at most 64 frames
from `backtrace(3)` and its text is made from those frames; `std::backtrace::Backtrace` (which
resolves every frame it has, with no cap) is the fallback only where `backtrace(3)` is not declared
(musl, Android, Windows). A frame is written with the module's name, its load address and the offset,
as well as any name the binary can resolve. Section 7 says why: the offsets let us symbolicate later even if
the shipped file has no names.

**The frame summary** is new. Today frames are timed only in measurement mode, a CSV the player
must ask for (`VOX_FRAME_LOG`, `bins/vox-client/src/lib.rs:1337-1393`). The proposal is a ring of the
last 60 one-second buckets (count, median, 95th and 99th percentile, worst) kept always, at a cost
of a few counters a frame.

**The performance and session record (`perf.json`)** is the module `vox_support::perf`. It holds
the last hour of seconds (at most 3600) and the session's last 500 events, and writes compact JSON
of at most 256 KiB, dropping the oldest seconds, then the oldest events, to fit. Each second holds
the frame count and the shortest, median and longest frame, the CPU and GPU time where the platform
reports it, the mesh time and backlog, and the chunks, bytes and light updates that came in. Each
event holds a time, a kind (connect, travel, correction and the like) and text of at most 120
characters, scrubbed before it is kept. The machine part (adapter, backend, profile and the settings
the caller names) is written as given, so the caller allow-lists it. The module reads no clock:
the caller passes the time. The client writes it to `perf.json` in the player's folder every minute and on exit (`bins/vox-client/src/perf.rs`), and a bundle takes that file (`bundle::read_perf`); the edge accepts the name (`apps/edge/src/support.ts`).

**The performance capture (`capture.json`)** is the module `vox_support::capture` (as built,
2026-12). Where `perf.json` is the session a second at a time, a capture is one timed run a frame
at a time: the player presses **Capture performance** on the Send a report screen (30 s; the menu
closes while it runs, so it times play), or sets `VOX_PERF_CAPTURE=<seconds>` (1 to 600; `1` is 30),
which starts once the world settles and also turns on the renderer's GPU timings. Each frame keeps
its time, the GPU time when timed, the far rings' time, meshes, backlog, stale and missing chunks,
the chunk meshing time and backlog, what came in, and the resident memory. When the run ends the
client (`bins/vox-client/src/capture.rs`) folds them into the frame count, average, 50th, 95th and
99th percentiles, worst, 1% and 0.1% lows (the rate of the slowest 1% or 0.1% of frames together),
counts over 16.7, 33.3 and 100 ms, a 13-bucket histogram and the 20 slowest frames with their work,
plus a device part (adapter, backend, driver, OS, CPUs, memory, the `SteamDeck` and `SteamOS`
variables, window size, UI scale, detail profile, quality level, auto quality and the `--far`
overrides). It writes `capture.json` beside `perf.json` and opens the report again, built afresh.
A capture is a few KiB; its times are kept to the millisecond, since a seventeen-digit fraction
reads to the scrubber as a Steam id. Nothing is sent until the player presses Send.

**Never included:**

- sign-in tokens, tickets, the launch code (`VOX_TOKEN`, the launcher's `account::launch_token`,
  `game.rs:84-88`), cookies, Steam ids, account ids, passwords, anything with `token`, `ticket`,
  `code`, `key`, `secret`, `session`, `auth` or `sig` in its name (the same words
  `apps/site/src/report/context.ts:97` already treats as secret);
- IP addresses and host names of servers other than the project's own (a `--world` address a
  player typed is dropped to `custom`);
- chat, voice (audio, device names, the voice settings' device fields), player names, the
  character's name or model. The client's log lines leave these out too: `[launch]` says that it
  is signing in, not as whom; `[voice]` says the microphone is ready, not which device; `[world]`
  lines give a path, not a host;
- world databases, zone blobs, anything in `*.db`, `directory.key*`;
- screenshots (a possible later addition, section 12).

**Scrubbing** happens on the machine, before the zip is made, in one place:

1. The home folder, the Vox folder, the temp folder and `%USERPROFILE%` become `~`, `<vox>`,
   `<tmp>`. Both separators and both cases are matched, since a Windows path may reach the code on
   any system (the same reasoning as `is_managed_install`, `applog.rs:43-52`). This also fixes the
   `[log] <path>` line (`applog.rs:223`). The limit: only the Vox, temp and home folders and the
   `/home/<name>`, `/Users/<name>` and `X:\Users\<name>` forms are known. A name under
   `/media/<name>/`, `/run/media/<name>/` or another drive's folder (`D:\Games\<name>\`) stays unless
   it is under the Vox folder, so a player's own user name can survive in a path.
2. The launcher's rule: control characters become spaces and a query string is cut from anything
   that looks like a URL (`bins/vox-launcher/src/lib.rs:72-88`). A pair whose name has a secret word
   loses its value, to `name=[removed]` (as `scrubText` does, `context.ts:100-103`), whether it is
   written `name=value`, `name="a b"`, `"name":"value"`, `name: value` or `name: Some("value")` (a
   `Debug` print). A secret word is a whole word of the name, split on `_`, `-`, `.` and on camel
   case (`accessToken`, `sessionId`, `APIKey`); a name in one case (`sessionid`) is one word and is
   not caught, a gap the rule accepts. A colon pair counts only at the start of a line or a list, or
   after a log's time stamp (`10:00:01 password: x`); prose such as `launch code: x` stays. A pair
   nested after a label (`Error: token: x`) reads as the label's value and is kept: a known gap,
   since widening the rule would scrub prose; the preview is the safeguard.
   `Bearer <x>` becomes `Bearer [removed]`. A `ws://` or `wss://` address keeps its
   scheme and loses its host (`ws://[host]`). A URL's userinfo (`user:pass@`) is removed, whatever
   the scheme, and its host is kept (`scrub.rs` `userinfo`, ported to `scrub.ts`).
3. Anything shaped like a token is dropped: the sign-in token is `v1.<claims>.<signature>` and a
   ticket is `t1.<...>.<...>` (`vox_core::auth::sign` and `sign_ticket`; both parts are base64url, so
   they hold no dot), the Steam id is a 17-digit number, any run of 32 or more hex digits, and an
   IPv4 or IPv6 address (`[2001:db8::7]`, `::1`, eight groups). A Rust path (`vox::files`) and a
   time (`10:00:00`) are not addresses and stay.
4. `settings.json` is built from a list of keys (graphics, window, detail), not by copying the
   file.
5. The manifest's strings (version, target, profile, OS, architecture) go through the same rules.
   Its `commit` must be seven to forty lower-case hex digits, the shape `tools/dev/symbolicate.sh`
   accepts, or `unknown`; any other commit is written as `unknown` (`bundle.rs` `clean_manifest`).

A path in a backtrace from a release build is the build machine's, not the player's
(`C:\Users\runneradmin\.cargo\…` in issue #83), so a backtrace needs only rule 1 for its few local
frames.

## 3. Capture

**Desktop crash marker.** The hook in `applog::init` grows (step S1):

1. Format the crash record (section 2) and write it to `<vox folder>/crash/<unix time>.json` with
   a write-then-rename, so a reader never sees half a file.
2. Keep the existing `PANIC` lines in `vox.log` (the log stays the first thing a person reads).
3. Run the previous hook.

The hook must not panic, must not take a lock it may already hold (the log's mutex is taken with
`lock().unwrap_or_else(|e| e.into_inner())`, `applog.rs:204`, which keeps a poisoned lock usable),
and must cap its own work: at most 64 frames are taken and formatted, the message is cut to 4 KiB,
and a run writes at most three records (a later panic is logged, not written). Each write uses a
temporary name of its own, and its record file is reserved by creating it, so two panics in one
second do not share a file. If writing fails, it says so on stderr and goes on.

A panic on a worker thread, as in #83 (the audio thread), may not stop the process. The record is
still the evidence: the next start sees it. So the marker is not "the run died" but "this run saw
a panic".

**Runs that die without a panic.** A driver crash, an out-of-memory kill or a `abort()` run no hook.
So the client writes `run.json` (start time, build, pid) at start and deletes it on a clean exit.
A `run.json` found at the next start means the last run did not exit cleanly: `last_exit` is
`unknown`, and the bundle says so. A marker whose process is still running is a live run, not a
crash: a second client on the same folder, or `--support-bundle` run while the game is open, leaves
it alone and this run is not recorded. A panic record of the same run replaces the marker's record,
so one run gives one record. `last_exit` is the latest record by time, and at the same time the more
serious kind. The live check is `kill(pid, 0)` on Unix. **Known limit:** on Windows it cannot tell,
so a run still going there looks stale until the check is added (`OpenProcess`, which needs the
`windows-sys` crate). The launcher also sees the exit code or signal
(`game.rs:113-116`) and records it next to the marker, which tells a signal death from a clean
exit that left a stale file. **Owner:** whether a stale `run.json` alone, with no panic record,
should raise the "last run crashed" prompt. Proposed: yes, because a silent exit at start is the case
we know the least about, but the prompt says "may have crashed".

**GPU and device errors.** The client reads Bevy's `RenderAdapterInfo` once the renderer is up
and writes it to `run.json`, so a crash that follows still has the GPU in the bundle. For a lost
device (`DeviceLost`, `bevy_render-0.20.1/src/error_handler.rs:134-135`), the step finds the
supported way to be told (a Bevy resource or event if there is one; a `tracing` layer if not),
writes a `device-lost` crash record with the reason and message, and notes it in `vox.log`. If
Bevy offers no hook, the step says so in its report and records only what `RenderAdapterInfo` and
the log have; it does not patch Bevy.

**Browser.** The page already keeps the last 20 errors (`context.ts:107-155`). The proposal is a
second, larger ring in the same module for diagnostics only: the last 200 console lines and errors,
the panic message and stack, `window.onerror` and `unhandledrejection` events, and
`WebGL`/`WebGPU` adapter facts from `navigator.gpu.requestAdapter()` (vendor, architecture,
device, description), `navigator.hardwareConcurrency`, `navigator.deviceMemory` where present,
the user agent, the screen. The wasm client adds an exported function that returns its own
manifest part (build, detail profile, world, packs, uptime), next to `playerPosition`
(`lib.rs:1052`). A browser bundle is a JSON object, not a zip: there is no folder to read, and the
site has no need to unpack it. The same scrubbing rules apply, written once in the shared Rust
crate (section 4) and called from the wasm export, so the page does not reimplement them.

**Servers.** Operators, not players, own a server's crash. The proposal:

- `vox-server`, `vox-host` and `vox-directory` get a panic hook that prints the message, the
  location and a backtrace on one stderr block, so the container's log (Cloudflare's, with
  `"observability": { "enabled": true }`, `wrangler.jsonc`) holds a readable crash.
- `vox-server --support-bundle <out.zip>` (world closed, like `--list-snapshots`) writes a bundle
  with the manifest (build, OS, CPU, RAM, the flags used with secrets removed, the world's id, its
  settings, counts of players and entities, snapshot count) and a log tail if a log file is set.
  `vox-host` offers the same through an operator-only route (`/api/host/support`, which the edge
  already refuses from outside, `worker.ts:61`). **No player data:** no names, accounts,
  addresses, chat, no database content.
- The container's stderr is not a file today; step S5 decides whether `vox-supervise` also tees it
  to `$VOX_DATA/logs/` (not replicated, since Litestream's pattern is `*.db`) so the route has
  something to tail.

## 4. Format and size

A zip, written with the `zip` crate the repository already depends on, with deflate only
(`bins/vox-directory/Cargo.toml:25`, `bins/vox-host/Cargo.toml:22`, `bins/vox-launcher/Cargo.toml:48`;
version 9.0.5, `default-features = false`).

- `manifest.json` is first; then the files of section 2 in the order of the table. Entry names are
  the fixed ones in the table (and `crash/<unix time>.json`), no directories beyond `crash/`, fixed
  timestamps (1980-01-01), so the same inputs make the same bytes.
- **Caps (proposed):** 2 MiB for the file; 8 MiB for all entries unpacked; at most 16 entries.
  The builder drops, in this order, the previous log, then log lines from the front, then older
  crash records, until the file fits. It never drops the manifest or the newest crash record.
- `summary.txt` is plain: "Vox 0.4.0 (commit abc1234) on Windows 11, x86_64, 16 GB, NVIDIA …
  Last run: panic at … in `bevy_audio`." Short lines, the facts of the manifest and the panic
  message.
- **Code:** a new crate `crates/vox-support` (no Bevy, depends on nothing of ours, like
  `vox-art` and `vox-settings`, so the launcher, which is its own workspace, can use it by path
  as it does the other shared crates, [AGENTS.md](../../AGENTS.md) "Dependency direction"). It
  holds the manifest and crash record types (`serde`), the scrubber, the builder and a checked
  reader (caps on entry count, names and unpacked size, as the launcher's pack reader does for packs,
  [content-packs.md](content-packs.md) section i). The manifest, crash and scrub modules compile on
  wasm32; the zip writer is native only.

## 5. Consent and where the player sees it

The rule is the same everywhere: **show what will be sent, then ask.** The preview is the
`summary.txt` text and the list of files with their sizes. A "Show everything" link opens the
scrubbed files. There is no "always send" setting.

- **In the game** (step S2). The pause menu (`crates/vox-world/src/menu.rs:363-370`) gets "Send a
  report" beside "Settings". It opens a screen with the summary, the file list and three choices:
  Send, Save to file, Back. After a crash, the next start shows the same screen once, when the player
  first is in a world (not over the loading screen), if a crash record is waiting. A record is
  marked seen only when the player leaves a screen that was on show in a world; a screen closed
  while the world loads, or when the world is lost, marks nothing, so it comes back. A controller can drive it, as the other menu screens (`menu.rs:1-8`).
- **From the command line.** `vox-client --support-bundle <path>` builds the bundle with no
  window and exits. It is how someone helps a player whose client dies before any screen exists,
  which is what #83 was: it crashed "at the beginning of the splash screen".
- **In the launcher** (step S2). When the game exits with a crash record, a code other than zero
  or a signal, a banner says "Vox stopped unexpectedly last time" with Send, Save, Open folder, and
  Dismiss. The launcher builds the bundle itself (it knows the folder, `game.rs:55-80`, and the
  exit code) with the shared crate, so it works when the game cannot start. "Report this"
  (`Play.tsx:227`) gains "Include diagnostics".
- **On the site** (step S4). The Report form gets "Attach diagnostics" for a signed-in or guest
  player who reports from the page that runs the browser client; it shows the same preview.
  The desktop reports a bundle id on the form through the link (section 6).
- **Save to file** always works offline: a file dialog (the launcher has the dialog plugin,
  `lib.rs`, `tauri_plugin_dialog`) or a fixed path `<vox>/support/vox-support-<time>.zip`, which the
  player may attach to a GitHub issue, an email or a chat by hand.

Wording stays plain: "This is what we would send. It has your operating system, your processor's
design and how many processors you have, the game's log and the crash. It does not have your
password, your account, your chat or your voice." The bundle holds no make or model, and its build
version reads `unknown` in the launcher's banner (the launcher does not know the game's version).
No one is told the bundle is "anonymous"; it holds a GPU name and a time, and the upload sees an
address (section 6).

## 6. Upload and storage

A bundle is not put in the public issue: it holds a log, a machine description and a backtrace, and
the issue is public (`reports.rs:1-10`). The issue carries an id only.

**The id.** `S-` and 8 characters of crockford base32 (40 random bits), made on the server. A
report's description may hold "support bundle S-XXXXXXXX, private". The form and the launcher fill
this line in; `reports.rs` checks its shape and adds it to the issue as plain text.

**Where it is stored.** Two options.

- **A. A SQLite table in the directory.** Simple and uses the same limiter. But Litestream
  replicates every `*.db` in the data folder to R2 and `start.sh` restores them before the servers
  start (`start.sh:41-70`), so bundles would be restored on each container start, bloat the accounts
  database, and be backed up for a week (`litestream.yml:22-24`). Worst case under the limits below
  is 200 a day × 30 days × 2 MiB, about 12 GB.
- **B. A private R2 bucket**, `vox-support`, bound in the Worker as `SUPPORT` and never served.
  The container has no R2 keys (`vox-supervise:15`), so the **Worker** does the storing; the
  directory does the deciding.

**Recommended: B.** Bundles are disposable and large; the database is neither. R2 lifecycle rules
delete by age without code. The Worker stores nothing today (both its buckets are read only), so
this is a new kind of duty for it: **owner.**

**The flow (proposed):**

1. `POST /api/support`, body the zip, `Content-Type: application/zip`, `Content-Length` required.
2. The Worker answers 413 over 2 MiB and 415 for another type, before reading the body.
3. The Worker asks the directory, inside the container, `POST /api/support/admit` with the
   caller's cookie and `cf-connecting-ip` (as `reach` sends them) and the length. The directory
   applies a limiter like `reports::Limiter`, with allowances (**proposed**) guest 2 an hour and 5 a day, signed in
   5 and 10, everyone 40 an hour and 100 a day, and answers an id or 429. Auth is optional, as for
   reports; a signed-in player's account id is **not** stored with the bundle.
4. The Worker reads the body up to the cap, checks the zip (one disk; the central directory
   exactly where the end record says; entry count at most 16; each entry's data inside the file;
   names from the fixed list; declared unpacked total at most 8 MiB; each deflated entry inflated
   to count it, and each entry the size it declares), and keeps it only if every check passes.
   It stores `received` and `size` as R2 custom metadata. It stores no address.
5. The answer is `{ "id": "S-XXXXXXXX" }`.

`/api/support` is handled by the Worker and never passed on. `/api/support/admit` and
`/api/support/may-read` are refused by the Worker's `SUPPORT_INTERNAL` check (`worker.ts`), so a
visitor cannot call them. The checks are tested in `apps/edge/src/support.test.ts`.

**Reading a bundle (as built, S3; owner decision 2026-12).** Moderators may read a bundle.
`GET /api/support/<id>` on the Worker first asks the directory, `POST /api/support/may-read` with the
visitor's cookie, which answers yes only for a pack moderator (the moderators of `packs.rs`, made by
`--pack-moderator`). Only then does the Worker read the object, and it sends it as
`attachment` with `cache-control: no-store`. The directory keeps no owner for a bundle (no account
is stored with it), so the owner's read is the same route as a moderator's, or
`tools/dev/support_fetch.sh S-XXXXXXXX` with the owner's Cloudflare login, which also checks the names, the count, the unpacked total and each entry's size. Moderators open a bundle with the checked reader in `crates/vox-support` (`bundle::read`), not with `unzip`. There is no list route yet (`GET /api/support?recent=1` was optional and is not built).

**Retention (owner decision):** 30 days, by an R2 lifecycle rule on `vox-support` (set in
`deploy/cloudflare-setup.sh`, which already makes buckets). The privacy wording is in `docs/help/privacy.md`. A
maintainer may keep a bundle longer by copying it into the issue's private notes. Deletion on
request: the player gives the id (they have it; the issue shows it) and a maintainer runs
`wrangler r2 object delete`; `docs/help` says so. **Owner:** the 30 days, and whether the
privacy page needs a line before the first upload ships.

**Reports and ids.** `POST /api/report` gets one optional field, `support`, checked against the id
shape, and the issue gets one line. The launcher sends its bundle, gets the id, and opens
`/?report=bug&support=S-XXXXXXXX`; `reportFromSearch` (`context.ts:66-73`) reads the `report`
parameter only, and the form reads `support` beside it. `support` is not a word that
`context.ts`'s secret pattern (`context.ts:97`) strips.

## 7. Symbols and backtraces

A backtrace from a release build is only readable if the binary still has names or a symbol file
matches it. Options:

- **Keep debug info in the shipped file** (`debug = "line-tables-only"`, no `strip`). The
  backtrace is readable on the machine with no tooling. The cost is the file's size, on every
  download and every Steam depot, for every player. The size is unmeasured.
- **Ship without names, keep the symbols** (split debug info, one set per release in a private store)
  and symbolicate offline from the frames' module, offset and build id. Smaller downloads; needs
  CI to produce and keep the files, and a tool to use them.
- **Both, by size.** Ship function names (cheap) and keep line tables aside.

**Recommended:** record module, load address and offset in every backtrace from step S1 (so
either option works later), measure what the default release profile ships (step S1, a table in
its report), and in step S6 move to split debug info with a private symbol store: CI builds
with `split-debuginfo` and uploads `<build id>.sym` (or the PDB, the `.dSYM`, the `.debug` file) to a
private R2 prefix next to the support bucket, keyed by the commit and target the manifest
names; a `tools/dev/symbolicate.sh` maps a bundle's frames. The decision between "line tables in
the binary" and "symbols kept aside" turns on the measured size: **owner**, with the numbers from S1.
The browser's `wasm-release` is already stripped (`Cargo.toml:54-59`); its panics read through
the console's own handler. S6 also decides whether to keep the `.wasm`'s name section or a
source map aside; it does not change the deployed file without the owner's say.

**As built (S6).** The owner's decision: debug info stays out of the shipped program, and the split
files go to a private store. `Cargo.toml` has a `release-sym` profile (the release profile with
`debug = "line-tables-only"`). steam.yml builds vox-client with it and takes the debug info out:
on Windows the PDB stays beside the program (`vox-client.pdb`); on Linux the build runs in the Steam
Linux Runtime SDK container with the commit passed in as `VOX_BUILD`, `objcopy --only-keep-debug`
makes `vox-client.debug`, the program gets `--strip-debug` and a `.gnu_debuglink`, and both carry a
GNU build id (`-Wl,--build-id=sha1`), which the job compares; on macOS `dsymutil` makes a `.dSYM`,
`strip -S` takes the debug map out, and the job checks that the `.dSYM` and the program have the same
UUID for each architecture (`dwarfdump --uuid`) and that no debug map is left (`nm -a`). Each depot is
checked for `*.debug`, `*.pdb`, `*.dSYM` and `*.o` before it is packed or uploaded, and the Linux
program for `debug_` sections. The `symbols` job uploads the files to the private `vox-symbols` bucket
(made by `deploy/cloudflare-setup.sh`) under `<commit>/<target>/`, with the `R2_SYM_ACCESS_KEY_ID` and
`R2_SYM_SECRET_ACCESS_KEY` secrets; without them it gives a notice and the files stay as run artifacts
for 7 days only, so a crash older than that cannot be symbolicated until the store's keys are set.

The tie between a crash and its symbols is the commit and the target. The record's `commit` is the
build's commit (`VOX_BUILD`, else `GITHUB_SHA`, as `build.rs` reads them; `unknown` when neither is
set). The bundle's `manifest.json` names the build's target triple, which `tools/dev/symbolicate.sh`
maps to the store's folder (`x86_64-unknown-linux-gnu` to `linux-x64`, and the two macOS triples to
`macos-universal`). Neither a crash record nor the manifest carries a build id, so the script cannot
check that a symbol file comes from the build that crashed; it trusts the commit and the target.
`tools/dev/symbolicate.sh --symbols <dir> <bundle.zip>` names a bundle's frames from a local copy of the
store; `--target` overrides the manifest's, and a bare crash record needs it. It reads Linux `.debug`
files only (addr2line, or llvm-symbolizer when addr2line is absent); the PDB and the `.dSYM` are kept
but not read by it. Frame 0 is looked up at its offset and the other frames one byte back, since they
are return addresses. The offset is the file's address only for a PIE module (Rust's default on
x86_64 Linux); the script does not adjust for other modules. A record with an `unknown` commit is
skipped. The shipped program's size with the split is not measured yet.

## 8. Security and abuse

An upload is an untrusted file from anyone on the internet. The review points:

1. **Zip bombs and odd archives.** The Worker checks the central directory before keeping a
   file; the maintainer's reader checks again (entry count, name list, declared and actual
   unpacked size, no `..`, no absolute names, no symlinks) and extracts nothing to disk by
   name: it reads known entries into memory with a byte cap, as the launcher does for packs
   (content-packs.md, section i).
2. **Size and rate.** The 2 MiB cap is checked on `Content-Length` and again on the streamed
   body; the limiter runs before the body is read (steps 2-3 above). The limiter is in
   memory and resets when the container sleeps (as `reports::Limiter` does); a ceiling on the
   bucket's size (an alert at a total) catches what that misses. **Proposed:** an alert at 1 GiB.
3. **Content type.** `application/zip` only, and the magic is checked. Nothing is ever served back
   from `vox-support`, so a bundle can never be run by a browser.
4. **Who can read.** Only holders of the owner's Cloudflare access. No route, no public bucket,
   no `workers.dev` (the Worker has none, `wrangler.jsonc`). A bundle's id in a public issue
   gives no access.
5. **What a bundle may leak anyway.** A log line, written by someone else's code, may hold a path
   or a name the scrubber misses. The preview shows the scrubbed text, so the player can read it; the
   maintainers' reader treats a bundle as private data in the same class as the directory's
   database: not pasted into issues, not kept in chat.
6. **Forged bundles.** A bundle is not signed; anyone may upload anything that passes the checks.
   Maintainers treat its text as untrusted when they read it: `summary.txt` is shown as text,
   never rendered as markup, and no tool executes a bundle's content.
7. **Abuse as a way to fill the bucket.** The limiter, the cap, the 30-day expiry and the
   alert above. A flood from many addresses is possible; Cloudflare's own rate limiting
   in front of the Worker is the answer, outside this design.
8. **Hook safety.** The crash hook runs while the process is broken. It writes one file and does
   nothing on the network (sending is always a later, separate act with the player's yes).

## 9. What is left out

- Screenshots, and any capture of the screen.
- Automatic sending, on any setting.
- A crash-reporting service (Sentry and the like): a third party would hold player data, and the
  project's reports go to GitHub for that reason.
- Minidumps. They hold memory, which holds tokens and chat; a backtrace of frames does not.
- Account-linked bundles: the directory does not learn whose bundle it is.

## 10. Owner decisions

1. **Storage (section 6):** a Worker-written private R2 bucket (`vox-support`), recommended, or a
   table in the directory's database.
2. **Retention (section 6):** 30 days, deleting on request by id.
3. **Who may read (section 6):** the owner only, with a script, or a route for moderators.
4. **A stale `run.json` raises the prompt (section 3):** yes or no.
5. **Symbols (section 7):** line tables in the binary, or symbols kept aside, after the size
   numbers from S1.
6. **Privacy wording** on the site before the first upload ships (a page in `docs/help`, linked
   from the preview).
7. **The caps (sections 4 and 6):** 2 MiB a bundle, 16 entries, and the allowances.

## 11. Phases

Each step is one bead for `vox-writer`: at most eight files to read, a few to change, and one
acceptance command. A reviewer (`vox-reviewer`) checks each before it closes. Step names in
`Change` marked "new" are new files.

### S1: desktop crash capture and a local bundle (no network)

- **Read:** `bins/vox-client/src/applog.rs` (all), `bins/vox-client/src/main.rs:59-112`,
  `crates/vox-settings/src/lib.rs` (the file names and keys), `crates/vox-world/src/detail.rs:100-170`,
  `bins/vox-launcher/src/lib.rs:72-95`, `Cargo.toml`.
- **Change:** new `crates/vox-support/` (`Cargo.toml`, `src/lib.rs`, `manifest.rs`, `crash.rs`,
  `scrub.rs`, `bundle.rs`; types, scrubber, builder and checked reader as in section 4);
  new `bins/vox-client/build.rs` (the commit, from `VOX_BUILD` or `GITHUB_SHA`);
  `bins/vox-client/src/applog.rs` (the hook writes `crash/<time>.json` with a backtrace; `run.json`
  written at start, removed at a clean exit; the `[log]` line scrubbed); `bins/vox-client/src/main.rs`
  (`--support-bundle <path>`); `bins/vox-client/Cargo.toml`.
- **Do:** write the crash record and the manifest of section 2 as types with round-trip tests;
  scrub as in section 2 with a test per rule (a Windows home path, a `token=` pair, a 17-digit
  Steam id, a `v1.a.b` token, an IPv6 address); build the zip within the caps with a test that it stays under 2 MiB
  with a 20 MB log; a test that a hook run on a panicking thread leaves a readable record; report
  the binary sizes with and without symbols for the target you build.
- **Do not:** touch the network, the menu, the launcher or the release profile.
- **Acceptance:** `cargo test -p vox-support && cargo test -p vox-client applog` passes, and
  `cargo check --workspace` is clean.

### S2: the launcher's banner and the game's menu item

- **Read:** `bins/vox-launcher/src/game.rs:100-200`, `bins/vox-launcher/src/lib.rs:490-525`,
  `apps/launcher/src/Play.tsx:150-240`, `crates/vox-world/src/menu.rs:30-60` and `:340-420`,
  `crates/vox-support/src/bundle.rs`.
- **Change:** `bins/vox-launcher/src/game.rs` and `lib.rs` (a command that finds a waiting crash
  record, a command that builds the bundle with `vox-support` and returns the summary and file
  list, and one that writes it where the player picks); `bins/vox-launcher/Cargo.toml` (a path
  dependency); `apps/launcher/src/Play.tsx` (banner: Send is disabled until S3, Save, Open folder,
  Dismiss); `crates/vox-world/src/menu.rs` and `bins/vox-client/src/lib.rs` ("Send a report" screen:
  summary, Save, Back; the same screen once after a crash).
- **Do:** the banner shows only when a crash record newer than the last dismiss exists; Save writes
  the zip and shows its path; no network code. The bundle is built off the main thread, and the
  bytes last shown are kept (the launcher in `SupportShown`, the game in `SupportJobs`), so Save,
  and S3's Send, write or send exactly what the player read. The game reads only the end of each
  log, as the launcher does.
- **Do not:** add the upload (S3).
- **Acceptance:** `cd bins/vox-launcher && cargo test` and `cd apps/launcher && bun test` pass;
  `cargo test -p vox-world menu` passes.

### S3: upload, private storage, maintainer fetch, the Report form's link

- **Read:** `apps/edge/src/worker.ts:55-70` and `:480-510`, `apps/edge/wrangler.jsonc`,
  `bins/vox-directory/src/reports.rs:280-415`, `deploy/cloudflare-setup.sh:100-140`,
  `crates/vox-support/src/bundle.rs`, `apps/site/src/report/context.ts:60-75`.
- **Change:** `apps/edge/src/worker.ts` and `worker.test.ts` (`POST /api/support`; `/api/support/`
  internal), `apps/edge/wrangler.jsonc` (the `SUPPORT` binding); `apps/edge/src/cloudflare.d.ts`;
  `bins/vox-directory/src/reports.rs` or a new `support.rs` (the admit route, the limiter, the id
  and the report's `support` field); `deploy/cloudflare-setup.sh` (the bucket and the 30-day rule);
  new `tools/dev/support_fetch.sh`; `apps/site/src/report/context.ts` and `ReportDialog.tsx`
  (`?support=`).
- **Do:** the flow of section 6 exactly; tests for 413, 415, a bad zip, a 429, the internal route
  refused from outside, the id shape check in `compose`.
- **Do not:** store an address or an account id. (As built: the owner chose a moderator-only read route, and the game's and the launcher's Send came in a second S3 bead, vox-5b3.16b.)
- **Acceptance:** `cd apps/edge && bun test` passes, `cargo test -p vox-directory support` passes.

**Status (desktop, as built).** The game's Send a report screen and the launcher's banner send the
bundle the player was shown, and nothing else. Send is off until the contents show; it posts the
zip to `<directory>/api/support` over https with a 30 second limit, reads `{"id":"S-XXXXXXXX"}`
strictly, and the launcher then opens `/?report=bug&support=<id>` in the browser. The game has no
browser helper, so it shows the address to type. Errors are shown in words (429 try later, 413 too
big). The server side (the Worker's route, the directory's admit route, the bucket) is as sections
6 and 11 describe it; the client change does not alter it.

### S4: browser diagnostics

- **Read:** `apps/site/src/report/context.ts`, `apps/site/src/components/ReportDialog.tsx`,
  `apps/site/src/game/wasm.ts`, `bins/vox-client/src/lib.rs:1040-1110`,
  `crates/vox-support/src/scrub.rs`.
- **Change:** `apps/site/src/report/context.ts` (the diagnostics ring and the adapter facts),
  `ReportDialog.tsx` ("Attach diagnostics" with the preview), `bins/vox-client/src/lib.rs` (an
  exported manifest part), `crates/vox-support/src/lib.rs` (a wasm export of the scrubber if the
  page calls it).
- **Do:** one test per scrubbing rule in the page's tests; the preview shows exactly what is sent.
- **Acceptance:** `cd apps/site && bun test && bun run build` passes;
  `cargo check -p vox-client --target wasm32-unknown-unknown` is clean.

**Status (browser, as built).** The page keeps a ring of 64 lines and 32 KiB of console errors and
warnings and uncaught errors (`apps/site/src/report/ring.ts`); each line is scrubbed and cut to 500
characters. A panic in the client reaches the ring through the console (Bevy's `PanicHandlerPlugin`, in `DefaultPlugins`, installs `console_error_panic_hook` on wasm), not a hook of its own. The
client exports `build_info()` (version, commit, protocol, target, profile; no player data). The
scrubber is a TypeScript port of `scrub.rs` (`apps/site/src/report/scrub.ts`, one test per rule), not
a wasm export of the crate. "Attach diagnostics" is off by default; the form shows the exact text,
which goes after the reporter's words in the description, fenced, within the directory's limits
(the directory has no attachment field).

### S5: servers

- **Read:** `bins/vox-server/src/main.rs` (the flags), `bins/vox-host/src/main.rs`,
  `bins/vox-directory/src/main.rs`, `deploy/docker/vox-supervise`, `deploy/docker/start.sh:120-end`,
  `crates/vox-support/src/manifest.rs`.
- **Change:** the three `main.rs` files (panic hook; `--support-bundle` on `vox-server`),
  `bins/vox-host/src/` (the operator route), `deploy/docker/vox-supervise` (tee to a log file, if
  the step decides to).
- **Do:** the bundle has no player data: a test that a world with players, chat and entities
  produces a bundle with none of their names; the flags' list drops every secret.
- **Acceptance:** `cargo test -p vox-server support && cargo test -p vox-host support` passes.

**Status (servers, as built).** The three servers write a crash record into their data folder
(`<db folder>/crash/`, or `--data` for `vox-host`) from a panic hook (`vox_support::server`). The
bundle is `--support-bundle <out.zip>` on `vox-server`, `vox-host` and `vox-directory`, run with the
world closed, and `GET /api/host/support-bundle` on `vox-host`, guarded by `VOX_WORLD_SECRET`. It
holds `manifest.json`, `summary.txt`, `flags.txt` (new: the command line, one flag a line, every
secret value `<removed>`) and the newest crash records. Differences from the plan above: a server
keeps no run marker, so its `last_exit` is `unknown` unless a record exists; there is no log tail
(a server's stderr is not read back, since it can name players); the target is `<arch>-<os>`, not
the triple; the commit comes from `crates/vox-support/build.rs`. `vox-supervise` tees its output to
`$VOX_DATA/logs/supervise.log`, cut once per start at 8 MiB (not replicated; one run may pass the cap).
The bundle path reads no database. Tests: `vox-server` `tests/support.rs` (a world with two players,
their names in no entry or zip byte; every secret flag named in `flags.rs` removed), `vox-host`
`tests/support.rs` (401 without the secret, the secret not in the zip).

### S6: symbols

- **Read:** `Cargo.toml:46-60`, `.github/workflows/steam.yml:55-140`, `.github/workflows/release.yml`,
  `tools/release/pack.py:1-60`, the S1 size report, `docs/help/verify-downloads.md` (how
  release files are listed and signed).
- **Change:** `Cargo.toml` (the release profile, as the owner decides), `.github/workflows/steam.yml`
  (build the split files, upload them), new `tools/dev/symbolicate.sh`, `deploy/cloudflare-setup.sh`
  (the private prefix).
- **Do:** a tool that turns a bundle's `module+offset` frames into names for a build it has
  symbols for; the symbol files never go into the release files or the Steam depot.
- **Acceptance:** `tools/dev/symbolicate.sh --self-test` prints the expected names for a canned
  frame list; `actionlint` on the workflow is clean.
- **Status:** built (bead vox-5b3.19), as in section 7's "As built". Not yet run: a tagged build's
  upload to `vox-symbols`, and the steam.yml steps themselves (no runner here). The self-test runs
  `objcopy --only-keep-debug` and addr2line on a canned program, with a manifest that names the target
  (so no `--target`), a return-address frame, a stale record and an over-size entry; it does not run the
  workflow's steps (the Linux container build, the macOS `dwarfdump` and `nm` checks, the Windows PDB step).

Links: `tools/dev/check_links.sh` runs on the repository's docs after each step.

**End to end.** `tools/dev/support_e2e.sh` runs the whole path on one machine: a local yard world on
`127.0.0.1:7791` and a local directory on `127.0.0.1:7792` (the script stops before it starts if either
port is already taken, and checks its own process before it trusts a port), a client killed with `kill -9`
after 15 s (no panic), then the one-time Send a report screen. No log line marks that screen opening, so
the script checks the crash record that makes it due and saves the screen to `prompt.png`, which a person
must look at. Then `--support-bundle`, and the upload and the moderator's read through the real Worker
(`apps/edge/src/worker.ts`, driven by `tools/dev/support_e2e.ts`). The client's own Send button is not
exercised: the upload goes through the Worker code from `support_e2e.ts`. The script checks that the
bundle holds no player name, home folder or loopback address. Its files go under
`$HOME/.cache/voxtmp/support-e2e/`; it needs a display.

## 12. Risks and open points

- **The hook is the weakest part.** A hook that panics or hangs makes a crash worse. It writes one
  file and does nothing else, and has a test (S1).
- **Windows backtraces.** `Backtrace::force_capture` needs symbols to name frames; without them it
  gives addresses. The module and offset fields are why that is still enough.
- **A client that dies before `applog::init`** leaves no record. `init` is the first call in `main`
  (`main.rs:67`), so the window is small.
- **Device loss** may have no supported hook in Bevy 0.20.1 (section 3). The step says so
  rather than patch it.
- **The Worker storing data** is new (section 6), and a cold container makes the first upload
  slow. A failed upload tells the player and offers Save.
- **Screenshots** would help rendering bugs and may show names and chat. Left out until the
  owner asks, and then only with a preview of the image.
- **Counting on the player's consent** means a player who never sends gives us nothing. The
  launcher's banner and the `--support-bundle` flag are the nudge, and the form's link lets
  a maintainer ask for one by name.


## Bundles tied to their sender, and read by their sender's AI (2026-12-17)

The owner's rule: a bundle belongs to the account that sent it, that person's own AI (through the vox MCP server,
`bins/vox-mcp`) can list, read and delete it, and bundles do not pile up. Built:

- **Tied to the account.** The launcher sends its device credential with the upload (`game::send_support`), and the
  Worker passes `Authorization` on to the directory. `admit` keeps `(id, account, time, size)` in `support_bundles` for a
  signed-in sender (cookie or device credential). A guest's bundle is kept nowhere, as before. The bytes stay in the
  bucket; the row is the only link.
- **Retention.** Per account: 30 days, at most 20 bundles and 24 MiB together (`support::KEEP_COUNT`, `KEEP_BYTES`);
  a new bundle that does not fit pushes the oldest out, and `admit` names them (`evict`) so the Worker deletes their
  bytes. The bucket's 30-day lifecycle rule still covers everyone, guests included.
- **MCP tools** (scopes `vox:support.read`, `vox:support.delete`): `my_support_bundles`, `support_bundle` (analysed: build and machine, last
  exit, crashes, frame statistics, capture, end of the logs; or one file's text with `file`), `delete_support_bundle`.
- **How the bytes are reached.** The MCP server never holds a token's power over the bucket. The directory checks the token and
  scope, then answers a one-use, one-minute **grant** for one bundle and one action (`oauth/reads.rs`: `support_get`,
  `support_delete`); the server shows it to the Worker (`GET` or `DELETE /api/support/<id>`, header `x-support-grant`), and
  the Worker trades it at the directory (`/api/support/grant`, inside the container only) before it reads or deletes.
  A moderator's read by session is unchanged; a delete takes a grant only.
- **System information.** The manifest's machine now carries the system's name (`os-release`), installed memory (Linux) and
  the locale's language beside the OS, architecture and CPUs; a capture adds the adapter, driver, window and settings.
- **Not done.** The in-game Send a report screen (`vox-client`) still sends as a guest. A bundle row is made at `admit`, before
  the upload; a failed upload leaves a row whose read says the bundle is gone. Deleting an account does not yet delete its bundles.
