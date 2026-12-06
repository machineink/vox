# Design: one voice crate

Status: **built (0.5.0)** · owner's request: "roll avatar-voice into vox-voice and
integrate/reuse/abstract where possible". Each bead below is sized for `vox-writer` (see
[AGENTS.md](../../AGENTS.md), "Models and subagents"). Related: [the code Vox Avatar and the game
share](avatar-and-game-shared-code.md) (rows 13, 14 and 16 are the voice parts).

As built: `avatar-voice` is gone and `vox-voice` has its eleven modules. Kept on purpose: the
`lipsync` re-export of the WAV functions (reason under "Migration"); the WAV writer's rounding
(`pcm::f32_to_i16_round`), the packetizer's and lip sync's own envelopes, the 64-bit xorshift in
`adpcm.rs`, and the question upload's block level (reasons under "Looked at and left alone").

## What is there now

Two crates, both pure Rust with no dependencies, both already built for the browser:

- `avatar-voice` (`crates/avatar-voice/`): what the avatar hears in a voice. `lipsync` (analysis
  frames, mouth shapes), `voice` (pitch and formants), `detect` (laughing, singing), `wav` (one
  hardened WAV reader and writer), and `tests_real.rs` (`crates/avatar-voice/src/lib.rs:7-14`).
  22 `#[test]` functions in all.
- `vox-voice` (`crates/vox-voice/`): voice chat's codec. `adpcm`, `resample`, `jitter`, `packet`,
  `uplink`, and the constants `RATE`, `PACKET`, `PREBUFFER`, `MAX_HELD`
  (`crates/vox-voice/src/lib.rs:9-25`). 27 `#[test]` functions.

Both Cargo files have an empty `[dependencies]` table (`crates/avatar-voice/Cargo.toml:7`,
`crates/vox-voice/Cargo.toml:7`). `vox-world` lists both in its main dependencies, outside the
native-only table, so both already compile to wasm32 (`crates/vox-world/Cargo.toml:21,24`;
the wasm check is `.github/workflows/ci.yml:60-61`). `wav.rs` calls `std::fs` in `read_wav` and
`write_wav16` (`crates/avatar-voice/src/wav.rs:56,82`); that compiles on wasm32 and stays as it is.

The split is by who first needed the code, not by what it does. The two halves already meet:
`vox-world/src/voice/lipsync.rs` feeds the chat's 16 kHz audio into `avatar_voice::lipsync` and
resamples with `vox_voice::resample` in the same test (`crates/vox-world/src/voice/lipsync.rs:13,205-215`).

## The merged crate

`avatar-voice` is removed. `vox-voice` keeps its name and gains the analysis modules. Layout, flat,
with the module names unchanged so users change only the crate name:

| Module | From | Holds |
| --- | --- | --- |
| `adpcm`, `resample`, `jitter`, `packet`, `uplink` | `vox-voice` | chat: codec, rate conversion, playout buffer, 20 ms packets, mic to wire |
| `lipsync`, `voice`, `detect`, `wav` | `avatar-voice` | analysis: frames and mouths, pitch and formants, laughing and singing, WAV files |
| `pcm` | new | sample helpers both halves need (below) |
| `synth` | new | test signals shared by the tests of several crates (below); `pub` and `#[doc(hidden)]` |

Choices:

- **Flat, not `codec::` and `analysis::`.** Grouping would change every `use` line for no gain.
  `vox_avatar` already does `use avatar_voice::{detect, lipsync, voice}`
  (`bins/vox-avatar/src/main.rs:45`) and then writes `crate::lipsync`, `crate::detect`,
  `crate::voice`; changing that one line to `vox_voice::{...}` keeps every other path.
- **`voice` keeps its name** (`vox_voice::voice` reads oddly, but renaming touches
  `bins/vox-avatar/src/main.rs:88` and more for nothing).
- **No cargo feature.** Neither half pulls a dependency, and both already build for wasm32, so
  there is nothing to switch off. An unused module costs nothing at link time.
- **Still no dependencies and no Bevy.** `pcm` and `synth` use only `core` and `std`.
- **`synth` is `pub`, not `#[cfg(test)]`,** because `vox_avatar`'s tests use it from another crate, so it
  ships in release and wasm builds. It is a few lines; it carries `#[doc(hidden)]` so it stays out
  of the crate's docs.
- **`lib.rs` doc** lists all eleven modules (the nine above plus `pcm` and `synth`) in two groups; the crate description in `Cargo.toml`
  says "voice chat's codecs and the avatar's voice analysis".
- **Tests move with their files.** `tests_real.rs` becomes `crates/vox-voice/src/tests_real.rs`
  behind `#[cfg(test)]`. It and `detect.rs` find the recordings with
  `concat!(env!("CARGO_MANIFEST_DIR"), "/../..")` plus `testdata/real`
  (`crates/avatar-voice/src/tests_real.rs:12`, `crates/avatar-voice/src/detect.rs:291`). Both crates
  sit at `crates/<name>`, so the same expression still reaches `testdata/real` with no edit.

## Duplication found

Only what the code shows. Each item gives the copies and the shared function that replaces them.
The new functions live in `pcm` unless said otherwise.

**D1. Mono mixdown (average of a frame).**

- `uplink::downmix`: `chunks_exact(ch)`, mean, drops a partial last frame (`crates/vox-voice/src/uplink.rs:11-23`).
- `wav::decode_wav_mono`: `chunks(channels)`, mean of each chunk (`crates/avatar-voice/src/wav.rs:61-64`).
- `Analyzer::process`: `block.iter().sum::<f32>() / ch as f32` per block (`crates/avatar-voice/src/lipsync.rs:114-115`).
- `speech()` in the server's voice test, a copy of `decode_wav_mono` (`bins/vox-server/tests/voice_e2e.rs:114`).

Replace with `pcm::mean(frame: &[f32]) -> f32` and `pcm::downmix` (moved from `uplink`;
`vox_voice::downmix` stays exported from `lib.rs`). Results are the same for whole frames. The one
difference: `decode_wav_mono` and the lip-sync block loop will drop a partial last frame, as the
game's capture already does (`docs/design/avatar-and-game-shared-code.md`, row 14). A test pins it.

**D2. 16-bit and float samples.**

- 16-bit to float, divide by 32768: `Packet::decode` (`crates/vox-voice/src/packet.rs:62`),
  the WAV reader (`crates/avatar-voice/src/wav.rs:38`), the microphone's `i16_to_f32`
  (`crates/vox-world/src/voice/cpal_io.rs:108-110`). Replace with `pcm::i16_to_f32`.
- Float to 16-bit, clamp, times 32767, truncate: the packetizer (`crates/vox-voice/src/packet.rs:147`),
  the speaker stream (`crates/vox-world/src/voice/playback.rs:213`, a saturating `as i16` with no
  clamp), the guest voice's speaker stream (`bins/vox-avatar/src/audience/guest/voice.rs:147`, the
  same unclamped `as i16`), and two test copies (`crates/vox-voice/src/adpcm.rs:137`,
  `bins/vox-avatar/src/sound/netvoice.rs:183`). Replace with `pcm::f32_to_i16`. Only
  `packet.rs:147` clamps today; the test copies and the two speaker streams do not. The test tones
  peak at 0.55, so their bits do not change. For the two speaker streams only a sample below -1.0
  changes (now -32767, not -32768; +1.0 saturates the same, NaN is 0 either way): one step at
  clipping, nothing on the wire. A test pins that.
- The WAV writer rounds instead (`crates/avatar-voice/src/wav.rs:102`). That stays a second
  function, `pcm::f32_to_i16_round`, because truncating changes the bytes of every packet and
  rounding changes the files' bytes. The doc comment says why there are two.

**D3. Level of a block of samples (RMS).**

- `Packetizer::push`: `(chunk.iter().map(|v| v * v).sum::<f32>() / PACKET as f32).sqrt()`
  (`crates/vox-voice/src/packet.rs:130`).
- A test in `vox-world` (`crates/vox-world/src/voice/lipsync.rs:240`).

Replace with `pcm::rms(&[f32]) -> f32` (0 for an empty slice; both callers never pass one; the
packetizer's divisor `PACKET` equals `chunk.len()`, so the value is the same).
`Analyzer::finish_window` computes the same formula from a running sum
(`crates/avatar-voice/src/lipsync.rs:139`), so it cannot call a slice function and stays as it is.

**D4. Amplitude to decibels.** Written twice in one function:
`20.0 * self.env.max(1e-5).log10()` and the same for `fast_env`
(`crates/avatar-voice/src/lipsync.rs:146,153`). Replace with `pcm::level_db(amp)` with that floor.
`voice.rs:717` is a test that takes 10 log of an energy with another floor; not the same, left.

**D5. A real recording as 16 kHz mono.** Read WAV, mix to mono, `Resampler::new(rate, RATE).push`:
`real_speech` (`crates/vox-world/src/voice/lipsync.rs:208-215`) and `speech`
(`bins/vox-server/tests/voice_e2e.rs:111-117`). Replace with `wav::decode_wav_wire(bytes) ->
Result<Vec<f32>, String>` (mono at `RATE`).

**D6. The wire rate written twice.** `vox-world` declares `pub const RATE: u32 = 16_000` "so this
module has no codec dependency" (`crates/vox-world/src/voice/lipsync.rs:18-20`). The reason is
stale: `vox-world` already depends on `vox-voice` (`crates/vox-world/Cargo.toml:21`) and the same
file imports it in its test (`:206`). Use `vox_voice::RATE`.

**D7. Test signals** (in `synth`, public because `vox_avatar`'s tests need one):

- The "voice-ish" tone, four identical copies of `tone(n, rate)` in
  `crates/vox-voice/src/adpcm.rs:122`, `crates/vox-voice/src/resample.rs:74`,
  `crates/vox-voice/src/uplink.rs:68` and `bins/vox-avatar/src/sound/netvoice.rs:169`.
  Replace with `synth::voice_tone(n, rate)`.
- The xorshift32 generator (`13, 17, 5`) written three times: `offset_hiss`
  (`crates/vox-voice/src/packet.rs:199-210`), `noise` (`crates/avatar-voice/src/lipsync.rs:554-565`)
  and `noise_is_unvoiced` (`crates/avatar-voice/src/voice.rs:684-693`). Replace with
  `synth::Xorshift32::new(seed).unit()` (a float in 0..1, `s as f32 / u32::MAX as f32`, the form in
  `packet.rs:208` and `voice.rs:691`). `new` applies `seed.max(1)`, as `packet.rs:201` does; the
  other two copies start from fixed non-zero seeds (22222 in `lipsync.rs:555`, 99 in `voice.rs:685`),
  which `max(1)` leaves alone, so all three callers keep their bits. `lipsync.rs:561` maps the unit
  value with `*2-1`; that caller keeps its own mapping on top of `unit()`.
  `AGENTS.md` lists these under "Duplicated helpers" (`AGENTS.md:406-409`).

**Looked at and left alone.**

- The packetizer's silence gate (linear RMS, hangover, adaptive floor, `packet.rs:130-141`) and
  the lip-sync envelope (dB, attack and release, `lipsync.rs:139-153`) do different jobs.
- The 64-bit xorshift in `adpcm.rs:164-170` (shifts `13, 7, 17`) is another generator, and the single-frequency sines in
  `packet.rs:167` and `lipsync.rs:549` differ in how they compute the phase, so merging them would
  change the test signals.
- `u16_to_f32` and `i32_to_f32` in `cpal_io.rs:112-120` have no second copy.
- The question upload's block level (`bins/vox-avatar/src/audience/questions/audio.rs:23-26`) is
  10 log10 of a mean square with a 1e-12 floor, taken over chunks of any length. It is not
  `pcm::rms` and not `level_db` (20 log10, 1e-5 floor), and its only twin is the test at
  `voice.rs:717`, which has another floor. Merging would change the numbers, so it stays.
- The WAV reader is already single: `ambience.rs:94`, `works_sound.rs:82` and the avatar's question
  upload (`bins/vox-avatar/src/audience/questions/audio.rs:11`) all call it.

## Migration

No re-export shim for the crate. Everything is in this workspace, so the users change and
`avatar-voice` is deleted. V1 leaves a temporary `pub use` crate only so each later bead compiles
on its own.

**Kept: the `lipsync` re-export.** `crates/avatar-voice/src/lipsync.rs:543` has
`pub use crate::wav::{decode_wav_mono, parse_wav, read_wav};`. It moves with the file and stays
(V1 and V6 must not remove it). These users reach the WAV functions through `lipsync` and need no
edit beyond what the table says for their crate name: `bins/vox-avatar/src/scene/fx.rs:46`,
`sound/voicefx.rs:252`, `sound/audio.rs:79`, `scene/bubbles.rs:706`, `cli.rs:106` (all under
`bins/vox-avatar/src/`) and `crates/vox-world/src/voice/lipsync.rs:205`. They go through
`crate::lipsync` or `vox_voice::lipsync`, so they are unchanged.

| File | Line | Change |
| --- | --- | --- |
| `Cargo.toml` | 18 | delete the `avatar-voice` workspace dependency |
| `crates/vox-world/Cargo.toml` | 24 | delete `avatar-voice.workspace = true` |
| `bins/vox-avatar/Cargo.toml` | 11 | same |
| `bins/vox-server/Cargo.toml` | 37-38 | delete `avatar-voice.workspace = true` (a dev-dependency); its comment ("the end-to-end voice test plays a real recording through the server") moves to the `vox-voice.workspace = true` line below it |
| `bins/vox-avatar/src/main.rs` | 45 | `use vox_voice::{detect, lipsync, voice};` |
| `bins/vox-avatar/src/audience/questions/audio.rs` | 10-11 | `pub use vox_voice::wav::{...}`; fix the comment |
| `bins/vox-avatar/src/sound/mod.rs` | 2 | comment names `vox-voice` |
| `bins/vox-server/tests/voice_e2e.rs` | 113 | `vox_voice::wav::read_wav` (then D5) |
| `crates/vox-world/src/client/avatar.rs` | 107 | `vox_voice::lipsync::Mouth::Rest` |
| `crates/vox-world/src/voice/lipsync.rs` | 2, 13, 205 | `vox_voice::lipsync`, `vox_voice::wav::decode_wav_mono` |
| `crates/vox-world/src/works_sound.rs` | 82, 278 | `vox_voice::wav::decode_wav_mono` |
| `crates/vox-world/src/ambience.rs` | 11, 94, 218 | same, and the comment |
| `.github/workflows/ci.yml` | 52-55 | step "Force a rebuild of vox-voice"; `touch crates/vox-voice/src/lib.rs` (its tests read `testdata/real`) |
| `Cargo.lock` | 457-459 and three users | cargo rewrites it; commit it, since CI uses `--locked` |

Docs that name `avatar-voice`:

- `AGENTS.md`: add `voice-crate.md` to the "Design documents" list; drop the layout row at line 46; rewrite the `vox-voice` row at line 49 (the eleven
  modules, "also the avatar's voice analysis, tested on `testdata/real`"); drop `avatar-voice` from
  the dependency paragraph at line 86; fix the xorshift note at line 408 once D7 is done.
- `README.md:180`: one row for `crates/vox-voice`.
- `docs/design/avatar-and-game-shared-code.md:16-17,87`: `vox-voice::lipsync`.
- `docs/design/biomes.md:306`, `docs/design/props.md:168`: `vox_voice::wav`, "as `vox-voice` has".
- `docs/design/repo-structure.md:63,117,126,236`: status **done**, history. Add one line under the
  status saying `avatar-voice` was later rolled into `vox-voice` (this file); leave the rest.
- `docs/releases/`: untouched, release notes are history.
- **`knowledge/` (okf): the lead updates it.** Ten concepts name the crate:
  `architecture/{avatar-app-runtime,system-overview,testing-and-ci,voice-and-lipsync}`,
  `decisions/{restructure-into-crates-bins-apps,world-voice-chat}`,
  `project/{overview,repository-layout}`, `status/{documentation-drift,restructure-and-follow-on-work}`.
  Writers do not touch them; the lead runs `okf validate knowledge --strict --drift`.

## Tests

- Every test of both crates keeps running: 49 `#[test]` functions by grep (27 + 22). V1 records
  `cargo test -p avatar-voice -p vox-voice` counts first and the same count must show under
  `cargo test -p vox-voice` after the move.
- The real-recording tests (`tests_real.rs`, `detect.rs`) keep reading `testdata/real` through the
  unchanged `../..` path (above), and still pin Praat pitch, mouth and laugh/sing accuracy.
- Each `pcm` and `synth` function gets a test that holds the old inline expression (copied from
  the file it came from) and asserts the same bits on a spread of inputs: silence, a tone, hiss,
  the extremes of `i16`, values past ±1.0, NaN, an empty slice. D1's test also shows the
  partial-frame difference; D2's shows the `playback.rs` difference.
- The `Analyzer` output on one real recording is compared before and after V6 (frames equal), so
  the lip-sync change is proved, not assumed.
- Browser: `cargo check -p vox-client --target wasm32-unknown-unknown` after every bead that
  changes a crate `vox-client` builds.

## Beads

Order keeps the workspace compiling after each. Each bead gets a `vox-reviewer` pass before the
lead closes it. Writers do not claim or close beads, commit, or stage (use `mv`, not `git mv`).
Run `cargo check --workspace` first in each bead and quote the real output.

**V1. Move the analysis modules into `vox-voice`.** Depends on: none.
- Read: `crates/avatar-voice/src/lib.rs`, `crates/vox-voice/src/lib.rs`, both `Cargo.toml`, `Cargo.toml:15-20`.
- Change: `mv` `lipsync.rs`, `voice.rs`, `detect.rs`, `wav.rs`, `tests_real.rs` from `crates/avatar-voice/src/`
  to `crates/vox-voice/src/`; `crates/vox-voice/src/lib.rs` (declare them, `#[cfg(test)] mod
  tests_real;`, new doc listing both groups); `crates/vox-voice/Cargo.toml` (description);
  `crates/avatar-voice/src/lib.rs` becomes `pub use vox_voice::{detect, lipsync, voice, wav};`;
  `crates/avatar-voice/Cargo.toml` (add `vox-voice.workspace = true`); `Cargo.lock`.
- Acceptance: `cargo test -p vox-voice` -> 49 passed, same count as before the move;
  `cargo check --workspace` clean.

**V2. Switch `vox-world`.** Depends on: V1.
- Read: the lines in the migration table for `vox-world` (about five small ranges).
- Change: `crates/vox-world/Cargo.toml`, `src/client/avatar.rs`, `src/voice/lipsync.rs`,
  `src/works_sound.rs`, `src/ambience.rs`: the use-lines and comments in the table.
- Acceptance: `cargo test -p vox-world voice` passes; `cargo check -p vox-client --target
  wasm32-unknown-unknown`; `grep -rn 'avatar_voice' crates/vox-world` prints nothing.

**V3. Switch `vox-avatar` and `vox-server`.** Depends on: V2. (Not parallel with V2: both edit
`Cargo.lock`, and V3's workspace check can fail while V2 is half done.)
- Read: the table rows for these two; `bins/vox-server/tests/voice_e2e.rs:108-122`.
- Change: `bins/vox-avatar/Cargo.toml`, `src/main.rs`, `src/audience/questions/audio.rs`,
  `src/sound/mod.rs`; `bins/vox-server/Cargo.toml`, `tests/voice_e2e.rs`.
- Acceptance: `cargo check --workspace` and `cargo test -p vox-server voice_e2e`;
  `grep -rn 'avatar_voice' bins` prints nothing.

**V4. Remove `avatar-voice`.** Depends on: V2, V3.
- Read: `Cargo.toml:15-20`, `.github/workflows/ci.yml:50-56`.
- Change: delete `crates/avatar-voice/`; `Cargo.toml` (line 18); `.github/workflows/ci.yml` (the touch step);
  `Cargo.lock` (cargo).
- Acceptance: `cargo check --workspace --locked`; `cargo check -p vox-client --target
  wasm32-unknown-unknown`; `cargo test -p vox-voice`;
  `grep -rn 'avatar_voice\|avatar-voice' crates bins Cargo.toml Cargo.lock .github --include=* -I` prints nothing.

**V5. The `pcm` module.** Depends on: V4.
- Read: `crates/vox-voice/src/lib.rs`, `crates/vox-voice/src/uplink.rs:1-25,86-112`, `bins/vox-avatar/src/sound/audio.rs:36-48`, `crates/vox-world/src/voice/capture.rs:10-16`.
- Change: new `crates/vox-voice/src/pcm.rs` (`mean`, `downmix`, `rms`, `level_db`, `i16_to_f32`,
  `f32_to_i16`, `f32_to_i16_round`, each with the old-formula test); `lib.rs` (declare `pcm`,
  `pub use pcm::downmix` in place of the `uplink` one); `uplink.rs` (call `pcm::downmix`, move its
  three downmix tests to `pcm.rs`); `bins/vox-avatar/src/sound/audio.rs:43` (`vox_voice::downmix`);
  `crates/vox-world/src/voice/capture.rs:13` (`use vox_voice::{Uplink, downmix}`).
- Acceptance: `cargo test -p vox-voice pcm`; `cargo check --workspace`.

**V6. Use `pcm` inside `vox-voice` (D1 to D4).** Depends on: V5.
- Read: `packet.rs:55-66,125-150`, `wav.rs:30-70,95-105`, `lipsync.rs:105-160`, `adpcm.rs:130-140`,
  `tests_real.rs` (it changes).
- Change: `packet.rs`, `wav.rs`, `lipsync.rs`, `adpcm.rs` as in D1 to D4. First add a test in
  `tests_real.rs` that runs the `Analyzer` over one recording and compares a hash of every frame
  field's `to_bits()` with a constant. Take the constant from the old code, before any edit, and
  quote it in the report. Keep the `pub use crate::wav::{...}` line in `lipsync.rs`.
- Acceptance: `cargo test -p vox-voice` all pass, real-recording tests included; `grep -n '32768\|32767' crates/vox-voice/src/{packet,wav,adpcm}.rs` shows no bare constants in non-test code.

**V7. Use `pcm` in `vox-world` (D2, D3, D6).** Depends on: V5 (after V2).
- Read: `crates/vox-world/src/voice/cpal_io.rs:104-122,225-250`, `playback.rs:205-218`, `voice/lipsync.rs:14-22,200-245`.
- Change: those three files: `cpal_io::i16_to_f32` becomes `vox_voice::pcm::i16_to_f32` (its test
  moves to `pcm.rs` if only it covered it); `playback.rs:213` calls `pcm::f32_to_i16`; `lipsync.rs`
  drops its `RATE` for `vox_voice::RATE` and the test's RMS calls `pcm::rms`.
- Acceptance: `cargo test -p vox-world voice`; `cargo check -p vox-client --target wasm32-unknown-unknown`.

**V8. The `synth` module and `vox-voice`'s tests (D7).** Depends on: V6.
- Read: the test helpers at `adpcm.rs:120-130`, `resample.rs:72-82`, `uplink.rs:66-76`,
  `packet.rs:199-211`, `lipsync.rs:547-566`, `voice.rs:684-694`.
- Change: new `crates/vox-voice/src/synth.rs` (`voice_tone`, `Xorshift32` with `new` applying `seed.max(1)`,
  tests against the old copies); `lib.rs` (`#[doc(hidden)] pub mod synth;`); the six files above replace their copies.
- Acceptance: `cargo test -p vox-voice` (same count plus the new tests); `grep -n 'fn tone(n: usize, rate' crates/vox-voice/src` prints nothing.

**V9. Shared helpers in the other crates (D2, D5, D7).** Depends on: V7, V8.
- Read: `bins/vox-server/tests/voice_e2e.rs:108-122`, `crates/vox-world/src/voice/lipsync.rs:204-216`,
  `bins/vox-avatar/src/sound/netvoice.rs:165-190`, `crates/vox-voice/src/wav.rs:50-70`,
  `bins/vox-avatar/src/audience/guest/voice.rs:140-150`.
- Change: `wav.rs` (add `decode_wav_wire` with a test: same samples as read, mono, resample by hand);
  `voice_e2e.rs` and `vox-world`'s `voice/lipsync.rs` call it; `netvoice.rs` uses `synth::voice_tone`
  and `pcm::f32_to_i16`; `bins/vox-avatar/src/audience/guest/voice.rs:147` calls `pcm::f32_to_i16`.
- Acceptance: `cargo test -p vox-server voice_e2e`; `cargo test -p vox-world voice`; `cargo test -p vox_avatar netvoice`.

**V10. Docs.** Depends on: V9. The `lib.rs` doc and the AGENTS row say eleven modules.
- Read: the doc lines listed under "Docs that name `avatar-voice`".
- Change: `AGENTS.md`, `README.md`, `docs/design/avatar-and-game-shared-code.md`,
  `docs/design/biomes.md`, `docs/design/props.md`, `docs/design/repo-structure.md`, and this file
  (status **built**, and a line saying what was kept or left).
- Acceptance: `tools/dev/check_links.sh` -> all links ok;
  `grep -rn 'avatar-voice\|avatar_voice' AGENTS.md README.md docs --include=*.md` prints only
  `docs/releases/`, the historical note in `repo-structure.md` and this file.

**Lead, after V10.** Update the ten okf concepts above, then `okf validate knowledge --strict
--drift`; run `cargo test --workspace`.
