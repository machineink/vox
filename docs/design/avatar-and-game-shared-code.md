# Design: the code Vox Avatar and the Vox game share

Status: **proposed** · 2026-12-03 · bead vox-9xt.7 · analysis only, nothing in it is built yet. Each
step in the FILE MAP is sized as one bead for `vox-writer` (see [AGENTS.md](../../AGENTS.md),
"Models and subagents"): at most eight files to read, a few to change, one acceptance command.
Line numbers are from the tree at the time of writing (HEAD plus the uncommitted `appdir` work
described in section 2, row 12); re-check them before you edit.

## 1. Summary

The avatar app (`bins/vox-avatar`, crate `vox_avatar`) already sits on the game's libraries more
than the layout table suggests. It uses `vox-world` for block meshing, fluids, biomes, plants,
portals, the world client and input actions (`bins/vox-avatar/src/app/plugins.rs:178-212`,
`bins/vox-avatar/src/main.rs:58-59,348-350,377-378`); the pose format and playback
(`bins/vox-avatar/src/network/net.rs:37`); `vox-link` for its relay socket
(`bins/vox-avatar/src/network/net.rs:69,282`); `vox-voice` for the codec
(`bins/vox-avatar/src/sound/netvoice.rs:23`); and `vox-voice::lipsync` for lip sync, which the game's voice
chat also calls (`crates/vox-world/src/voice/lipsync.rs:1-9`). Those are **already REUSE**; nothing
below touches them.

What is left is **copy-and-paste at the edges**, found by comparing function bodies:

- **Five copies** of the code that turns a `Meshes` value into glass, water, flame and solid mesh
  entities (`crates/vox-world/src/client/chunks.rs:353-398`, `.../far_rings.rs:283-327`,
  `.../portals.rs:620-638`, `bins/vox-avatar/src/scene/sets.rs:35-62`, and, for flames only,
  `.../fire_draw.rs:133-145`). They have drifted: the avatar and the portal echo keep a CPU copy of
  glass, water and flame and skip the bounds the chunk code sets.
- **Two copies** of where a hat, a face piece or a held thing goes on a head, with the same magic
  numbers (`bins/vox-avatar/src/character/wardrobe.rs:565-612`,
  `bins/vox-client/src/lib.rs:588-625`), and **three** of "glTF animations into an animation graph"
  (`bins/vox-client/src/lib.rs:472-499`, `bins/vox-avatar/src/model.rs:68-125`,
  `bins/vox-avatar/src/character/puppet.rs:70-96`).
- **Three to five** copies of the audio-device code: finding a device by name, building an input or
  output stream per sample format, linear stepping from the wire rate, and mono → 16 kHz → packets
  (`bins/vox-avatar/src/sound/audio.rs:119-241`, `.../netvoice.rs:69-130,160-205`,
  `.../audience/guest/voice.rs:99-`, `crates/vox-world/src/voice/capture.rs:42-205`,
  `.../playback.rs:20-61,172-258`).
- **The same lattice hash and value noise** twice (`crates/vox-core/src/weather.rs:326-352`,
  `crates/vox-world/src/outdoors.rs:974-993`) and **four xorshift generators** in the avatar and
  client, next to the one the repo already has (`crates/vox-art/src/rng.rs`, whose own doc says it
  replaces "the separate copies that used to live in the avatar app and the bevel code").
- **Two log writers**, where the game's is better (size cap, control characters stripped) and the
  avatar's has the problem list the game lacks.
- **Two "find the app's folder"** functions, a non-atomic settings write, and a small URL helper
  (`ws_url`) written twice.

Two opportunities are bigger than clean-up, because the avatar already has something the game lacks:

- **Auto quality**: the avatar steps its quality down when the frame rate falls; the game fixes the
  level at start (`bins/vox-avatar/src/scene/lighting.rs:573-596`, `bins/vox-client/src/lib.rs:197`).
- **Bevelled characters**: the avatar draws its voxel characters with painted bevels, stubble, hair
  and cloth detail (`bins/vox-avatar/src/character/bevel/mod.rs:1-30`); the game draws the same
  `.glb` models flat, because nothing in `vox-world` or `vox-client` does bevels (only the
  `NoBevel` marker lives there, `crates/vox-world/src/lib.rs:69-70`).

Everything else stays separate on purpose (section 6): the studio light rig, set particles, the stage
camera, the control page, the audience features, Windows-only code, the relay protocol. World voice
chat inside the avatar is deferred, not planned (row 28).

The work is 22 beads (section 5): S1 to S20, S20b and S22. S21 (world voice chat in the avatar) is
dropped and its number is not reused. They are ordered so that each leaves both apps building and
the avatar's look unchanged, except where a bead says it changes it.

## 2. Overlaps

Verdicts: **REUSE** one side has it, the other calls it; **ABSTRACT** move into a shared crate or
module; **MERGE** unify behaviour where one side improves the other; **LEAVE** different on purpose.
"Verify" names the tests; "visual" means `python3 tools/test/visual_test.py` (it needs a release
build and a display, `tools/test/visual_test.py:1-14`; it compares each picture with its reference,
mean difference under 2 of 255 and under 1% of pixels changed by more than 40,
`tools/test/visual_test.py:32-33`).

| # | Area | Avatar files | Game files | Verdict | Why | Risk | Verify |
|---|---|---|---|---|---|---|---|
| 1 | Block-mesh entities (opaque, glass, water, flame) | `bins/vox-avatar/src/scene/sets.rs:35-62` | `crates/vox-world/src/client/chunks.rs:353-398`; `.../client/far_rings.rs:283-327`; `.../portals.rs:620-638`; `.../fire_draw.rs:133-145` | **ABSTRACT** (S5, S6) | Five near-copies of "mesh → `Mesh3d` + material + `NoBevel` + bounds (+ `NotShadowCaster` for water)". The avatar's and the portal's glass, water and flame use `into_mesh` (CPU copy kept, no bounds: `sets.rs:49`, `portals.rs:634`); the chunk code uses `into_gpu_mesh` and sets bounds (`crates/vox-world/src/blocks.rs:877-935`). One helper fixes the drift. `fire_draw.rs:133-145` is the fifth copy (flames, already GPU-only with bounds); S5 moves it too. | Low. Chunk meshing is the game's hot path: the helper must add no allocation. | `cargo test -p vox-world`; `cargo check -p vox-client --target wasm32-unknown-unknown --locked`; visual (cases `yard_blocks`, `block_gallery`, `tools/test/visual_test.py:44-45`) |
| 2 | Value noise and lattice hash | none | `crates/vox-core/src/weather.rs:326-352` (`hash`, `noise`, -1..1); `crates/vox-world/src/outdoors.rs:974-993` (`tiled_noise`, 0..1, used at `:1015`) | **ABSTRACT** (S1) | Same three constants, same two mixing steps, same lattice interpolation order; only the output range differs. AGENTS.md "Known gaps" lists it. | Low if bit-identical (golden values taken first). Weather runs on server and client, so a change would desync them. | `cargo test -p vox-core`; `cargo test -p vox-world outdoors`; golden test in the new module |
| 3 | Random generators | `bins/vox-avatar/src/main.rs:288-293` (xorshift64 `rand01`, 18 lines call it in seven files: blinks and eye darts `character/face.rs:402-467`, `frame.rs:80,193`, `audience/chat/throws.rs:175-208`, `controls/commands.rs:596`, `model.rs:265`, `scene/lighting.rs:681`); `.../scene/particles.rs:226-234` (xorshift32 `r`, `range`); `.../character/bevel/mod.rs:126-139` (xorshift32 `Rng`) | `bins/vox-client/src/intro/mod.rs:276-293` (xorshift64* `Rng`); `crates/vox-art/src/rng.rs:1-40` (splitmix64, the shared one) | **MERGE** into `vox_art::Rng` (S2, S3, S4) | `vox-art::Rng` is deterministic, wasm-safe and already says it replaces these copies (`crates/vox-art/src/rng.rs:1-4`). It lacks `range(a, b)`, which two of the copies have. | Medium. Different sequences change *which* confetti and which stubble pattern you get, not their statistics. They also change the blink and eye-dart state in any snapshot, so S2 runs the whole visual suite, not one case. The visual test tolerates this only if the look is statistically the same. Reference pictures may be regenerated with `--update` only in S2, S3 and S4, only when the diff in `report.html` is explained by the random pattern, and the commit message says so (lead's ruling). | `cargo test -p vox-art`; `cargo test -p vox_avatar bevel`; the full visual suite (`tools/test/visual_test.py`, all cases) |
| 4 | Stateless scatter hashes | `bins/vox-avatar/src/settings.rs:79-85` (`hash01`, 12 callers); `.../character/bevel/mod.rs:141-150` (`hash3`) | `crates/vox-art/src/grow.rs:281-284` (`hash3`) | **LEAVE** | They hash different inputs on purpose (an index and a time's bits; a voxel and a face) so a result does not depend on draw order. Replacing them would change every placed confetti piece and every voxel's wobble for no gain. | n/a | n/a |
| 5 | Character lighting: `Level`, key/fill/rim lights | `bins/vox-avatar/src/scene/lighting.rs:36-39`; `:62-84` (`Studio`) | `crates/vox-world/src/lib.rs:72-104` (`KeyLight`, `FillLight`, `RimLight`, `Level`); `crates/vox-world/src/outdoors.rs:60` | **REUSE** (already done) | `Level` and the three light markers already live in `vox-world`. The avatar's `Studio` keeps the studio rig and hands over to `outdoors` when a world lights the scene (`lighting.rs:618-621,650`). | none | none |
| 6 | Auto quality | `bins/vox-avatar/src/scene/lighting.rs:573-596` (5 s windows, after 12 s, under 45 fps, one step down) | `bins/vox-client/src/lib.rs:197,268` (fixed `Level`: `High` on desktop, `Medium` on wasm) | **ABSTRACT** the rule (S17, into `vox-world`'s `detail.rs`), **MERGE** into the game (S18) | The rule is a pure function of `(level, fps, elapsed)`. The game gets the same safety net on weak desktops, off by default so its budgets do not move. | Medium: a game that steps down by itself changes what players see. Mitigated by opt-in and step-down only. In the game `Level` governs little at runtime (section 3.13). | `cargo test -p vox-world`; `cargo test -p vox_avatar lighting`; `VOX_FRAME_LOG` run (`bins/vox-client/src/lib.rs:1337-1342`) |
| 7 | Set particles (confetti, fireworks, hearts, weather) | `bins/vox-avatar/src/scene/particles.rs:20-120,238-245,322-720` | none: `rg -i particle` finds nothing in `crates/vox-world` or `bins/vox-client`. The game's flame is a shader on meshes (`crates/vox-world/src/fire_draw.rs:120-145`) and its rain a material (`crates/vox-world/src/outdoors.rs:183-200`). | **LEAVE** | There is nothing to share. The avatar's particles are show effects driven by chat and sets. See section 6 for rain over a world. | n/a | n/a |
| 8 | Character bevel vs block meshing | `bins/vox-avatar/src/character/bevel/` (5 files, about 2,000 lines); `bins/vox-avatar/src/scene/sets.rs:41-59` marks levels `NoBevel` | `crates/vox-world/src/lib.rs:69-70` (`NoBevel` only); `crates/vox-world/src/client/chunks.rs:364-390` | **ABSTRACT** (S19), then **MERGE** (S20, off by default; S20b turns it on for desktop) | The bevel pass belongs to the *characters*, which both apps load from the same `.glb` files (`assets/models`). Blocks already opt out. Moving it into `vox-world` lets the game draw its players with bevels, stubble, hair and cloth. | **High** for the game: it adds an atlas image, a mesh rebuild per distinct mesh, and a `PostUpdate` query. Meshes are cached by `AssetId`, so players sharing a model rebuild once (`bevel/mod.rs:175`, `bevel/apply.rs:150-162`). Must be opt-in by marker in the game, because many game meshes carry no `NoBevel`; the marker goes on the mesh entities, not the scene root (section 3.14). | `cargo test -p vox_avatar`; `cargo test -p vox-world bevel`; visual (all cases; `bevels_off` too, no reference changes in S19); `VOX_FRAME_LOG` mean, p99 and max before and after (S20) |
| 9 | Wardrobe placement | `bins/vox-avatar/src/character/wardrobe.rs:229-236` (`Fit`), `:238-244` (`load_bare`), `:291-315` (`load_fits`), `:565-612` (default fit and placement) | `bins/vox-client/src/lib.rs:583-625` (`dress`) | **ABSTRACT** (S7) | The same constants and branches twice: defaults 0.62, 0.7, 0.31, 0.25, 0.07; `head_scale = (width / 0.62).clamp(0.85, 1.35)`; moustache `mouth_y + 0.06`; clown the mean of eye and mouth; hand `(0, -0.25, 0.05)`. Both read `data/head_fit.json` and `data/bare_heads.json`. | Low. The avatar animates hats on top of the placement; only the placement moves. Two loader differences are handled in section 3.4: a missing field's default, and when the bare head's top is used. | `cargo test -p vox_avatar wardrobe`; `cargo test -p vox-world wardrobe`; manual: wear `cowboy`, `moustache`, `clown` in each app |
| 10 | Wardrobe item table | `bins/vox-avatar/src/character/wardrobe.rs:56-172` (`ITEMS`) | `data/wardrobe.json`, read at `bins/vox-client/src/lib.rs:588,603-607` | **LEAVE** (add a drift test in S7) | `data/wardrobe.json` is generated *from* the Rust table by `tools/assets/build_catalogue.py:95-100` (a regex over `wardrobe.rs`), so the two agree. Flipping the source of truth would touch five call sites (`net.rs:390`, `commands.rs:436`, `startup.rs:107`, `voicefx.rs:202`) for no behaviour gain. | n/a | test that every `ITEMS` id is in `data/wardrobe.json` |
| 11 | Animation graph from a glTF | `bins/vox-avatar/src/model.rs:68-125`; `bins/vox-avatar/src/character/puppet.rs:70-96` | `bins/vox-client/src/lib.rs:472-499` (`load_me`) | **ABSTRACT** (S8) | Three loops over `gltf.named_animations` calling `graph.add_clip(h, 1.0, graph.root)`. The avatar also needs file order and a `Face: ` filter (`model.rs:85-103`), so the helper returns them in file order, with each clip's file index, and takes a filter. | Low. `clip_order` and the "own clips from index 100" rule (`model.rs:101-103`) must not change. | `cargo test -p vox_avatar`; visual (`studio_dog`, `green_peanut`) |
| 12 | Log files and the app folder | `bins/vox-avatar/src/app/applog.rs` at HEAD: `user_dir` `:28-58`, `log` `:60-72`, `write` `:82-105`, `problems` `:107-112`, macros `:122-130` | `bins/vox-client/src/applog.rs` at HEAD: `choose_dir` `:62-86`, `Sink` `:135-173`, `format_line` `:175-179`, `open_in` `:181-185`, `write` `:200-208` | **ABSTRACT** the sink (S13); folder choice is **in flight** | Another bead is moving the folder choice (`choose_dir`, managed installs, the older-folder move) into `crates/vox-world/src/appdir.rs` (uncommitted; both applog files are being edited). What remains: the game's `Sink` caps the file at 8 MB and strips control characters from messages "that can carry text from the network" (`bins/vox-client/src/applog.rs:170-173` at HEAD). The avatar writes chat text to its log with neither protection (`bins/vox-avatar/src/app/applog.rs:82-105` at HEAD). The avatar keeps its 12-line problem list for the control page. | Low. | `cargo test -p vox_avatar`; `cargo test -p vox-world appdir`; run each app once and read `avatar.log` and `vox.log` |
| 13 | Voice: lip sync and codec | `bins/vox-avatar/src/sound/netvoice.rs:7-9,23`; `bins/vox-avatar/src/app/startup.rs` | `crates/vox-world/src/voice/lipsync.rs:1-9`; `crates/vox-voice/src/lib.rs:1-20` | **REUSE** (already done) | `vox-voice::lipsync` and `vox-voice` are the shared engines. | none | none |
| 14 | Voice: mono → 16 kHz → packets | `bins/vox-avatar/src/sound/audio.rs:37-56` (`send_tap` downmix); `.../netvoice.rs:170-205` (`Sender`) | `crates/vox-world/src/voice/capture.rs:81-91` (`downmix`), `:103-131` (`Feed`) | **ABSTRACT** (S9) | Both downmix, resample with a `Resampler`, then `Packetizer::push`. The avatar rebuilds the resampler when the mic's rate changes; the game fixes it per stream. One `vox-voice` type does both. The avatar's downmix keeps a partial last frame, the game's drops it (`capture.rs:81-91`); the shared one drops it, as the game does. | Low. Voice tests use real recordings. | `cargo test -p vox-voice`; `cargo test -p vox-world voice`; `cargo test -p vox_avatar netvoice` |
| 15 | Audio devices (cpal) | `bins/vox-avatar/src/sound/audio.rs:71-75,119-241,243-263` (mic, F32/I16/I32/U16, `device_name`, `list_mics`); `.../netvoice.rs:69-130` (output); `.../audience/guest/voice.rs:99-165` (output); `.../controls/control.rs:582-585` (device list) | `crates/vox-world/src/voice/capture.rs:42-77,135-205`; `crates/vox-world/src/voice/playback.rs:164-258`; `crates/vox-world/src/voice/device.rs:44-70` (device thread) | **ABSTRACT** (S10, S11, S12) | Five copies of "find a device whose name contains `want`", "build a stream per sample format", "step through wire-rate samples with linear interpolation". The avatar also supports `I32` input, which the game lacks. The avatar falls back to the default mic when a named one is missing (`audio.rs:124-148`); the game refuses (`capture.rs:64-77`: "a player who picked a mic should not get another"). Both rules stay, as a flag. | Medium on Windows: WASAPI behaviour differs by sample format; cannot be tested in CI. Saved device names (`mic=`, `net_output=` in `avatar_settings.txt`, and `voice.json`) must keep matching: the game matches inputs by `description().name()` (`voice/capture.rs:41-44`), its playback by the deprecated `name()` (`voice/playback.rs:166-180`), and the avatar uses `name()` throughout (`audio.rs:68-70`, `netvoice.rs:72-79`, `control.rs:584`). The shared finders match `want` against both forms (section 3.7). | `cargo test -p vox-world voice`; `cargo test -p vox_avatar`; `RUSTFLAGS="--cfg winchk" cargo check -p vox_avatar`; manual: `--list-mics`, speak, hear a guest |
| 16 | Voice playback and mixing | `bins/vox-avatar/src/sound/netvoice.rs:26-130` (`Player`: two `Jitter`s, a sum, `unsafe impl Send`) | `crates/vox-world/src/voice/playback.rs:20-146` (`Playback`: up to 16 speakers, per-voice gains, device on its own thread) | **MERGE** (S12) | `Player` is a `Playback` with two speakers and gains (1, 1). Using `Playback` removes `unsafe impl Send/Sync` (`netvoice.rs:39-40`), because the stream lives on the device thread (`device.rs:44-70`), and gives the avatar master volume and bounded speakers. | Medium: the avatar's net voices must still play on the named `net_output` device (a virtual cable for OBS, `netvoice.rs:11-14`) and hold about 120 ms (`crates/vox-voice/src/lib.rs:17-18`, `PREBUFFER`). | `cargo test -p vox-world playback`; `cargo test -p vox_avatar netvoice`; manual two-instance show with the relay |
| 17 | Sound effects | `bins/vox-avatar/src/scene/fx.rs:1-30` (a stream per effect through `guest::Playback::quiet`); `.../sound/voicefx.rs` | `crates/vox-world/src/works_sound.rs:158`, `ambience.rs:176` (Bevy `AudioPlayer`) | **LEAVE** | The avatar's effects must also feed the shorts' soundtrack (`fx.rs:1-5`, `guest/voice.rs:38-47`: `clips::program_play`), which Bevy's player cannot give. S12 changes only the device lookup in `guest/voice.rs`; this design does not change. | n/a | n/a |
| 18 | Networking | `bins/vox-avatar/src/network/net.rs:238-247` (`ws_url`), `:281-327` (`RelayDial`); `bins/vox-avatar/src/network/net.rs:37` | `crates/vox-world/src/client/link.rs:43-55` (`ws_url`); `crates/vox-link/src/lib.rs` (`spawn`, `Dial`) | Transport and poses **REUSE** (done). The scheme rewrite is **ABSTRACT** (S16), into `vox-world`'s `client/link.rs`, not `vox-link`, which is a native-only dependency of `vox-world` while `client/link.rs` also builds for wasm32. The protocols are **LEAVE**. | Both already dial through `vox_link::spawn` and apply poses with `vox_world::pose`. The relay's messages (`Msg`, session create over HTTP, `net.rs:249-270`) and the world's `ToServer`/`ToClient` are different protocols with different trust. Only the `http→ws`, `https→wss` rewrite is a copy. | Low. | `cargo test -p vox-world link`; `cargo test -p vox_avatar urls`; `cargo check -p vox-client --target wasm32-unknown-unknown --locked` |
| 19 | Settings files | `bins/vox-avatar/src/settings.rs:9-45` (key=value, `std::fs::write`); `bins/vox-avatar/src/controls/hotkeys.rs:140-155` (`hotkeys.txt`, plain `fs::write` at `:209,235`) | `crates/vox-settings/src/lib.rs:62-71` (`write_atomic`, private); `:140-199` (TOML) | **ABSTRACT** the atomic write only (S14); formats **LEAVE** | The avatar rewrites `avatar_settings.txt` and `hotkeys.txt` often with a plain `fs::write`; a crash can truncate them. `write_atomic` is the fix and already exists. The formats differ on purpose: the avatar's is a hand-edited `key=value` file the control page also writes, the game's are TOML and JSON read by the launcher. | Low. | `cargo test -p vox-settings`; `cargo test -p vox_avatar` |
| 20 | Assets, files, the app root | `bins/vox-avatar/src/main.rs:296-311` (`asset_base`), `:348-350`; reads with `std::fs` at `character/wardrobe.rs:238-244,291-315`, `character/bevel/mod.rs:223`, `scene/stage.rs:261,276` | `bins/vox-client/src/main.rs:295-308` (`find_root`); `crates/vox-world/src/files.rs:25-58,148-` (`base`, `read_string`, overlays) | **ABSTRACT** the root search (S15); **REUSE** `files::read_string` for data JSON (in S7 and S19) | Two walks from the working folder and the executable's ancestors, with different markers (avatar: `assets/models`; client: `data/blocks.json` and `assets/`). Reading game data through `files::read_string` makes resource-pack overlays and the browser's fetched files work in both. | Low. The avatar's search goes eight levels up and falls back to the executable's folder (installed copies); keep that. The client builds for wasm32, so `find_root` is `#[cfg(not(target_arch = "wasm32"))]`, and the client keeps its `canonicalize` (`main.rs:306`). | `cargo test -p vox-world files`; run each from `target/release` and from the repo root |
| 21 | Input and hotkeys | `bins/vox-avatar/src/controls/commands.rs:111` (`handle_input`); `bins/vox-avatar/src/controls/hotkeys.rs:1-30,241-260,331-360` (global, Windows) | `crates/vox-world/src/input/` (actions, bindings); used by the avatar at `plugins.rs:190` | **REUSE** (done) for world walking and building; stage keys and global hotkeys **LEAVE** | A streamer's hotkeys must work while a game has focus (`RegisterHotKey`), which the game's action layer does not do. | n/a | n/a |
| 22 | Cameras | `bins/vox-avatar/src/scene/camera.rs:1-55` (framings, two-shot, shake) | `crates/vox-world/src/client/camera.rs:28`; `bins/vox-client/src/lib.rs:444-460` | **LEAVE** | The avatar frames a character for a stream; the game follows a body. In a world the avatar runs both: `update_camera` then `world::camera` (`plugins.rs:194`). The camera spawns differ on purpose (transparent window, webcam target, depth of field: `lighting.rs:189-246`). | n/a | n/a |
| 23 | Weather and sky | `bins/vox-avatar/src/scene/particles.rs:22-52` (set weather); `bins/vox-avatar/src/app/configure.rs:488` | `crates/vox-world/src/outdoors.rs` (sky, rain, fog); `crates/vox-core/src/weather.rs` | **REUSE** (done) for worlds | In a world the avatar runs `outdoors::update` and lets it light the scene (`plugins.rs:199`, `lighting.rs:618`). Set weather particles are a separate show effect (row 7). | n/a | n/a |
| 24 | Fonts, HUD, bubbles | `bins/vox-avatar/src/scene/bubbles.rs:174`, `crowd.rs:161`, `output/cards.rs:104` (Press Start 2P); `bins/vox-avatar/src/model.rs:30-45` (text HUD) | `crates/vox-world/src/ui_fonts.rs:1-30`; `crates/vox-world/src/hud.rs:1-8` | **LEAVE** | The game's HUD is the pixel hotbar and button hints (`hud.rs:1-8`); without `HudPlugin` the world client shows a text line, which is what the avatar uses. Speech bubbles and cards exist only in the avatar. The game does not use Press Start 2P (no match in its Rust). | n/a | n/a |
| 25 | `world_glue.rs` | `bins/vox-avatar/src/world_glue.rs:1-47` | `crates/vox-world/src/lib.rs:106-140` (`WorldRender`, `LocalAvatar`) | **LEAVE** | It is the bridge itself, 47 lines, and it only fills the fields the avatar needs. It never sets `LocalAvatar.clips` or consumes `.emote` because the avatar adds no wheel (`plugins.rs:186-205`, `main.rs:377-378`). | n/a | n/a |
| 26 | `--cfg winchk` Windows code | `bins/vox-avatar/Cargo.toml:33-37`; `controls/hotkeys.rs:241,254,331,353`; `app/applog.rs:166-179`; `controls/control.rs:554-570`; `output/webcam.rs:513-560` | none: `windows-sys` appears only in the avatar's `Cargo.toml` (outside the launcher) | **LEAVE** | The webcam (OBS DirectShow shared memory), global hotkeys and console attach have no game counterpart. `winchk` exists to type-check them on Linux (`docs/avatar/PROJECT.md:429`). It must keep passing after every bead that touches `bins/vox-avatar`. | The `cfg(windows)` blocks at `webcam.rs:522` and `control.rs:554` are not under `winchk`, so Linux checking does not cover them. Existing gap, not widened. | `RUSTFLAGS="--cfg winchk" cargo check -p vox_avatar` |
| 27 | Poses, rig, face parts, remote players | `bins/vox-avatar/src/network/net.rs:37,737-799`; `bins/vox-avatar/src/character/face.rs:6` | `crates/vox-world/src/pose.rs:1-322`; `crates/vox-world/src/proto.rs` | **REUSE** (done) | `Rig`, `Stream`, `Playout`, `capture`, `put`, `FACE_PARTS`, `HZ` and `DELAY` are all `vox-world`'s (`net.rs:37`, `sim.rs:18`, `face.rs:6`). | none | none |
| 28 | Voice chat in a world, from the avatar | none | `crates/vox-world/src/voice/plugin.rs`; added by the client at `bins/vox-client/src/lib.rs:250` | **LEAVE** (deferred: a new feature with privacy implications; no bead) | The avatar can join a world (`--world`) but has no voice chat there. Sending a streamer's mic to other players is a new feature, not clean-up, and it needs its own owner decision (lead's ruling). If it is ever built, it would start after S9 to S12 and take packets from the avatar's mic through the shared `Uplink`, so two streams never share one mic. | **High**: privacy (a mic that sends to strangers), and the avatar's mic gate and noise floor. | n/a |

## 3. Targets and order dependencies

Only items that are REUSE (new), ABSTRACT or MERGE are listed. Names below are **proposed**; every
other name in this document exists in the tree today.

### 3.1 `vox_core::noise` (row 2, bead S1)

New file `crates/vox-core/src/noise.rs`, declared in `crates/vox-core/src/lib.rs`. Engine-free.

- `pub fn lattice_hash(i: i32, j: i32, k: i32, seed: u32) -> f32`: the body of
  `weather::hash` (`weather.rs:326-332`), range 0..1.
- `pub fn value_noise_periodic(x: f32, y: f32, z: f32, period: i32, seed: u32) -> f32`: the body of
  `outdoors::tiled_noise` (`outdoors.rs:974-993`), range 0..1, wrapping `i` and `k` by
  `period`.
- `weather::noise` becomes `value_noise_periodic(..) * 2.0 - 1.0` (it is `l(..) * 2.0 - 1.0` at
  `weather.rs:351`); `outdoors::tiled_noise` becomes a call.

Before deleting either copy, the writer records five outputs from each old function and puts them in
a unit test, so "bit-identical" is checked rather than assumed. Do **not** touch
`crates/vox-core/src/terrain.rs:161` or `relief.rs:98`: those are integer noises that must match
across platforms to the bit, and they take different inputs.

Order: none. Nothing else depends on it.

### 3.2 `vox_art::Rng::range` and adoption (row 3, beads S2, S3, S4)

- S2 adds `pub fn range(&mut self, lo: f32, hi: f32) -> f32 { lo + (hi - lo) * self.unit() }` to
  `crates/vox-art/src/rng.rs` (the copies have it: `particles.rs:232-234`, `bevel/mod.rs:136-138`,
  `intro/mod.rs:293-296`), and adds `vox-art = { path = "../../crates/vox-art" }` to
  `bins/vox-avatar/Cargo.toml` (it is not a dependency today; `bins/vox-avatar/Cargo.toml:6-30`).
  Then `Particles.rng: u32` (`particles.rs:126,182`) becomes a `vox_art::Rng`, with `r()` as `unit()`;
  `Avatar.rng: u64` (`main.rs:196`, init at `app/configure.rs:136`) becomes a `vox_art::Rng` and
  `rand01` calls `unit()`. `rand01` keeps its signature, so its 18 call lines need no edit:
  `character/face.rs:402-467` (blinks and eye darts), `frame.rs:80,193`,
  `audience/chat/throws.rs:175-208`, `controls/commands.rs:596`, `model.rs:265`,
  `scene/lighting.rs:681`.
- S3 replaces `bevel::Rng(u32)` (`bevel/mod.rs:126-139`) and its four seeds in
  `bevel/atlas.rs:16,43,200,248` with `vox_art::Rng::new(seed as u64)`. The seed expressions stay.
- S4 (game side, optional) replaces `intro::Rng` (`bins/vox-client/src/intro/mod.rs:276-297`) and
  adds the same dependency to the client's `Cargo.toml`. It is split out because the intro's
  recordings repeat only while the seed is fixed (`intro/mod.rs:271-273`); the sequence changes, so
  anyone comparing an old recording would see a different scatter.

Order: S2 before S3 and S4 (the dependency and `range`).

Reference rule (the lead's ruling). S2 runs the whole visual suite, because changing `rand01` can
change the blink state in any snapshot. `--update` is allowed only in S2, S3 and S4, only for cases
whose diff in `report.html` is explained by a random pattern (an RNG swap), and the bead's commit
message must say so. Any other change to a reference picture is a failure. S5 to S8 and S19 must
pass with no reference changes.

### 3.3 `vox_world::blocks::insert_part` (row 1, beads S5, S6)

In `crates/vox-world/src/blocks.rs`, next to `MeshData` (`blocks.rs:868-945`) and `Meshes`
(`blocks.rs:982-985`):

```text
pub enum MeshPart { Solid, Glass, Water, Flame }
pub struct PartMaterials { pub solid: Handle<BlockMaterial>, pub glass: Handle<StandardMaterial>,
                           pub water: Handle<WaterMaterial>, pub flame: Handle<FlameMaterial> }
impl PartMaterials { pub fn of(blocks: &Blocks) -> PartMaterials }
pub fn insert_part(e: &mut EntityCommands, mats: &PartMaterials, meshes: &mut Assets<Mesh>,
                   part: MeshPart, data: MeshData)
```

The helper takes the material handles, not `&Blocks`, because `Blocks` has no `Default`
(`blocks.rs:1535-1559`) and a unit test could not build one; a test builds `PartMaterials` from
`Handle::default()`. It does what each site does today for one part, and nothing else:

- `Solid`: `Mesh3d(meshes.add(data.into_packed_mesh()))` and `MeshMaterial3d(mats.solid.clone())`
  (`chunks.rs:364`, material `blocks.world_solid`).
- `Glass`: `into_gpu_mesh()` and `mats.glass` (`chunks.rs:372`).
- `Flame`: `into_gpu_mesh()` and `mats.flame` (`chunks.rs:379`). It needs no `NotShadowCaster`:
  `FlameMaterial::enable_shadows` is `false` (`blocks.rs:1864`).
- `Water`: `into_water_mesh()`, `mats.water` and `NotShadowCaster` (`chunks.rs:385-391`).
- Every part also gets `crate::NoBevel`, and `data.bounds()` is taken before the mesh is consumed and
  inserted as the `Aabb` (`blocks.rs:937-944`), as `chunks.rs:361-378` does.

Callers keep their own entity structure: `chunks.rs` spawns children, `far_rings.rs` uses its
`part_host` (`far_rings.rs:283-288`), `portals.rs` adds a `Transform` and `RenderLayers` first
(`portals.rs:624-637`), `fire_draw.rs` spawns with its `Name` first (`fire_draw.rs:133-145`), and the
avatar adds `Name`. The helper takes an `EntityCommands` so each
can do that.

**Behaviour change in S6**, to say out loud: the avatar's levels and the portal echo today keep a CPU
copy of glass, water and flame and compute their bounds from it (`sets.rs:46-52`,
`portals.rs:631-637`, via `into_mesh`, `blocks.rs:877-886`). After S6 they use the GPU-only form with
explicit bounds, as chunks do. Nothing reads those meshes back: `rg "into_mesh"` outside
`blocks.rs` finds only props and the editor ghost (`props.rs:710`, `editor/ghost.rs:285`), which are
not touched. The avatar's water and flame in a stage set also gain `NotShadowCaster` (water) as the
chunk code has.

Order: S5 (helper plus chunks, far rings and `fire_draw`, game only) before S6 (portals plus the
avatar).

### 3.4 `vox_world::wardrobe` (rows 9 and 10, bead S7)

New file `crates/vox-world/src/wardrobe.rs`, declared in `crates/vox-world/src/lib.rs`.

- `pub struct Fit { top, width, front, eye_y, mouth_y }` (`wardrobe.rs:229-236` in the avatar).
- `pub fn load_fits() -> HashMap<String, Fit>`, per-field defaults 0.62, 0.7, 0.31, 0.25, 0.07
  (the client's `fit(k, d)` closure, `lib.rs:589-590`; the avatar's loader defaults a *missing field*
  to 0.0 and a model that is not listed to those values, `wardrobe.rs:291-315,565-570`). The two
  differ only for an entry with a missing key. Every entry in `data/head_fit.json` (65 at the time of
  writing) has all five keys, so the per-field defaults change nothing today; the writer re-checks this
  with a short script and says so in the report. Reads through
  `vox_world::files::read_string(&files::base().join("data/head_fit.json"))`.
- `pub fn load_bare() -> HashMap<String, f32>` from `data/bare_heads.json`.
- `pub fn hat_top(fit: &Fit, bare_top: Option<f32>, has_bare_head: bool) -> f32`: where a hat sits when
  a model has its own bare head. The client uses `bare_top` only if a `Head_bare` entity exists
  (`lib.rs:620`); the avatar uses it whenever the model is listed in `bare_heads.json`
  (`wardrobe.rs:573-577`). One function holds the rule. The avatar passes `true` for `has_bare_head`
  (it keeps its behaviour), and the client passes whether it found `Head_bare`, so neither app
  changes behaviour.
- `pub enum Slot { Hat, Face, Hand }` and
  `pub fn placement(slot: Slot, id: &str, fit: &Fit) -> (Vec3, f32)`, holding the branches at
  `wardrobe.rs:601-612` and `lib.rs:608-632`: hat at `(0, top - 0.01, 0)`, face at `(0, y, front +
  0.005)` with the moustache and clown rules, hand at `(0, -0.25, 0.05)` scale 1.0, and
  `head_scale`.

The avatar keeps `Slot`'s name only if it re-exports `vox_world::wardrobe::Slot`; its `Item`,
`ITEMS`, chat commands, bounce and jiggle stay (rows 10, and section 6).

The same bead adds one test to the avatar's `wardrobe.rs` tests (`:660-765`): every `ITEMS` name is an
`id` in `data/wardrobe.json`. That makes the generated file's agreement a test instead of a
convention (`tools/assets/build_catalogue.py:95-100`).

Order: after the in-flight `appdir` commit (it also edits `crates/vox-world/src/lib.rs`). S8 follows S7
because both edit `crates/vox-world/src/lib.rs` and `bins/vox-client/src/lib.rs`.

### 3.5 `vox_world::clips` (row 11, bead S8)

New file `crates/vox-world/src/clips.rs`.

```text
pub struct ClipNode { pub name: String, pub index: usize, pub node: AnimationNodeIndex,
                      pub clip: Handle<AnimationClip> }
pub fn add_clips(graph: &mut AnimationGraph, gltf: &Gltf, keep: impl Fn(&str) -> bool) -> Vec<ClipNode>
```

It returns the clips in the file's order (`gltf.animations`, resolved to names through
`gltf.named_animations`, as `model.rs:76-103` does; unnamed clips are skipped, as there), each with
`index`, its position in `gltf.animations`. The avatar's "own clips are index 100 and up" rule tests
that file index (`model.rs:91-103`), and a position in the returned `Vec` differs from it whenever a
clip is skipped. Each clip is added with `graph.add_clip(clip, 1.0,
graph.root)`. The avatar passes `|n| true` and keeps its own `Face: ` and index-100 logic on the
result; the puppet passes `|n| CLIPS.contains(&n)` (`puppet.rs:14-30,83-88`); the game passes
`|_| true` and sorts by name, as `lib.rs:479-488` does today.

Order: after S7 (shared `lib.rs` files).

### 3.6 `vox_voice::uplink` (row 14, bead S9)

New file `crates/vox-voice/src/uplink.rs`, declared and re-exported from `crates/vox-voice/src/lib.rs` (`:1-22`).

```text
pub fn downmix(interleaved: &[f32], ch: usize, out: &mut Vec<f32>)        // capture.rs:81-91
pub struct Uplink { /* Resampler, rebuilt when the rate changes */ }
impl Uplink {
    pub fn new() -> Uplink
    pub fn push(&mut self, mono: &[f32], rate: u32, pk: &mut Packetizer, out: &mut Vec<Packet>)
}
```

`Uplink` owns only the resampler; the packetizer stays with each app. The game shares its packetizer
with the main thread behind a `Mutex`, for push-to-talk in `drain` (`capture.rs:28,229-233`), so a
type that owned it would not fit; `push` takes it as `pk` and `set_ptt` (`packet.rs:103`) is
called on it directly. `push` builds `Resampler::new(rate, RATE)` on the first call and again when
`rate` changes (`netvoice.rs:181-186`), then calls `Resampler::push` and `Packetizer::push`
(`resample.rs:45`, `packet.rs:112`). The game's `Feed` keeps its gain step
(`capture.rs:113-116`) and calls `Uplink::push`. The avatar's `Sender` calls it and keeps
`to_wire` (`netvoice.rs:135-146`). `vox-voice` stays dependency-free and wasm-safe.

Order: before S10.

### 3.7 `vox_world::voice::cpal_io` (rows 15, 16, beads S10 to S12)

New file `crates/vox-world/src/voice/cpal_io.rs`, `#[cfg(not(target_arch = "wasm32"))]` like
`capture` and `playback` (`voice/mod.rs:13-18`). It holds only what is copied:

```text
pub fn device_name(d: &cpal::Device) -> String                       // description(), not the deprecated name()
pub fn device_matches(d: &cpal::Device, want: &str) -> bool          // want against both name forms
pub fn input_names() -> Vec<String>                                  // capture.rs:51-62, audio.rs:243-263, control.rs:582
pub fn find_input(want: Option<&str>, fallback: bool) -> Result<cpal::Device, String>
pub fn find_output(want: Option<&str>) -> Result<(cpal::Device, String), String>   // (device, the name actually opened); falls back to the default, as playback.rs:172-191
pub fn open_input(dev: &cpal::Device, on: impl FnMut(&[f32], u32, usize) + Send + 'static,
                  on_err: impl FnMut(cpal::StreamError) + Send + 'static) -> Result<(cpal::Stream, u32, usize), String>
```

- Name matching. Saved settings (`mic=`, `net_output=` in `avatar_settings.txt`, and `voice.json`) hold
  device name strings written by the old code. The game matches inputs by `description().name()`
  (`capture.rs:41-44`) and lists outputs with the deprecated `name()` (`playback.rs:166-180`); the
  avatar uses `name()` everywhere. If the two forms differ on WASAPI, a streamer's virtual cable would
  silently fall back to the default output. `find_input` and `find_output` therefore match `want`
  against both forms (`device_matches`). I could not check how cpal 0.17 forms the two names on
  WASAPI; the Windows check in section 7 does.
- `find_input(want, fallback)`: with `fallback: false` an unmatched name is an error (the game,
  `capture.rs:64-77`); with `true` it uses the default (the avatar, `audio.rs:124-148`). The avatar's
  second mic passes `false` (`audio.rs:123`, "not for a second mic").
- `open_input` converts `F32`, `I16`, `I32` and `U16` to `f32` and calls `on(samples, rate,
  channels)`. The avatar's `Analyzer::process` and `send_tap` run inside `on`
  (`audio.rs:160-215`); the game's `Feed::push` runs inside it (`capture.rs:151-190`).
- Output: `Playback` (row 16) is the shared output. `playback.rs:172-258` already builds `F32` and
  `I16` streams; S10 moves its device search into `find_output` and keeps the rest.
  `find_output` returns the device and the name it actually opened, and `Playback`'s status carries
  that real name. Today `Playback` reports `Ready(want)` even after falling back to the default
  (`playback.rs:83-86`), so a misspelt cable name would read "Ready: CABLE…" while voices play on the
  speakers. The avatar's `Player` reports the device it opened (`netvoice.rs:81,47`); that must not
  be lost.

Order: S9, then S10 (module plus the game's `capture.rs` and `playback.rs`), then S11 (avatar mic) and
S12 (avatar playback and guest output), which can run in either order; S16 follows S12 (`net.rs`).

### 3.8 Avatar `Player` becomes a `Playback` (row 16, bead S12)

`bins/vox-avatar/src/sound/netvoice.rs:26-130` (`Mix`, `Player`, `open_stream`) goes. In its place
`Player` wraps `vox_world::voice::playback::Playback::start(net_output)` and its `hear` calls
`Playback::hear(who as u32, &from_wire(v), (1.0, 1.0))` (`playback.rs:108`). `to_wire`/`from_wire`
(`netvoice.rs:135-158`) and the relay's `proto::Voice` stay. The status line comes from
`Playback::status()` (`playback.rs:92`, `device.rs:15-24`), which now names the device actually
opened (section 3.7). The avatar's output errors go through `crate::problem!`, which feeds the
control page's problem list, so S12 maps a failed open and a stream error from `Playback` onto
`crate::problem!`; the game's `playback.rs` logs them with `note!` (`:197`) and keeps doing so.
`guest/voice.rs:99-165` (`open_output`, which plays a *recorded buffer* with a position counter)
keeps its own callback but calls `find_output` for the device.

### 3.9 `vox_world::applog` sink (row 12, bead S13)

Depends on the in-flight `appdir` bead landing. The writer reads the committed `appdir.rs` first and
adds to it (not a new module, so `crates/vox-world/src/lib.rs` stays untouched) only:

```text
pub struct Sink { .. }                                  // from bins/vox-client/src/applog.rs:135-173 at HEAD
pub fn format_line(stamp: &str, msg: &str) -> String    // :175-179 at HEAD
pub fn open_in(dir: &Path, file: &str, prev: &str, cap: u64) -> Sink   // :181-185 at HEAD, with the names as arguments
```

The client's `open_in` hard-codes `vox.log` and `vox.prev.log`; the avatar needs `avatar.log` and
`avatar.prev.log` (`bins/vox-avatar/src/app/applog.rs:60-72` at HEAD), so the names become
arguments. The avatar's `write` pushes through `Sink::push` (gaining the cap and the control-character
strip) and keeps its `problems` ring (`:82-105` at HEAD). `crate::note!` and `crate::problem!` stay as
the avatar's macros (AGENTS.md, "Conventions").

### 3.10 `vox_settings::write_atomic` public (row 19, bead S14)

Make `crates/vox-settings/src/lib.rs:63` `pub`. The avatar's `save_keys` (`settings.rs:39-45`) calls
it with `settings_path()`'s parent and file name, and keeps its one-line-per-key control-character
strip (`settings.rs:30-37`). `hotkeys.txt` is also written non-atomically (`hotkeys.rs:209,235`);
both writes go through `write_atomic` in the same bead. `bins/vox-avatar/Cargo.toml` gains
`vox-settings.workspace = true` (`Cargo.toml:22` names it in the workspace table).

### 3.11 `vox_world::files::find_root` (row 20, bead S15)

```text
pub fn find_root(marker: impl Fn(&Path) -> bool, exe_levels: usize) -> Option<PathBuf>
```

Gated with `#[cfg(not(target_arch = "wasm32"))]`, because the client's `main.rs` also builds for
wasm. It tries the working folder, then up to `exe_levels` ancestors of the executable, and keeps
the client's `canonicalize` (`main.rs:306`). The avatar passes
`|d| d.join("assets/models").is_dir()` and 8 (`main.rs:299-311`) and keeps its "executable's own
folder" fallback; the client passes `data/blocks.json` and `assets/` and 4 (`main.rs:295-308`). The
avatar's other `std::fs` reads of game data (`wardrobe.rs:238-244,291-315`, `bevel/mod.rs:223`) move
to `files::read_string` as part of S7 and S19.

### 3.12 `ws_scheme` in `vox-world` (row 18, bead S16)

`pub fn ws_scheme(url: &str) -> String` in `crates/vox-world/src/client/link.rs` (it is re-exported
as `vox_world::client::ws_scheme`, `client/mod.rs:43`): `http://` → `ws://`, `https://` → `wss://`, an
existing `ws://` or `wss://` unchanged, a bare host gets `ws://` (`link.rs:43-55`, `net.rs:238-247`).
It does not go in `vox-link`: `vox-link` is a native-only dependency of `vox-world`
(`crates/vox-world/Cargo.toml`, under `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`),
while `client/link.rs` builds for wasm32 (`client/mod.rs:29`, no cfg) and its `ws_url` runs in the
browser (travel at `client/mod.rs:1064,1239,1334`; `bins/vox-client/src/main.rs:88`). A helper in
`vox-link` would break that build. The avatar already depends on `vox-world`. The game's `ws_url` adds
`/ws` after it; the avatar's appends its own path. Neither trims differently after the change: the
game trims whitespace and one trailing `/` first (`link.rs:44`), so it does that before calling.

### 3.13 `vox_world::detail::auto_level` (row 6, beads S17, S18)

In `crates/vox-world/src/detail.rs` (not `lib.rs`: that keeps S17 out of the `lib.rs` chain; `Level`
is `crate::Level`, `lib.rs:80-104`):

```text
pub const AUTO_SETTLE_S: f32 = 12.0;   // lighting.rs:583
pub const AUTO_WINDOW_S: f32 = 5.0;    // lighting.rs:581
pub const AUTO_MIN_FPS: f32 = 45.0;    // lighting.rs:583
pub fn auto_level(level: Level, fps: f32, elapsed_s: f32) -> Option<Level>   // one step down, or None
```

The avatar's `update` calls it instead of the inline test (`lighting.rs:573-596`) and keeps its
`Local<(f32, f32, f32)>` window counter and its status message. S18 (the game) adds a counter system
and a `--quality <low|medium|high|auto>` flag in `bins/vox-client`. With `auto` it sets
`WorldRender.level` (`lib.rs:268`). The default stays as today (`High` on desktop, `Medium` on wasm,
`lib.rs:197`), so no player's frame budget changes unless they ask.

In the game, `Level` controls little at runtime, so S18 says what each step saves:

- **Bloom and HDR** are set once at Startup, for `Medium` and up (`bins/vox-client/src/lib.rs:458-460`).
  S18 removes `Bloom` and `Hdr` from the camera when it steps down to `Low`, as the avatar does
  through its `cams` query. That is what the step to `Low` saves.
- **Shadows** need `Medium` (`outdoors.rs:1565`), so the step from `Medium` to `Low` drops them.
- **Volumetric fog** needs `High` (`outdoors.rs:1963`), so the step from `High` to `Medium` drops it.
- The heavy costs (draw distance, far field, texture size) are governed by `detail::Profile`, which
  `auto` does not change. A weak desktop may therefore gain less than the avatar does.

### 3.14 `vox_world::bevel` (row 8, beads S19, S20, S20b)

S19 is a move with `git mv` of `bins/vox-avatar/src/character/bevel/{mod,atlas,mesh,apply,tests}.rs`
to `crates/vox-world/src/bevel/`, then fixing the imports. Its only avatar dependencies are:

- `crate::asset_base()` (`bevel/mod.rs:223`) → `vox_world::files::base()` and `files::read_string`.
- `crate::lighting::{Studio, CORNER_AO, ROUGHNESS, Level}` (`bevel/apply.rs:88,96,105,144,249`) → a
  small resource `BevelInputs { studio_on: bool, level: Level }` that the avatar fills from `Studio`
  each frame (one system before `bevel::apply`, `plugins.rs:135`), plus `CORNER_AO` and `ROUGHNESS`
  moving to the module (their values, `lighting.rs:36-37`, are 0.75 and 0.5).
- `NoBevel` is already in `vox-world` (`lib.rs:69-70`; `bevel/mod.rs:293` re-exports it).

The avatar then has `pub use vox_world::bevel;` in `main.rs`, so every `crate::bevel::` path keeps
working (the `use character::{.., bevel}` at `main.rs:41`, `sets.rs:41-59`, `plugins.rs:135`,
`configure.rs:413`).

`apply` today picks up every mesh without `Bevelled` or `NoBevel` (`apply.rs:70-79`). That is right for
the avatar and wrong for the game, whose props, entities and editor ghosts carry no `NoBevel`. The
first idea was a runtime check on the scene root. It does not work: the `fresh` query matches the
entities that carry `Mesh3d` and `MeshMaterial3d` (`apply.rs:70-79`), which are descendants the scene
spawns, while the root carries only `WorldAssetRoot` (`bins/vox-client/src/lib.rs:494`,
`crates/vox-world/src/pose.rs:283`). A runtime `Has<Bevellable>` test would also walk every unmarked
game mesh every frame. So:

- **S19** makes `apply` (and the plugin that adds it) generic over a query filter,
  `apply::<F: QueryFilter>`. The avatar uses `()`; the game uses `With<Bevellable>`. `Bevellable` is a
  marker component defined in the module. There is no scope enum.
- **S20** adds a `WorldInstanceReady` observer that puts `Bevellable` on every descendant that has a
  `Mesh3d`. It is hooked in `on_ready` (`bins/vox-client/src/lib.rs:505`), for remote players
  (`crates/vox-world/src/pose.rs:283`) and for worn items spawned by `dress`
  (`bins/vox-client/src/lib.rs:588-625`).

S20 ships **off by default**, turned on with `--bevel on` (a settings key is not added: it would touch
`vox-settings`, which no bead here changes). Default-on would change every desktop player's look and
frame cost, which conflicts with "no regression in frame budgets", and `Profile::Desktop`
(`crates/vox-world/src/detail.rs:18-22`) also covers the Steam Deck, which `detail.rs` cannot tell
apart (the client has `SteamEnv`, `lib.rs:216`). **S20b** flips the default for desktop, the Deck
excluded, only after the measured run in S20's acceptance passes and its numbers are in the commit
message. Browser and mobile stay off.

Two one-off costs must not land on a frame (S20 handles both):

- The atlas is painted on the first `apply`: three 1024² images with 7 mips, one of them
  `Rgba16Float` (`bevel/atlas.rs:425-445`). It is built lazily, on the first marked mesh, so a game
  with the option off never pays it.
- Each distinct model rebuilds its mesh on the main thread when it first comes into view. The rebuilds
  per frame are capped, as `fire_draw` caps its own with `REBUILDS_PER_FRAME`
  (`fire_draw.rs:127`). The cap is a field of `BevelInputs`; the avatar sets it to `usize::MAX`, so
  its behaviour does not change.

Order: S3 (so the `Rng` is already shared), S15 and S17 (they touch the avatar's `main.rs` and
`lighting.rs`), S8 (it edits `crates/vox-world/src/lib.rs`), then S19, then S20 (after S18, which also
edits the client's `lib.rs`), then S20b.

### 3.15 Deferred: world voice in the avatar (row 28)

Not planned and not a bead (lead's ruling). Sending a streamer's microphone to other players in a
world is a new feature with privacy implications, so it needs its own owner decision and its own
design. The pieces it would reuse (`Uplink`, the shared device code) are built by S9 to S12 either
way. Nothing in this document prepares for it beyond that.

## 4. What does not move (and why)

See section 6. The reasons are in the rows above; section 6 collects them.

## 5. FILE MAP

Each bead: **deps**, **read** (at most eight, with ranges), **change**, **do**, **accept**. AGENTS.md
says never to run two writers on the same files at once, so the dependencies below are chosen so that
no two beads that edit the same file can run together: the files shared between beads are
`bins/vox-avatar/Cargo.toml` and `src/main.rs` (S2, S14, S15, S19), `bins/vox-client/src/main.rs`
(S15, S18, S20), `bins/vox-client/src/lib.rs` (S7, S8, S18, S20, S20b),
`bins/vox-avatar/src/network/net.rs` (S12, S16), `bins/vox-avatar/src/scene/lighting.rs` (S17, S19) and
`crates/vox-world/src/lib.rs` (the in-flight `appdir` bead, S7, S8, S19). `winchk` means
`RUSTFLAGS="--cfg winchk" cargo check -p vox_avatar`; run it after every bead that changes
`bins/vox-avatar`.

Two rules apply to the beads they name.

- **Reference pictures.** `python3 tools/test/visual_test.py --update` may be used only in S2, S3 and
  S4 (RNG swaps), only when the diff in `report.html` is explained by the random pattern, and the
  commit message must say so. S5 to S8 and S19 must pass with no reference changes.
- **Windows-only audio paths** (WASAPI, the OBS virtual cable: S9 to S12). The bead's acceptance is
  `RUSTFLAGS="--cfg winchk" cargo check -p vox_avatar` plus unit tests of the pure parts. The manual
  Windows check is the owner's, listed in section 7.

### S1. Shared value noise (vox-core)

- deps: none.
- read: `crates/vox-core/src/weather.rs:320-352`; `crates/vox-world/src/outdoors.rs:970-1020`;
  `crates/vox-core/src/lib.rs` (the `pub mod` list).
- change: new `crates/vox-core/src/noise.rs`; `crates/vox-core/src/lib.rs`;
  `crates/vox-core/src/weather.rs`; `crates/vox-world/src/outdoors.rs`.
- do: (1) before editing, write a throw-away test that prints `weather::noise` and
  `outdoors::tiled_noise` for five fixed inputs each (including a negative coordinate and a period
  wrap); copy the numbers. (2) Create `lattice_hash` and `value_noise_periodic` (section 3.1).
  (3) Make both old functions call them. (4) Put the five recorded numbers per function into a test in
  `noise.rs` and in the callers' old modules.
- accept: `cargo test -p vox-core && cargo test -p vox-world outdoors` -> all pass, including the
  recorded values.

### S2. `vox_art::Rng::range`; the avatar's particle and `rand01` generators

- deps: none. (First on `bins/vox-avatar/Cargo.toml` and `src/main.rs`.)
- read: `crates/vox-art/src/rng.rs:1-60`; `bins/vox-avatar/src/scene/particles.rs:112-135,176-184,222-236`;
  `bins/vox-avatar/src/main.rs:190-200,284-294`; `bins/vox-avatar/src/app/configure.rs:130-138`;
  `bins/vox-avatar/Cargo.toml:6-30`.
- change: `crates/vox-art/src/rng.rs`; `bins/vox-avatar/Cargo.toml`;
  `bins/vox-avatar/src/scene/particles.rs`; `bins/vox-avatar/src/main.rs`;
  `bins/vox-avatar/src/app/configure.rs`.
- do: (1) add `range` and a test (`range(2.0, 3.0)` stays in `[2, 3)` over 1,000 draws). (2) Add the
  `vox-art` path dependency. (3) Replace `Particles.rng: u32` with `vox_art::Rng` (seed
  `0x2545_f491`), `r()` calling `unit()`, `range` calling `Rng::range`; keep the call sites
  unchanged. (4) Replace `Avatar.rng: u64` with `vox_art::Rng` (seed `0x9E3779B97F4A7C15`) and
  `rand01` with `unit()`.
- accept: `cargo test -p vox-art && cargo test -p vox_avatar` -> pass; `winchk`; then the **full**
  visual suite, `python3 tools/test/visual_test.py` (all cases, not one), because `rand01` has 18
  call lines in seven files (blinks and eye darts, throws, commands, frame, lighting, model) and
  any snapshot's blink state can change -> within tolerance. If a case fails only because a random
  pattern differs, look at its diff in `report.html`; if that explains it, re-run with `--update`
  for those cases and say so in the commit message (the reference rule above). Any other diff is a
  failure.

### S3. Bevel uses the shared generator

- deps: S2.
- read: `bins/vox-avatar/src/character/bevel/mod.rs:120-150`;
  `bins/vox-avatar/src/character/bevel/atlas.rs:10-50,195-255`;
  `bins/vox-avatar/src/character/bevel/tests.rs:195-260`; `crates/vox-art/src/rng.rs:1-45`.
- change: `bins/vox-avatar/src/character/bevel/mod.rs`; `bins/vox-avatar/src/character/bevel/atlas.rs`.
- do: delete `struct Rng(u32)` (`mod.rs:126-139`); at the four use sites (`atlas.rs:16,43,200,248`)
  build `vox_art::Rng::new(<the same seed expression> as u64)` and call `unit()` / `range()`. Keep
  `hash3` (row 4).
- accept: `cargo test -p vox_avatar bevel` -> pass; then the full visual suite (`python3
  tools/test/visual_test.py`) -> pass. `--update` only for cases whose diff in `report.html` is the
  stubble or cloth pattern from the new generator, with that said in the commit message.

### S4. The studio intro uses the shared generator (game, optional)

- deps: S2.
- read: `bins/vox-client/src/intro/mod.rs:268-300,465-490`; `bins/vox-client/Cargo.toml`;
  `crates/vox-art/src/rng.rs:1-45`.
- change: `bins/vox-client/src/intro/mod.rs`; `bins/vox-client/Cargo.toml`.
- do: replace `intro::Rng` with `vox_art::Rng` (keep `IntroSeed`; build with `Rng::new(seed)`); keep
  the `unit` and `range` names. Add the path dependency.
- accept: `cargo test -p vox-client intro` -> pass;
  `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok. If a reference picture
  of the intro changes, `--update` only when the only change is the random pattern, and the commit
  message says so.

### S5. `insert_part` and the game's chunk and far-ring meshes

- deps: none.
- read: `crates/vox-world/src/blocks.rs:868-945,975-990,1535-1552,1854-1867`;
  `crates/vox-world/src/client/chunks.rs:345-400`; `crates/vox-world/src/client/far_rings.rs:262-330`.
- change: `crates/vox-world/src/blocks.rs`; `crates/vox-world/src/client/chunks.rs`;
  `crates/vox-world/src/client/far_rings.rs`; `crates/vox-world/src/fire_draw.rs`.
- do: add `MeshPart`, `PartMaterials` and `insert_part` as in section 3.3, with a unit test (the
  materials built from `Handle::default()`) that each part gets a mesh, a material, `NoBevel`, and
  (for water) `NotShadowCaster`, and that `Aabb` is set when the mesh has faces. Replace the four
  blocks in `chunks.rs:361-398` and `far_rings.rs:283-322`, and the flame spawn in
  `fire_draw.rs:133-145` (the fifth copy; add `fire_draw.rs:120-150` to what you read). Keep
  `part_host` and the `parts`/`entities` counting.
- accept: `cargo test -p vox-world && cargo check -p vox-client --target wasm32-unknown-unknown
  --locked` -> pass; the visual suite passes with no reference changes. Then a measured run: `VOX_FRAME_LOG=/tmp/before.csv` (HEAD) and
  `/tmp/after.csv` (the branch) over the same walk in `yard`; mean frame time within noise
  (`bins/vox-client/src/lib.rs:1337-1342` says how).

### S6. Portals and the avatar's stage sets use `insert_part`

- deps: S5.
- read: `crates/vox-world/src/portals.rs:606-645`; `bins/vox-avatar/src/scene/sets.rs:1-65`;
  `crates/vox-world/src/blocks.rs` (the `insert_part` from S5).
- change: `crates/vox-world/src/portals.rs`; `bins/vox-avatar/src/scene/sets.rs`.
- do: replace `portals.rs:622-638` and `sets.rs:38-53` with calls (portals first spawns with
  `Transform::from_translation(o)` and `layer.clone()`; the avatar adds `Name::new("level")`,
  `"level glass"`, `"level water"`, `"level fire"` after). Keep the sky and the `s.spawned` list.
- accept: `cargo test -p vox-world && cargo test -p vox_avatar` -> pass; `winchk`;
  `python3 tools/test/visual_test.py --only yard_blocks` and `--only block_gallery` -> pass, with no
  reference changes.

### S7. `vox_world::wardrobe`: placement shared

- deps: the in-flight `appdir` bead is committed (it edits `crates/vox-world/src/lib.rs` too).
  Do not start before.
- read: `bins/vox-avatar/src/character/wardrobe.rs:225-320,520-640,655-765`;
  `bins/vox-client/src/lib.rs:560-650`; `crates/vox-world/src/files.rs:25-58,145-160`;
  `data/head_fit.json` (first 12 lines); `tools/assets/build_catalogue.py:95-100`.
- change: new `crates/vox-world/src/wardrobe.rs`; `crates/vox-world/src/lib.rs`;
  `bins/vox-avatar/src/character/wardrobe.rs`; `bins/vox-client/src/lib.rs`.
- do: write `Fit`, `load_fits`, `load_bare`, `hat_top`, `Slot`, `placement` (section 3.4) with tests
  for the moustache, clown, default-fit and bare-head cases. First check that every entry in
  `data/head_fit.json` has all five keys (so the per-field default is behaviour-neutral) and say so
  in the report. Have `dress` (`lib.rs:588-625`) and the avatar's `update` (`wardrobe.rs:565-612`)
  call `hat_top` and `placement`. Move `load_fits`/`load_bare` to
  `files::read_string`. Port the two avatar tests that read the JSON
  (`wardrobe.rs:733-765`) to use the shared loaders, and add the `ITEMS` vs `data/wardrobe.json`
  test.
- accept: `cargo test -p vox-world wardrobe && cargo test -p vox_avatar wardrobe` -> pass; `winchk`;
  the visual suite passes with no reference changes; manual: in each app wear `cowboy`, `moustache` and `clown` on `blue.glb` and `dog.glb` and compare
  with HEAD screenshots (hats and face pieces are not in the visual cases).

### S8. `vox_world::clips`: one animation-graph builder

- deps: S7 (shared `crates/vox-world/src/lib.rs` and `bins/vox-client/src/lib.rs`).
- read: `bins/vox-avatar/src/model.rs:60-130`; `bins/vox-avatar/src/character/puppet.rs:10-35,66-100`;
  `bins/vox-client/src/lib.rs:466-502`; `crates/vox-world/src/lib.rs:25-60`.
- change: new `crates/vox-world/src/clips.rs`; `crates/vox-world/src/lib.rs`;
  `bins/vox-avatar/src/model.rs`; `bins/vox-avatar/src/character/puppet.rs`;
  `bins/vox-client/src/lib.rs`.
- do: write `add_clips` (section 3.5) with a unit test that builds a `Gltf`-free case by passing
  the filter a list of names (split the name-resolution so it can be tested without a glTF: a pure
  `fn order(named: &[(String, usize)], count: usize) -> Vec<(String, usize)>` returning each name
  with its file index is enough; the test includes a skipped unnamed clip, so a position in the
  result differs from the file index). `ClipNode` has `index` (section 3.5). Replace the three
  loops; keep `av.clip_order`, `av.own_clips` (file index >= 100, taken from `ClipNode::index`) and
  the `Face: ` filter in the avatar.
- accept: `cargo test -p vox_avatar && cargo test -p vox-world clips` -> pass; `winchk`;
  `python3 tools/test/visual_test.py --only studio_dog` and `--only green_peanut` -> pass, with no
  reference changes;
  `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok.

### S9. `vox_voice::uplink`

- deps: none.
- read: `crates/vox-voice/src/lib.rs`; `crates/vox-voice/src/resample.rs:1-60`;
  `crates/vox-voice/src/packet.rs:60-130`; `crates/vox-world/src/voice/capture.rs:78-135,206-250`;
  `bins/vox-avatar/src/sound/netvoice.rs:160-212`; `bins/vox-avatar/src/sound/audio.rs:28-56`.
- change: new `crates/vox-voice/src/uplink.rs`; `crates/vox-voice/src/lib.rs`;
  `crates/vox-world/src/voice/capture.rs`; `bins/vox-avatar/src/sound/netvoice.rs`;
  `bins/vox-avatar/src/sound/audio.rs`.
- do: write `downmix` and `Uplink` (section 3.6; `Uplink::push` takes the caller's `&mut Packetizer`);
  tests: a 48 kHz tone gives the same packets as resampling and packetizing by hand; a rate change
  mid-stream rebuilds the resampler. Make `Feed` call them (keep the gain and its shared
  `Mutex<Packetizer>`) and `Sender::start` call `Uplink::push`; `send_tap`'s downmix calls
  `downmix`.
- accept: `cargo test -p vox-voice && cargo test -p vox-world voice && cargo test -p vox_avatar
  netvoice` -> pass; `winchk`; `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok.
  Windows-only audio rule (section 5): `winchk` plus the unit tests of the pure parts is the
  acceptance; the manual Windows check is the owner's (section 7).

### S10. `cpal_io`, and the game's capture and playback use it

- deps: S9.
- read: `crates/vox-world/src/voice/capture.rs:40-80,135-210`;
  `crates/vox-world/src/voice/playback.rs:160-260`; `crates/vox-world/src/voice/device.rs:1-75`;
  `crates/vox-world/src/voice/mod.rs`; `bins/vox-avatar/src/sound/audio.rs:60-75,119-215`.
- change: new `crates/vox-world/src/voice/cpal_io.rs`; `crates/vox-world/src/voice/mod.rs`;
  `crates/vox-world/src/voice/capture.rs`; `crates/vox-world/src/voice/playback.rs`.
- do: write `device_name`, `device_matches`, `input_names`, `find_input`, `find_output` and
  `open_input` (section 3.7), with the I32 and U16 conversions as pure functions with unit tests (the
  avatar's formulas: `v / 2147483648.0`, `(v - 32768.0) / 32768.0`). `find_input` and `find_output`
  match `want` against both name forms; `find_output` returns the name it actually opened, and
  `Playback`'s status carries it (so a fallback to the default is visible, not `Ready(want)`). Make `capture::open` and `playback::open_stream`
  call them; the game's rule "a named mic that matches nothing is an error" stays (`fallback:
  false`). Gate the module for non-wasm.
- accept: `cargo test -p vox-world voice` -> pass (including a pure test of the both-forms name
  match and of the fallback's reported name);
  `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok (the module must not
  compile there); `winchk`. Windows-only audio rule (section 5): no further automated check; the
  Windows check is the owner's (section 7).

### S11. The avatar's microphone uses `cpal_io`

- deps: S10.
- read: `bins/vox-avatar/src/sound/audio.rs:1-30,60-262`; `bins/vox-avatar/src/controls/control.rs:575-600`;
  `crates/vox-world/src/voice/cpal_io.rs`.
- change: `bins/vox-avatar/src/sound/audio.rs`; `bins/vox-avatar/src/controls/control.rs`.
- do: replace `start_input`'s device search and its four-format `match` with `find_input(want,
  fallback)` and `open_input`, keeping the thread, `MicShared`, the error slot and the `running`
  flag; `list_mics` and the control page's device list use `input_names`/`device_name`. Keep `--wav`
  (`start_wav`, `audio.rs:77-117`) untouched.
- accept: `cargo test -p vox_avatar` -> pass; `RUSTFLAGS="--cfg winchk" cargo check -p vox_avatar`
  -> ok. Windows-only audio rule (section 5): that, plus the unit tests of the pure parts (the sample
  conversions, the name match), is the acceptance. The manual Windows check (`--list-mics` lists
  the same devices as at HEAD; a `mic=` saved at HEAD still selects the same device; the mouth follows
  your voice; `--wav` still works) is the owner's, in section 7.

### S12. The avatar's playback uses `Playback`

- deps: S10 (and, through S10, S9, which also edits `netvoice.rs`).
- read: `bins/vox-avatar/src/sound/netvoice.rs:1-160,205-262`;
  `bins/vox-avatar/src/audience/guest/voice.rs:95-165`;
  `crates/vox-world/src/voice/playback.rs:60-160`; `crates/vox-world/src/voice/device.rs:10-40`;
  `bins/vox-avatar/src/network/net.rs:600-620`.
- change: `bins/vox-avatar/src/sound/netvoice.rs`; `bins/vox-avatar/src/audience/guest/voice.rs`;
  `bins/vox-avatar/src/network/net.rs`.
- do: replace `Mix`, `Player`'s body and `open_stream` with a wrapper over `Playback` (section 3.8);
  remove the `unsafe impl Send/Sync`; adapt the call at `net.rs:610-611` to the status enum, which
  now names the device actually opened; map a failed open and a stream error from `Playback` onto
  `crate::problem!` so they reach the control page's problem list. Make `open_output` use
  `find_output`. The two tests at `netvoice.rs:227-262` keep passing unchanged.
- accept: `cargo test -p vox_avatar && cargo test -p vox-world playback` -> pass;
  `RUSTFLAGS="--cfg winchk" cargo check -p vox_avatar` -> ok. Windows-only audio rule (section 5):
  that plus the unit tests of the pure parts is the acceptance. The manual check (host a show and
  join it from a second instance on one machine; both voices play on the chosen `net_output`; a
  `net_output` saved at HEAD still selects the same device; no echo through the other instance's
  mic) is the owner's, in section 7.

### S13. The avatar's log gets the game's sink

- deps: the in-flight `appdir` bead is committed. Do not start before.
- read: `crates/vox-world/src/appdir.rs` (as committed); `bins/vox-client/src/applog.rs` (as committed);
  `bins/vox-avatar/src/app/applog.rs` (as committed); `bins/vox-client/src/main.rs` (the `applog::init`
  call).
- change: `crates/vox-world/src/appdir.rs` (add to it; do not add a module, so `crates/vox-world/src/lib.rs`
  is not touched); `bins/vox-client/src/applog.rs`; `bins/vox-avatar/src/app/applog.rs`.
- do: move `Sink`, `format_line` and `open_in` there (section 3.9), with their existing tests; make the
  avatar's `write` call `Sink::push`; keep the problem list, the 12-line limit, `open_url`,
  `open_folder` and `attach_console_for_cli` in the avatar.
- accept: `cargo test -p vox-world && cargo test -p vox_avatar && cargo test -p vox-client` -> pass;
  `winchk`; manual: put a line containing `\x1b[31m` through the control page's chat inject and read
  that `avatar.log` shows no escape character.

### S14. Atomic settings write; lock hygiene

- deps: S2 (both edit `bins/vox-avatar/Cargo.toml`).
- read: `bins/vox-avatar/src/settings.rs:1-70`; `crates/vox-settings/src/lib.rs:55-75`;
  `bins/vox-avatar/Cargo.toml:6-30`; `bins/vox-avatar/src/controls/hotkeys.rs:330-345`.
- change: `crates/vox-settings/src/lib.rs`; `bins/vox-avatar/Cargo.toml`;
  `bins/vox-avatar/src/settings.rs`; `bins/vox-avatar/src/controls/hotkeys.rs`.
- do: make `write_atomic` `pub`; add `vox-settings.workspace = true`; `save_keys` calls
  `write_atomic(dir, name, &text)`; in `hotkeys.rs` route both `hotkeys.txt` writes (`:209,235`)
  through `write_atomic` too, and replace the one `.lock().unwrap()` (`:338-339`) with
  `lock().unwrap_or_else(|e| e.into_inner())` (AGENTS.md "Conventions").
- accept: `cargo test -p vox-settings && cargo test -p vox_avatar` -> pass; `winchk`.

### S15. One root-finding function

- deps: S2 (both edit `bins/vox-avatar/src/main.rs`).
- read: `bins/vox-avatar/src/main.rs:296-312`; `bins/vox-client/src/main.rs:295-310`;
  `crates/vox-world/src/files.rs:20-60`.
- change: `crates/vox-world/src/files.rs`; `bins/vox-avatar/src/main.rs`; `bins/vox-client/src/main.rs`.
- do: add `find_root` (section 3.11, `#[cfg(not(target_arch = "wasm32"))]`) with tests on a temporary
  folder tree; call it from both. Keep the avatar's fall back to the executable's folder and the
  client's `canonicalize` (`main.rs:306`).
- accept: `cargo test -p vox-world files && cargo test -p vox-client` -> pass; `winchk`;
  `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok; run each from the repo
  root and from `target/release` -> both find `assets/`.

### S16. `ws_scheme`

- deps: S12 (both edit `bins/vox-avatar/src/network/net.rs`).
- read: `crates/vox-world/src/client/link.rs:38-60`; `crates/vox-world/src/client/mod.rs:25-45`;
  `bins/vox-avatar/src/network/net.rs:236-248,888-902`.
- change: `crates/vox-world/src/client/link.rs`; `bins/vox-avatar/src/network/net.rs`. (Not
  `vox-link`: section 3.12.)
- do: add `pub fn ws_scheme` in `client/link.rs` with tests for the five forms in section 3.12; make
  `ws_url` there and the avatar's `ws_url` in `net.rs` use it (`vox_world::client::ws_scheme`).
- accept: `cargo test -p vox-world link && cargo test -p vox_avatar urls` -> pass; `winchk`;
  `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok (this is the check that
  would have failed with the helper in `vox-link`).

### S17. `auto_level` in `vox-world`; the avatar calls it

- deps: none. (`auto_level` goes in `detail.rs`, so this bead does not edit
  `crates/vox-world/src/lib.rs` and is not in that chain.)
- read: `crates/vox-world/src/lib.rs:78-104`; `crates/vox-world/src/detail.rs:1-60`;
  `bins/vox-avatar/src/scene/lighting.rs:536-600,770-800`.
- change: `crates/vox-world/src/detail.rs`; `bins/vox-avatar/src/scene/lighting.rs`.
- do: add the constants and `auto_level` (section 3.13), with tests for: `High` at 30 fps after 20 s
  goes to `Medium`; `Medium` goes to `Low`; `Low` stays; 30 fps at 5 s does nothing; 60 fps does
  nothing. Replace the inline test at `lighting.rs:581-596`.
- accept: `cargo test -p vox-world && cargo test -p vox_avatar lighting` -> pass; `winchk`.

### S18. The game can run on `quality auto` (opt-in)

- deps: S17, S15 (client `main.rs`), S8 (client `lib.rs`).
- read: `bins/vox-client/src/lib.rs:190-200,262-296,410-444`; `bins/vox-client/src/main.rs` (the flag
  parser; find it with `rg -n "parse_args|--detail"`);
  `crates/vox-world/src/lib.rs:78-125`.
- change: `bins/vox-client/src/lib.rs`; `bins/vox-client/src/main.rs`.
- do: add `--quality <low|medium|high|auto>` (default: today's level); with `auto`, a system counts
  real frames in 5-second windows and calls `auto_level`, writing `WorldRender.level`; log the step
  with `vox_world::note!`. Never raises the level. When it steps down to `Low` it removes `Bloom`
  and `Hdr` from the camera, as the avatar does through its `cams` query; the other steps are
  described in section 3.13 (shadows need `Medium`, volumetric fog `High`).
- accept: `cargo test -p vox-client && cargo check -p vox-client --target wasm32-unknown-unknown
  --locked` -> pass; a `VOX_FRAME_LOG` run with `--quality auto` on a throttled GPU shows the step
  down; a run without the flag is unchanged.

### S19. Move the bevel pass into `vox-world`

- deps: S3, S8, S15, S17 (S8 for `crates/vox-world/src/lib.rs`; S15 for the avatar's `main.rs`; S17
  for `lighting.rs`).
- read: `bins/vox-avatar/src/character/bevel/mod.rs:1-60,160-301`;
  `bins/vox-avatar/src/character/bevel/apply.rs:55-165`; `crates/vox-world/src/lib.rs:25-70`;
  `bins/vox-avatar/src/app/plugins.rs:128-140`; `bins/vox-avatar/src/app/configure.rs:405-445`;
  `bins/vox-avatar/src/scene/lighting.rs:30-40`.
- change: `git mv` the five files in `bins/vox-avatar/src/character/bevel/` to
  `crates/vox-world/src/bevel/`; `crates/vox-world/src/lib.rs`; `bins/vox-avatar/src/main.rs`;
  `bins/vox-avatar/src/character/mod.rs`; `bins/vox-avatar/src/scene/lighting.rs` (a system that
  fills `BevelInputs`).
- do: fix imports; add `BevelInputs` and the `Bevellable` marker, and make `apply` generic over a
  query filter, `apply::<F: QueryFilter>` (section 3.14; the avatar uses `()`); move `CORNER_AO` and
  `ROUGHNESS` (the avatar's `lighting.rs` re-exports them); replace `crate::asset_base` with
  `files::base`. No behaviour change in the avatar.
- accept: `cargo test -p vox-world bevel && cargo test -p vox_avatar` -> pass (the bevel tests moved
  with the code); `winchk`; `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok
  (this is the check that matters most: the module is Bevy-only, but it reads files, so use
  `files::read_string`); `python3 tools/test/visual_test.py` (all cases) -> pass with **no**
  reference changes.

### S20. The game draws bevelled characters (off by default)

- deps: S19, S18 (both edit the client's `lib.rs`; S18 and S15 also its `main.rs`).
- read: `bins/vox-client/src/lib.rs:469-530,1337-1346`; `crates/vox-world/src/pose.rs:260-322`;
  `crates/vox-world/src/bevel/mod.rs` (the new `BevelInputs`);
  `crates/vox-world/src/bevel/apply.rs:55-165`; `crates/vox-world/src/bevel/atlas.rs:415-450`;
  `bins/vox-client/src/main.rs` (the flag parser).
- change: `bins/vox-client/src/lib.rs`; `bins/vox-client/src/main.rs`; `crates/vox-world/src/pose.rs`;
  `crates/vox-world/src/bevel/mod.rs`; `crates/vox-world/src/bevel/apply.rs`;
  `crates/vox-world/src/bevel/atlas.rs`.
- do: (1) add `--bevel on|off`, default **off**; when on, insert `BevelInputs { studio_on: true,
  level, .. }` and add the bevel plugin with `With<Bevellable>` as its filter (the systems the avatar
  adds at `plugins.rs:135`). (2) Add the `WorldInstanceReady` observer that puts `Bevellable` on
  every descendant with a `Mesh3d` (section 3.14); hook it in `on_ready` (`lib.rs:505`), for remotes
  (`pose.rs:283`) and for worn items from `dress`. (3) Build the atlas lazily, on the first marked
  mesh. (4) Cap the mesh rebuilds per frame (a field of `BevelInputs`, as `fire_draw`'s
  `REBUILDS_PER_FRAME`); the avatar sets `usize::MAX`. The avatar's visual suite must still pass
  with no reference changes.
- accept: `cargo test -p vox-world && cargo test -p vox-client` -> pass;
  `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok; and a measured run with
  a load anyone can reproduce: one `vox-client` with `VOX_FRAME_LOG` and `VOX_FRAME_WARMUP=0` (so the
  one-off costs fall inside the rows; the default warm-up is 6 s), in a local world from
  `tools/dev/play-local.sh`, while at least 20 other `vox-client` processes join it, each with its own
  `--model` (there are 65 `.glb` files in `assets/models`, so at least 10 distinct models). Run it at
  HEAD and on the branch with `--bevel on`. From the CSV rows (one per frame): mean up by under
  0.3 ms, p99 up by under 1 ms, and no frame over the desktop budget when a new model is rebuilt or
  the atlas is painted. Look at the screenshots for a block-world mesh drawn bevelled by mistake
  (`tools/dev/screenshots.sh`). Report the numbers.

### S20b. Bevelled characters on by default for desktop

- deps: S20, and the measured run in S20's acceptance has passed. Do not start before.
- read: `bins/vox-client/src/lib.rs:210-225`; `crates/vox-world/src/detail.rs:1-60`.
- change: `bins/vox-client/src/lib.rs`.
- do: make `--bevel` default to on for `Profile::Desktop` and off for browser and mobile, with the
  Steam Deck excluded. Use the client's existing Steam detection (`SteamEnv`, `lib.rs:216`); if it
  cannot tell the Deck apart, stop and report that, do not guess. Put S20's numbers in the commit
  message.
- accept: `cargo test -p vox-client` -> pass;
  `cargo check -p vox-client --target wasm32-unknown-unknown --locked` -> ok; the same measured run
  as S20, without `--bevel`, shows the same numbers as with `--bevel on` in S20.
- **Result (2026-12-04): not started; the gate did not pass.** S20's measured run (one measured
  `vox-client`, `VOX_FRAME_WARMUP=0`, 1,200 frames, 20 other clients with 20 distinct models at the
  Limbo spawn, release builds, on a Radeon 890M laptop iGPU, base `3ebc84e` against S20's
  `--bevel on`, five interleaved pairs on a quiet machine): mean 36.4 ms at the base against 39.8 ms
  with bevels (+2.4 to +5.9 ms a pair, about +3 ms), p99 about the same (67-81 against 71-83 ms), and
  no frame over 133 ms in either (no spike when a model is rebuilt or the atlas painted). The +3 ms
  is far over the 0.3 ms the gate allows, so bevelled characters stay opt-in (`--bevel on`). Retry
  on a discrete GPU, or after a cheaper mesh (fewer cut faces), before turning it on.

### S22. Docs: AGENTS.md and the module list say what is now shared

- deps: S1 to S20b (every other bead; run it last, so the text matches the tree).
- read: `AGENTS.md` (the `vox-world`, `vox-core`, `vox-voice` and `vox-avatar` (formerly `block-avatar`) rows of the layout
  table, line 61 and the "Duplicated helpers" item under "Known gaps", about line 400);
  `crates/vox-world/src/lib.rs:1-25` (the `//!` module list); `docs/avatar/PROJECT.md` (the line that
  names `bevel`, about line 222, and the lines near 616 and 623).
- change: `AGENTS.md`; `crates/vox-world/src/lib.rs` (only the `//!` doc); `docs/avatar/PROJECT.md`.
- do: (1) in AGENTS.md, replace the `vox-avatar` (formerly `block-avatar`) row's "its own `bevel`, `lighting` and `particles`
  are different systems, not copies" with what is true after the beads (the bevel pass is now
  `vox-world::bevel`; `lighting` and `particles` stay the avatar's own). (2) Under "Known gaps",
  remove from "Duplicated helpers" the items that were fixed (the xorshift generators, value noise,
  the child-spawning for opaque, glass, water and flame meshes) and keep any that remain. (3) Add the
  new modules to the layout table: `vox-world`'s `wardrobe`, `clips`, `bevel`, `voice::cpal_io`,
  `vox-core::noise`, `vox-voice::uplink`. (4) Add the same modules to the `//!` list in
  `crates/vox-world/src/lib.rs`. (5) In `docs/avatar/PROJECT.md`, fix where it names the bevel code
  (its path and that the game can draw it too). Only change a claim if you checked it against the
  tree after the other beads landed.
- accept: `tools/dev/check_links.sh` -> all links ok; `cargo check -p vox-world` -> ok.

## 6. What stays separate, and why

- **The studio light rig** (key/fill/rim presets per set, event lights, drop shadow, blur): a stage,
  not a world (`bins/vox-avatar/src/scene/lighting.rs:1-34,248-370`). It already yields to
  `outdoors` in a world (`lighting.rs:618,650`).
- **Set particles**: no game counterpart (row 7). One edge: `particles::step` does not look at
  `Studio.outdoors` (`particles.rs:378-400`), so `weather:rain` over a world would draw the avatar's
  drops and `outdoors`' rain together. It defaults to no particles in a world
  (`Weather::for_set(None)` is `None`, `particles.rs:45-52`), so this is a choice a streamer makes;
  left as is, noted for the oracle.
- **The stage camera and the HUD**: they frame a character for a stream and read as text; the game
  follows a body and draws pixel hints (rows 22, 24).
- **The relay protocol, the control page, the audience features** (Twitch chat, questions, polls, the
  `tiny_http` ask page, clips and cards): avatar only; no game code does them
  (`bins/vox-avatar/Cargo.toml:14-26`).
- **Windows code and `winchk`**: avatar only, and it has to stay type-checkable on Linux (row 26).
- **Sound effects**: they must reach the shorts' soundtrack (row 17).
- **The wardrobe item table, chat commands and hat bounce**: the table is the source of the JSON the
  game reads (row 10).
- **The stateless hashes** `hash01` and `hash3` (row 4), and the integer noises in
  `vox-core::terrain` and `relief` (section 3.1): they have different contracts.
- **World voice chat inside the avatar** (row 28): deferred, not a bead. It is a new feature with
  privacy implications for streamers (their mic reaching other players), so it needs the owner's
  decision and its own design (lead's ruling).
- **The settings formats** (row 19), **the camera spawns** (row 22), **the key/value `Studio`
  commands**: different audiences.

## 7. Risks and answers

The numbered points are the ones the oracle was asked, with its answers (round 1) and the lead's
rulings.

1. **Frame budgets (game).** S5 and S6 touch the chunk and far-ring paths, S18 adds a system, S20 adds
   a pass and an atlas image. Each shows a `VOX_FRAME_LOG` run before and after on desktop
   (`bins/vox-client/src/lib.rs:1337-1346`); the browser's budgets (3 to 5 ms of meshing, AGENTS.md
   "Known gaps") must not move, so bevels stay off there. **Answer:** a mean alone is not enough.
   S20 gates on mean up by under 0.3 ms, p99 up by under 1 ms, and no frame over the desktop budget
   when a model is rebuilt or the atlas is painted (lazy atlas, rebuilds capped per frame). S20 ships
   off; S20b makes it on for desktop (not the Steam Deck) with the numbers. The default is measured
   and per profile; browser and mobile stay off. The measured load is named in S20: one measured
   client, at least 20 others, at least 10 distinct models, `VOX_FRAME_WARMUP=0`.
2. **The avatar's look.** S2, S3 and S19 can change pixels. **Ruling:** `--update` only in S2, S3 and
   S4, only when the only change is a random pattern (an RNG swap), with the cases looked at in
   `report.html` and the reason in the commit message. S2 runs the whole suite. S5 to S8 and S19 must
   pass with no reference changes. The rule is written in sections 3.2 and 5.
3. **Bevel scope in the game (S19, S20).** **Answer:** an opt-in marker (`Bevellable`) is the right
   default; marking `NoBevel` on every other mesh would break silently the next time a mesh is added.
   The marker must sit on the mesh entities, not the scene root, so `apply` is generic over a query
   filter and a `WorldInstanceReady` observer marks the meshes (section 3.14).
4. **Audio on Windows (S10 to S12).** WASAPI sample formats, the default-device fallback and cpal's
   two device-name forms cannot be tested in CI. **Ruling:** the bead acceptance is `winchk` plus
   unit tests of the pure parts. **Manual Windows check, for the owner**, on a Windows machine with
   OBS, before S11 and S12 are accepted as done:
   - `--list-mics` lists the same devices as at HEAD;
   - a `mic=` and a `net_output=` saved at HEAD in `avatar_settings.txt` still select the same
     devices (and a game `voice.json` saved at HEAD does too);
   - a misspelt `net_output` shows the device actually in use, and the problem appears on the control
     page;
   - OBS hears the mic and the virtual cable;
   - the webcam still runs;
   - `winchk` passes after every avatar bead.
5. **`Playback` for the avatar's net voices (S12).** **Answer:** safe once it reports the real device
   name and sends errors to the problem list (sections 3.7 and 3.8). The hold is the same 120 ms
   (`PREBUFFER`), the default volume is 1.0, the 16-speaker cap does not matter for one speaker, and
   the `unsafe impl Send/Sync` goes away.
6. **World voice from the avatar.** **Closed (lead's ruling):** deferred and marked LEAVE (row 28),
   no bead. A new feature with privacy implications for streamers.
7. **The in-flight `appdir` bead.** S13 and S7 wait for it to be committed. It also edits
   `crates/vox-world/src/lib.rs`. Line numbers for the two `applog.rs` files are from HEAD; S13 reads
   the committed result.
8. **The intro generator (S4).** **Answer:** keep it. With `INTRO_SEED` fixed, recordings still repeat;
   there is just a new sequence.
9. **Shared files (S7, S8, S19, and others).** **Answer:** enforce the order through dependencies, not
   prose. Section 5 lists the shared files and every bead's deps follow from them. `auto_level` lives
   in `detail.rs`, which takes S17 out of the `lib.rs` chain.
10. **Wire and file formats do not change.** No bead touches `vox_core::wire`, the relay's messages or
    `data/*.json`. The device names saved in `avatar_settings.txt` and `voice.json` are effectively a
    file format and must keep matching (section 3.7). If a writer finds it must change a format, it
    stops and asks.

## 8. Order at a glance

```text
S1                                   (independent)
S2 -> S3 -> S19 -> S20 -> S20b       (S19 also needs S8, S15, S17; S20 also needs S18)
S2 -> S4
S2 -> S14
S2 -> S15 -> S18 -> S20              (S18 also needs S17 and S8)
S5 -> S6
appdir -> S7 -> S8 -> S19            (S8 also feeds S18)
S17                                  (independent; feeds S18 and S19)
S9 -> S10 -> S11
          \-> S12 -> S16
S13                                  (after the appdir bead)
S22                                  (after all the others)
```

## 9. Oracle review

Round 1: PASS WITH FIXES (opus oracle). Fixes applied, by finding number:

1. `ws_scheme` moved from `vox-link` to `vox-world`'s `client/link.rs` (sections 3.12, row 18, S16).
2. S19 makes `apply` generic over a filter; S20 marks the meshes through a `WorldInstanceReady`
   observer (section 3.14).
3. S20 ships off by default; S20b flips the desktop default, Deck excluded, after the measured run.
4. S20's acceptance names a reproducible load, gates on p99 and max, with a lazy atlas and capped
   rebuilds.
5. `find_input` and `find_output` match both device-name forms; the Windows check covers saved
   settings (sections 3.7, 7).
6. `find_output` returns the real device name; S12 maps failures onto `crate::problem!`.
7. S21 is dropped: row 28 is LEAVE (deferred), section 3.15 is a short note, section 8 and the bead
   count are updated, question 6 is closed.
8. Dependencies rewritten so no two beads that share a file can run together; `auto_level` moved to
   `detail.rs`; S7 waits for the `appdir` commit.
9. S22 added: AGENTS.md, the `vox-world` module list and `docs/avatar/PROJECT.md`.
10. `rand01` callers corrected; S2 runs the full visual suite; the `--update` rule is the lead's
    ruling.
11. `ClipNode` has `index` (section 3.5, S8).
12. Loader default and `hat_top` for the bare head (section 3.4, S7); `head_fit.json` checked: all 65
    entries have all five keys.
13. `fire_draw.rs` is in S5.
14. `insert_part` takes `PartMaterials`, not `&Blocks` (section 3.3).
15. `Uplink::push` takes the caller's `&mut Packetizer` (section 3.6).
16. S18 removes `Bloom` and `Hdr` at `Low`, and section 3.13 says what each step saves.
17. `find_root` is gated for wasm32 and keeps the client's `canonicalize` (section 3.11, S15).
18. `hotkeys.txt` goes through `write_atomic` in S14.
19. "6 files" corrected to 5; row 17's wrong claim fixed; row 1 now lists water with glass and flame.
