# Upscaling for Vox: an assessment

Status: **FSR 1, a temporal FSR 2/3-style upscaler and DLSS are built** (the sections below; DLSS is in the Windows and Linux release builds, and untested on RTX); frame generation is built for vsync displays (see "Frame generation (vsync only)"; off by default). The assessment was written alongside the foliage PR (`docs/design/foliage.md`)
because both aim at the same thing: the Steam Deck is GPU-bound at high resolution, and drawing
fewer pixels is the other half of drawing fewer triangles.

Numbers marked **est.** are estimates from published figures and the Deck's size, not
measurements; the first job of any option below is to measure it on a Deck.

## FSR 1 as built

`--upscaler fsr1` (`VOX_UPSCALER=fsr1`) draws the 3D view at `--render-scale` (default 0.67, AMD's
"Quality", 1.5x per axis) and brings it up to the window with FSR 1; the Steam Deck preset starts with it
on (`upscaler = "off"` in settings.toml, or `--upscaler off`, turns it off). `--sharpness 0..1` (default 0.8, `VOX_SHARPNESS`) sets RCAS. With
no upscaler, `--render-scale` still shrinks the whole window as before. `--upscaler bilinear` is the
same smaller main pass with a plain bilinear filter and no sharpening, the baseline for
pictures and measurements.

- **Where it runs** (`crates/vox-world/src/upscale/`): the camera's main pass draws into the top-left
  `scale` of its full-size texture (Bevy's `MainPassResolutionOverride`, the way its DLSS
  integration does it). **EASU** runs first in `Core3dSystems::EarlyPostProcess` and writes the whole
  texture, so bloom, tonemapping and the grade see the output's size. **RCAS** runs after
  tonemapping. The HUD is drawn after both at the window's own size, so it is crisp where
  `--render-scale` made it soft.
- **HDR:** EASU is designed for perceptual (gamma-like) input. The desktop camera is HDR, so the
  shader wraps each tap as `x / (1 + x)` and unwraps the result; the Deck's LDR camera takes the same
  path. RCAS runs on the tonemapped frame, in the texture's linear values (AMD's reference
  assumes gamma space, so it sharpens a little more in the shadows than in AMD's own demo).
- **What else had to know the main pass is smaller:** the far-march pass already did
  (`MainPassResolutionOverride`); the portal and sky shaders now use `main_pass_viewport`; defocus
  samples the depth with whole-target coordinates and is dropped while an upscaler is on (it is
  only on at Medium and High).
- **Ported from AMD's FidelityFX FSR 1** (`ffx_fsr1.h`, MIT): the algorithms and constants of
  `FsrEasuF` and `FsrRcasF` are theirs, in `assets/shaders/fsr1_easu.wesl` and `fsr1_rcas.wesl`
  with AMD's copyright and permission notice kept at the top of each. The plumbing is ours: taps
  are `textureLoad`s clamped to the rendered rectangle (not gathers), and RCAS has no denoise.

### Measured

`tools/dev/perf_bench.sh`, `--detail deck`, an AMD Radeon 890M (RDNA 3.5, **not** a Deck: more
compute than the Deck's RDNA 2, so read the ratios), render scale 0.67, 900 flown frames:

| | native | bilinear 0.67 | FSR 1 0.67 |
| --- | --- | --- | --- |
| GPU main opaque, median | 5.40 ms | 1.37 ms | 3.03 ms |
| GPU upscale passes (EASU + RCAS), median | - | 0.14 ms | **0.75 ms** (p95 1.11) |
| frame, median | 19.0 ms | 17.8 ms | 18.2 ms |

(The frame median barely moves: this scene is limited by something other than the GPU at this size
on this machine. The main-pass time is noisy between runs, 2.5 and 3.0 ms for the same FSR 1 setting,
so take its ratio to native, about half, not the digits.) **EASU + RCAS cost 0.75 ms of GPU at a
1280x720-class output on an RDNA 3.5 iGPU; on the Deck's GPU, which is perhaps a third of that, expect
roughly 1.5 to 3 ms: an estimate, not a measurement.** That is more than the 0.4 to 0.8 ms this
assessment guessed for A; it is still less than the main pass saves (5.4 to about 3 ms here).

Pictures, same scene and scale, native / bilinear / FSR 1: `docs/screenshots/upscaling/`
(`cmp-eye.jpg`, `cmp-far.jpg`, and 3x crops `zoom-*.jpg`). FSR 1 keeps block edges straight and
the thin sticks of grass distinct where bilinear smears them; it cannot restore sub-pixel detail
(leaf-card edges, grass blades) and it sharpens the dither of the visibility-range fades slightly.
Each run is a fresh world clock, so the sky and shadows differ a little between the pictures.

Not done in FSR 1's stage: no launcher UI or `settings.toml` key (flags and environment only), no
mip bias, no FXAA/SMAA pass alongside it.

## FSR 2 as built (the temporal path)

`--upscaler fsr2` (`VOX_UPSCALER=fsr2`; `fsr3` and `temporal` are accepted words for the same mode)
takes the same `--render-scale` and `--sharpness` as FSR 1. The 3D view is drawn jittered at the
smaller size, a resolve pass folds each frame into a full-size history, and RCAS sharpens the
result. It is **not AMD's FSR 2 code**: AMD's is C++ with a Vulkan backend, and wgpu cannot be handed
to it. This is one pass in our own graph that follows the same design (jitter, depth and motion
vector reprojection, history rectification, per-pixel history length) and takes its clamp and
reversible tonemap from Bevy's TAA (`bevy_anti_alias/src/taa`). Bevy's TAA itself was checked first:
it is the right starting point for the reprojection and the clamp, but it works at the output's
size only, so it cannot upscale; this pass replaces it for the camera.

- **Jitter:** a Halton (2, 3) sequence, `ceil(8 / scale^2)` phases (18 at 0.67), applied with
  Bevy's `TemporalJitter`; mip bias `log2(scale) - 1` (`MipBias`).
- **What it asks of the camera:** depth and motion-vector prepasses, no MSAA (the resolve is the
  antialiasing). The prepass textures are full-size with only the rendered corner valid (the same
  `MainPassResolutionOverride` as FSR 1).
- **The resolve** (`assets/shaders/fsr2_resolve.wesl`, `upscale/temporal.rs`), per output pixel:
  1. a window over the 3x3 nearest new samples (each sample sits at `j + 0.5 + jitter`);
  2. the closest of those samples' depth picks the motion vector (a dilation); a pixel with no
     depth (the sky dome, which is at infinity and has no motion vector) is reprojected with the
     camera's rotation since last frame instead (`view_delta`), so a turn does not smear the sky;
  3. last frame's result is sampled there with a 5-tap Catmull-Rom;
  4. it is dropped if the linear depth differs from the depth stored with the history by more
     than 12% (and 0.25 m): a disocclusion;
  5. what is kept is clamped to the new samples' mean and spread in YCoCg (variance clipping), and
     its length (up to 16 frames, 8 for the sky) shrinks with the pixel's motion;
  6. blend by `1 / (frames + 1)`.
  History is `Rgba16Float` (wrapped colour, frames in alpha) plus an `R32Float` linear depth, both
  ping-ponged. A history is thrown away on the first frame, a resize, a gap in frames, or a camera
  that moves more than 8 m in a frame (a teleport or portal).
- **Wind-animated foliage:** the foliage prepass vertex stage now puts the wind's sway at last
  frame's clock into `previous_world_position`, so the leaves' motion vector is the leaves', not
  just the camera's (before, they would have ghosted). The leaf cards, which had no prepass,
  now have one that cuts the same leaf shape as their main pass and writes a motion vector.
- **Voxel terrain** uses Bevy's own prepass. **Sky and clouds** (`sky.wesl`) have no depth: they
  take the rotation path above, with a shorter history so drifting clouds do not smear. **The
  far-march rings:** that pass only runs on a multisampled camera and the temporal path turns MSAA
  off, so on desktop detail the ring meshes draw instead while FSR 2 is on. I did not look at
  that at desktop detail, only at the Deck's (which has no far march).
- **Verified:** the jitter sign by forcing a 10 px jitter at scale 1 and checking that the resolve
  puts the picture back where the unjittered frame had it (it did, for `+x` and `+y` as derived).
  Static ground matches native sharpness; flying (16 m/s) shows no ghosting on terrain or
  trees (`fsr2-motion.jpg`).

### Measured

Same machine and settings as above (`--detail deck`, 0.67, a Radeon 890M, not a Deck), 900 flown
frames and 600 frames standing, FSR 1 and FSR 2 run back to back (the main-pass numbers are noisy
between runs, 2.5 to 3.9 ms for the same setting, so read the pair, not the digits):

| | FSR 1 | FSR 2 |
| --- | --- | --- |
| GPU upscale passes (EASU + RCAS / resolve + RCAS), median, flying | 0.85 ms | **0.88 ms** (p95 1.63) |
| GPU upscale passes, median, standing | 0.54 ms | 0.70 ms |
| GPU main opaque, median, flying | 3.30 ms | 2.23 ms |
| GPU main opaque, median, standing | 3.91 ms | 1.91 ms |
| frame, median, flying | 18.6 ms | 17.7 ms |
| frame, median, standing | 16.9 ms | 14.4 ms |

The resolve plus RCAS costs about what EASU plus RCAS do. The prepass is where FSR 2 pays, and it
is hidden in this table: the main pass gets cheaper by about as much (the prepass's depth gives it
early-Z, so shading is done once), so on this GPU the whole frame is not slower. The prepass span's own
GPU time (`gpu_prepass_ms`, new in the measure CSV) reads 0.05 ms median and 3.4 ms p95, which I
do not trust as a total (it undercounts what the two together did to the frame); the frame median
is the number to believe, and it is a GPU with far more headroom than the Deck's. **On the Deck's
GPU assume the resolve and RCAS cost roughly 1.5 to 3 ms as with FSR 1 (an estimate) and that the
prepass is a wash on an overdraw-heavy scene and a cost on a light one. It has not been run on a
Deck.**

Pictures: `docs/screenshots/upscaling/fsr2-cmp-*.jpg` (native, bilinear, FSR 1, FSR 2, same scale),
`fsr2-zoom-*.jpg` (3x crops), `fsr2-motion.jpg` (flying). On a still view FSR 2 recovers the straight
block edges and removes the stair-stepping FSR 1 only sharpens; on the leaf cards it settles on a
softer, painted look (history clamped against 3x3 jittered neighbours). Wind-moved foliage is the
softest part, since every frame the leaves move, the history is resampled and loses a little.

### Known limits

- The water is transparent and has no depth or motion vector: what is under it reprojects as the
  ground does, and its surface can lag. No reactive mask yet. Rain, flames and other transparent effects are
  drawn in the main pass with no depth or motion vector, so they are accumulated like what is
  behind them and can smear when they move (not examined closely).
- No FXAA/SMAA alongside, no launcher UI or `settings.toml` key; flags and environment only.
- Prepass cost on the Deck, and the 0.5 scale and below the quality of this path is built for,
  are untested on that hardware.

### Frame generation (vsync only)

`frame_generation = "on"` under `[graphics]` (or `--frame-generation on`, `VOX_FRAME_GENERATION=on`; the Graphics
screen and the launcher's Graphics page have it; **off in every preset, the Steam Deck's too**). The display shows
twice as many frames as the world draws: the world is drawn on every second update, and the update between shows a
frame made from the real frames either side of it. Code: `crates/vox-world/src/framegen/` (`mod.rs` the rig,
`governor.rs` the switching rule, `render.rs` + `assets/shaders/framegen_interp.wesl` the pass).

**What the player gets, and costs.** Smoother motion on a 60 Hz or faster display, from a base of half the refresh rate
(30 real frames a second at 60 Hz). It is not more real frames: the picture still changes 30 times a second, with
a made-up frame between, and a real frame reaches the screen one update (half a real frame, 16.7 ms at 60 Hz) after it
is drawn, on top of the extra frame the interpolation needs, so controls feel a little later. The HUD and menus are not
interpolated (see below). Worth it for a world that runs at 35 to 50 fps without it; not for one already at 60.

**What it needs.** FSR 2 or DLSS (their motion vectors and depth; `WhyNot::NeedsTemporalUpscaler` otherwise), a vsync
present mode (the game's default; the browser build never), and the world camera alone on the window (the studio intro
draws over it, so generation starts when the game does). The in-game screen and the launcher say so in plain words.

**How it works.**
1. The world camera draws into an image (two of them in turn: the last real frame stays); `upscaling` ends the
   camera's graph, then `interpolate` (`render.rs`) draws the half-way frame into a third image and this frame's
   linear depth into one of two depth images, which the next pass reads as the "depth before".
2. The pass (`framegen_interp.wesl`): for an output pixel it finds where the surface that is there half way between the
   two frames sits in the later frame (the motion vector at that place, the nearest surface's of a 3x3, three steps,
   so a surface that moves far is not given its neighbour's motion), takes the later frame there and the earlier frame
   one motion vector back, and averages them. Where the depths of the two do not agree (a surface uncovered or covered
   between the frames) it takes the nearer one's colour; where one of the two is off the screen it takes the other;
   the sky, which has no motion vector, gets the camera's turn (the same `view_delta` the FSR 2 resolve uses). After a
   cut (the camera moved more than 8 m, a resize, the first frame) it shows the real frame.
3. A second camera (the presenter, order 100) draws the window: one full-window `ImageNode` under everything (the
   generated image on a real update, the real image on the next) and the HUD and menus on top of it. The presenter is the
   default UI camera while generation runs, so the HUD is drawn every update at the display's rate, sharp and never
   blended.
4. Time: the world's `Time<Virtual>` is paused on the generated updates and runs at double speed on the real ones,
   so the simulation advances in whole real frames, Bevy's motion vectors (which come from the last frame the world
   moved) span exactly one real frame, and `FrameCount` (which the upscalers jitter by) counts real frames only.
5. **Pacing.** Every update presents once and a vsync present is one display interval, so the display itself
   spaces the frames; the real frames come at half the refresh rate with no frame limiter of our own. (The
   Graphics screen's frame limit is not special-cased: not tried together.)

**When it switches itself off.** `governor.rs`: it needs the real frame, and the update after it, to fit in two
refresh intervals. It watches the last 40 pairs (judging from 20); if 30% of them took longer than 2.5 intervals
(a vblank lost) it turns generation off and waits 10 s, then tries again, doubling the wait (to 120 s) each time
it fails, and starting from 10 s again after a minute of running well. The game says so in `vox.log`
(`[framegen] ...`), and `framegen::Status` has the reason for the screens. Turning the setting off and on again
starts over. `VOX_FRAMEGEN_PIN=1` stops it switching off (for looking at it, or timing, on a machine that cannot hold
the cap).

**Not supported: uncapped and variable-refresh displays.** There the generated frame would have to be presented
half way between two real ones in time, and a present cannot be timed in this stack (Bevy presents one image per update
from one submission of the whole update and wgpu 29 reports no present times). The attempt (Immediate present; wait for
the real frame's GPU completion, present the generated frame at once, the real frame half an interval later) ran
at 8 updates a second and did not converge, because the generated update's present is held behind the whole real
update's submission. It needs a change to Bevy's renderer (a second submission before the window's camera) or a
present thread. A window that is not on a vsync present mode therefore does not generate frames (it says "Needs vsync on").

#### Measured

`tools/dev/framegen_bench.sh` (the game in the Home world; `FG_UPSCALE`, `FG_SIZE`), `bins/vox-client/examples/framegen_scene.rs`
(spheres on an orbiting camera with a HUD counter; `FG`, `FG_COST`, `FG_TESS`, `FG_SPEED`), both with
`VOX_FRAMEGEN_LOG=<csv>` (`framegen_log.rs`). The machine is a Radeon 890M laptop at 59.88 Hz, X11 through the
compositor, **shared with other jobs (load average 3 to 40 across these runs)**, and the figures are of the update interval
(an update ends when its frame is presented; wgpu reports no present times), not of when a frame was seen.

* **Cost of the pass:** the interpolation pass takes 0.19 to 0.51 ms of GPU time at 1280x720 (mean 0.25 ms in the
  clean run; the higher figures were while other jobs used the GPU). The presenter's quad and the second camera are not
  timed separately. Five extra images at the window's size while it runs (two real frames, the generated one, two depth images: about 18 MB at 1280x720, 166 MB at 4K).
* **Pacing, a clean run** (load average about 3; `framegen_scene`, 1500 spheres cut at 125, FSR 2 at 0.67; a GPU-bound
  scene): without generation 20.4 ms an update (49 a second, sd 1.5); with it **60.0 updates a second**, mean 16.67 ms,
  sd 3.1, p95 21.0, p99 22.2, max 24.1 (the display's 16.7 ms), a real frame and the update after it together 33.3 ms
  (the cap held). So the display gets 60 frames a second where the plain loop gave 49, from 30 real frames.
* **Not a clean result elsewhere.** The next two repeats ran while the machine's load rose to 23 (other jobs): the first
  switched generation off partway (the governor doing its job: 34 ms updates once it was off), the second did not
  hold the cap at all (the plain loop was 46 ms an update then). In the game (Home world, 1280x720, FSR 2) the plain loop
  already runs at 29 to 40 ms an update on this machine with this load, and generation did not hold the cap there; the CPU
  cost of the game's systems, which run on every update, is paid twice per real frame (the generated update still runs the
  whole `Update` schedule), so a world that is CPU-bound rather than GPU-bound gains little. On a quiet machine with a
  GPU-bound world it should hold; I could not show that for the game itself here.
* **The picture** (`docs/screenshots/framegen-compare.png`: real frame before, generated, real frame after, and the world
  drawn at the half-way camera angle, for the truth; `-fast.png` the same at a much faster turn). `framegen_scene`
  writes the camera's angle at every update (`FG_ANGLES`) and draws the world still at any angle (`FG_ANGLE`,
  `FG_SHOT`), so the generated frame can be scored against the frame it stands in for (the HUD counter masked out).
  Mean absolute error in 8-bit levels (PSNR in dB), against the world at the middle angle:

  | camera turn | real frames apart (truth vs truth) | generated | plain 50/50 blend | either real frame | the real frame against its own truth (noise floor) |
  |---|---|---|---|---|---|
  | 15 degrees a second (about 0.6 degrees a real frame, 7 pixels) | 12.6 | **3.3** (24.4 dB) | 4.8 (24.8 dB) | 7.1 (21.3 dB) | 1.7 |
  | 40 degrees a second (about 1.6 degrees a real frame, 25 pixels) | 30.3 | **8.9** (19.0 dB) | 13.1 (19.4 dB) | 17.5 (16.2 dB) | 1.8 |

  So the generated frame is about a third closer to the truth than a plain blend by mean error and about as
  close by PSNR (its errors are fewer but sharper), and far closer than showing a real frame twice. At 7 pixels of motion
  it looks clean. **At 25 pixels it shows ghosted edges on near objects** (second picture): where a near surface passes
  in front of a far one, the single motion vector per pixel is wrong for some of the pixels next to the edge, and the
  nearer-wins rule picks a displaced copy. That is a known limit of this kind of interpolation; a better pass would
  search a neighbourhood of motion vectors, or use the optical flow of the two colour frames as well. Real play (walking,
  a camera that turns gently) is mostly in the first row. Not tried: fast rotation at 120 Hz, particles (they have no
  motion vectors of their own) and water, the sky's clouds, which drift with no vector (the camera's turn is used).
* **Not measured:** the Steam Deck, DLSS (no RTX here), a 120 Hz or faster display, 4K.

**Earlier spike** (`examples/framegen_pacing.rs`, kept): a scene of tunable cost drawn on every second update into an image and a
plain 50/50 blend as the in-between frame, with the display time of each present modelled from GPU completions
on the vblank grid. At 6000 spheres the plain loop ran 45.7 updates a second (21.9 ms, sd 7.8, a mix of 16.7 and 33.3) and
generation 60.1 with 16.65 (sd 0.0) and 16.72 (sd 0.8, max 33); at 9000 and 10500 spheres the real frame spilled into a
third vblank now and then (sd 5.5 to 6.7, max 33 to 67 ms), which is why the governor exists.

## DLSS as built (optional, RTX only)

`--upscaler dlss` (`VOX_UPSCALER=dlss`) with `--dlss-quality auto|dlaa|quality|balanced|performance|ultra`
(`VOX_DLSS_QUALITY`, default `auto`) uses NVIDIA DLSS Super Resolution through Bevy 0.20's own
integration (`bevy_anti_alias::dlss`, which wraps NVIDIA's SDK with the `dlss_wgpu` crate). It sits behind the `dlss`
cargo feature of `vox-client` (and `vox-world`), which is **off for a plain `cargo build`** (so a developer
needs no NVIDIA software) and **on in CI and in every Windows and Linux release build**
(`.github/actions/dlss-sdk` fetches the SDK on the runner; see "Builds" below). The browser and macOS builds
do not have it: the browser cannot, and `dlss_wgpu` is built for Windows and Linux only.

**Untested on RTX hardware.** The machine this was written on has a Radeon GPU. What was checked: it
compiles and links with the feature against NVIDIA's SDK (v310.9.1), the default build is unchanged, and
on a GPU without DLSS the client says so and runs FSR 2 instead. Nothing has drawn a frame through DLSS.

- **Where it runs:** NVIDIA RTX GPU, Vulkan (Windows and Linux), a driver that offers DLSS. Anywhere else,
  and in any build without the feature, `--upscaler dlss` logs one line
  (`[display] --upscaler dlss: ...; using fsr2 instead`) and runs the FSR 2 path with the same scale and
  sharpness, so the flag is safe to leave in a launcher shortcut. The decision is made once the renderer
  has started (`DlssAvailable`, `upscale::effective_mode`), not at the command line.
- **What it reuses from FSR 2:** the depth and motion-vector prepasses, the wind-aware foliage motion
  vectors and the leaf-card prepass are what DLSS reads for the plants too. It does *not* reuse the
  jitter, mip bias or render size: Bevy's DLSS component sets all three itself (NVIDIA's jitter sequence,
  its suggested mip bias, and the render size from the quality mode, so `--render-scale` does not apply
  to it). The camera therefore gets Bevy's `Dlss` component and none of our `Upscale` (no second jitter,
  no second `MainPassResolutionOverride`, no RCAS). Bevy requires HDR on the camera (it adds it) and MSAA
  must be off, which also means the far-march rings do not run, as with FSR 2.
- **Build it:** you need (1) the DLSS SDK at the tag matching `dlss_wgpu` (v310.9.1 for `dlss_wgpu` 6.0):
  `git clone --branch v310.9.1 https://github.com/NVIDIA/DLSS` and `DLSS_SDK=/absolute/path/to/it`;
  (2) the Vulkan SDK's headers, `VULKAN_SDK=/path` (the `include/vulkan` folder is all that is read; the
  Khronos `Vulkan-Headers` repository is enough); (3) clang for bindgen. Then
  `cargo build --release -p vox-client --features dlss`. The SDK repository is about 1.6 GB.
- **Ship it:** the binary needs `libnvidia-ngx-dlss.so.310.9.1` (Linux) or `nvngx_dlss.dll` (Windows) from
  `$DLSS_SDK/lib/<platform>/rel/` beside it, unmodified and unrenamed (NVIDIA's signature must stay on
  it). The release depots and the PR Windows zip carry it (`tools/release/dlss_stage.py`, run by the
  `dlss-sdk` action, and `deploy/steam/stage.sh` with `VOX_STAGE_EXTRA`), and about 59 MB is added to
  each. Without that file DLSS is reported unavailable and FSR 2 runs; it does not crash.
- **Licence (read `LICENSE.txt` in the SDK; this is a summary, not legal advice):** NVIDIA grants the right
  to distribute the SDK's runtime library as part of an application that has material functionality of its
  own, on terms at least as protective as theirs (our end-user terms need to cover this), and to notify
  NVIDIA of any known misuse. Do not put any part of the SDK in this repository or distribute it on its
  own. The application must carry the licence and copyright text of the Programming Guide's section 9.5
  and attribute DLSS with NVIDIA's marks on a splash screen, in the about box and in the credits; use of
  the marks needs NVIDIA's approval of the artwork. What is done: the notices (guide 9.5.1 to 9.6, which
  includes the third-party licences of the library) are read out of the SDK's own guide at build time and
  shipped as `licenses/NVIDIA-DLSS-NOTICES.txt` beside the game, and the Graphics screens of the game and
  the launcher say, in text, that DLSS is NVIDIA's and a trademark of NVIDIA Corporation. **Still to do, by
  the owner:** NVIDIA's logo artwork and its approval, for the splash screen and an about box (the game has
  no credits screen yet); until then the attribution is text only. NVIDIA may also name the application as
  a DLSS user in its marketing.
- **Not done:** DLSS ray reconstruction, NVIDIA's own frame generation (DLSS 3/4 through Streamline; ours is above) and DLAA-specific tuning (the `dlaa` quality is
  passed through).

## What each Graphics row means (the longer text)

The Graphics screens show one short line per row (in the game, under the rows, for the row that has
focus). The longer explanations live here.

- **Anti-aliasing.** MSAA is the best and the heaviest, FXAA the lightest, SMAA in between. FXAA and
  SMAA turn off the experimental far ray march, and are not used while an upscaler is on. Automatic is
  MSAA, except Off on Low and the Steam Deck.
- **Upscaling.** The game is drawn smaller and stretched back up, for more frames a second. Automatic is
  Off, except FSR 1 on a Steam Deck. FSR works on any graphics card; DLSS needs an NVIDIA RTX card (on
  any other the game uses FSR 2 and says so).
- **Quality mode.** Native is sharpest, Ultra Performance is fastest.
- **NVIDIA.** The credit and trademark notices for DLSS are in `licenses/NVIDIA-DLSS-NOTICES.txt` beside
  the game, and the launcher's Graphics page says "NVIDIA and DLSS are trademarks of NVIDIA
  Corporation".

## Settings, presets and builds

**Settings** (`settings.toml`, `[graphics]`; the launcher's Graphics page and the game's Graphics tab write the
same keys, per profile): `upscaler = off|fsr1|fsr2|dlss`, `upscale_quality = native|quality|balanced|performance|ultra`,
`sharpness = 0..1` and `anti_aliasing = off|msaa|fxaa|smaa`. An unset key is the preset's own. A flag
(`--upscaler`, `--sharpness`, `--dlss-quality`, `--render-scale`, `--aa`) or its variable (`VOX_UPSCALER`,
`VOX_SHARPNESS`, `VOX_DLSS_QUALITY`, `VOX_RENDER_SCALE`, `VOX_AA`) wins over the file; a render scale or DLSS
quality given that way wins over the quality mode too. The quality modes set FSR's render scale to 1.0, 0.67,
0.58, 0.5 and 0.33, and DLSS's mode to DLAA, Quality, Balanced, Performance and Ultra Performance.

**Presets.** Every preset starts with the upscaler off, except **Steam Deck, which starts with FSR 1 at
Quality** (John's call: "turn it on with FSR if it is supported"; FSR 1 is a single pass with no prepass, and
FSR 2 has not been run on a real Deck, so changing the Deck's default to FSR 2 is one line, the `deck`
argument of `upscale::Settings::from_words`, once a Deck test says it is better). Choosing `Off` in the
settings keeps it off there. DLSS chosen on a machine that cannot run it uses FSR 2 and logs why.

**Anti-aliasing** (`vox_world::aa`): the preset's own by default (MSAA on Standard and High, off on Low and the
Steam Deck, as before). `fxaa` and `smaa` are Bevy's post-process filters on a camera with MSAA off.
They are **not used with an upscaler**: FSR 2 and DLSS do their own, and with FSR 1 the right order is
anti-aliasing before the upscale, which MSAA gives at the low render size and these filters (they run after
tonemapping, after our upscale) do not. The far ray march needs a multisampled camera, so with FXAA, SMAA or
Off it does not run and the far rings are drawn instead (the march is experimental and off in most
presets, so no preset loses its rings).

**Measured** (`tools/dev/perf_bench.sh`, `--detail deck`, upscaler off, a Radeon 890M that is *not* a Deck,
1280x720 window, two runs of each mode; the `load` pass stands still for 600 frames, the median frame time in
ms; run to run the same mode varied by about 3 ms, so read the differences as rough):

| anti-aliasing | run 1 | run 2 | mean |
|---|---|---|---|
| off (the Deck's own) | 20.5 | 15.7 | 18.1 |
| FXAA | 20.8 | 18.4 | 19.6 |
| SMAA (high) | 25.2 | 18.4 | 21.8 |
| MSAA 4x | 24.4 | 19.2 | 21.8 |

FXAA cost about 1.5 ms here, SMAA and MSAA about 3.5 ms each, and the flying pass shows the same order with
more noise (its worst frames are world loading, not drawing). That is not a clear enough win for FXAA over
off to change the Deck's default, so **no preset's anti-aliasing changed**: it stays what it was. The
picture (`docs/screenshots/aa-compare.png`, the same view at 3x: no AA, MSAA, FXAA, SMAA): FXAA smooths edges
softly and also softens textures and the leaf cards; SMAA keeps edges closer to MSAA's and leaves the
textures sharper; on thin dotted leaf cards neither filter does what MSAA does. The GPU pass timer in the
bench does not list the FXAA and SMAA passes by name, so these are whole-frame times.

**Builds.** The `dlss` feature is on for: CI's `Check the client with DLSS`, the PR Windows client, and the
Windows and Linux release depots (`steam.yml`; the Linux one builds inside the Steam Linux Runtime SDK
container, which gets clang from apt if the image has none). The SDK (tag v310.9.1, shallow) and the Khronos
Vulkan headers are cloned on the runner and cached, never committed. macOS and the browser build without it.

## DLSS as built (optional, RTX only)

`--upscaler dlss` (`VOX_UPSCALER=dlss`) with `--dlss-quality auto|dlaa|quality|balanced|performance|ultra`
(`VOX_DLSS_QUALITY`, default `auto`) uses NVIDIA DLSS Super Resolution through Bevy 0.20's own
integration (`bevy_anti_alias::dlss`, which wraps NVIDIA's SDK with the `dlss_wgpu` crate). It sits behind the `dlss`
cargo feature of `vox-client` (and `vox-world`), which is **off for a plain `cargo build`** (so a developer
needs no NVIDIA software) and **on in CI and in every Windows and Linux release build**
(`.github/actions/dlss-sdk` fetches the SDK on the runner; see "Builds" below). The browser and macOS builds
do not have it: the browser cannot, and `dlss_wgpu` is built for Windows and Linux only.

**Untested on RTX hardware.** The machine this was written on has a Radeon GPU. What was checked: it
compiles and links with the feature against NVIDIA's SDK (v310.9.1), the default build is unchanged, and
on a GPU without DLSS the client says so and runs FSR 2 instead. Nothing has drawn a frame through DLSS.

- **Where it runs:** NVIDIA RTX GPU, Vulkan (Windows and Linux), a driver that offers DLSS. Anywhere else,
  and in any build without the feature, `--upscaler dlss` logs one line
  (`[display] --upscaler dlss: ...; using fsr2 instead`) and runs the FSR 2 path with the same scale and
  sharpness, so the flag is safe to leave in a launcher shortcut. The decision is made once the renderer
  has started (`DlssAvailable`, `upscale::effective_mode`), not at the command line.
- **What it reuses from FSR 2:** the depth and motion-vector prepasses, the wind-aware foliage motion
  vectors and the leaf-card prepass are what DLSS reads for the plants too. It does *not* reuse the
  jitter, mip bias or render size: Bevy's DLSS component sets all three itself (NVIDIA's jitter sequence,
  its suggested mip bias, and the render size from the quality mode, so `--render-scale` does not apply
  to it). The camera therefore gets Bevy's `Dlss` component and none of our `Upscale` (no second jitter,
  no second `MainPassResolutionOverride`, no RCAS). Bevy requires HDR on the camera (it adds it) and MSAA
  must be off, which also means the far-march rings do not run, as with FSR 2.
- **Build it:** you need (1) the DLSS SDK at the tag matching `dlss_wgpu` (v310.9.1 for `dlss_wgpu` 6.0):
  `git clone --branch v310.9.1 https://github.com/NVIDIA/DLSS` and `DLSS_SDK=/absolute/path/to/it`;
  (2) the Vulkan SDK's headers, `VULKAN_SDK=/path` (the `include/vulkan` folder is all that is read; the
  Khronos `Vulkan-Headers` repository is enough); (3) clang for bindgen. Then
  `cargo build --release -p vox-client --features dlss`. The SDK repository is about 1.6 GB.
- **Ship it:** the binary needs `libnvidia-ngx-dlss.so.310.9.1` (Linux) or `nvngx_dlss.dll` (Windows) from
  `$DLSS_SDK/lib/<platform>/rel/` beside it, unmodified and unrenamed (NVIDIA's signature must stay on
  it). The release depots and the PR Windows zip carry it (`tools/release/dlss_stage.py`, run by the
  `dlss-sdk` action, and `deploy/steam/stage.sh` with `VOX_STAGE_EXTRA`), and about 59 MB is added to
  each. Without that file DLSS is reported unavailable and FSR 2 runs; it does not crash.
- **Licence (read `LICENSE.txt` in the SDK; this is a summary, not legal advice):** NVIDIA grants the right
  to distribute the SDK's runtime library as part of an application that has material functionality of its
  own, on terms at least as protective as theirs (our end-user terms need to cover this), and to notify
  NVIDIA of any known misuse. Do not put any part of the SDK in this repository or distribute it on its
  own. The application must carry the licence and copyright text of the Programming Guide's section 9.5
  and attribute DLSS with NVIDIA's marks on a splash screen, in the about box and in the credits; use of
  the marks needs NVIDIA's approval of the artwork. What is done: the notices (guide 9.5.1 to 9.6, which
  includes the third-party licences of the library) are read out of the SDK's own guide at build time and
  shipped as `licenses/NVIDIA-DLSS-NOTICES.txt` beside the game, and the Graphics screens of the game and
  the launcher say, in text, that DLSS is NVIDIA's and a trademark of NVIDIA Corporation. **Still to do, by
  the owner:** NVIDIA's logo artwork and its approval, for the splash screen and an about box (the game has
  no credits screen yet); until then the attribution is text only. NVIDIA may also name the application as
  a DLSS user in its marketing.
- **Not done:** DLSS ray reconstruction, frame generation and DLAA-specific tuning (the `dlaa` quality is
  passed through).

## Settings, presets and builds

**Settings** (`settings.toml`, `[graphics]`; the launcher's Graphics page and the game's Graphics tab write the
same keys, per profile): `upscaler = off|fsr1|fsr2|dlss`, `upscale_quality = native|quality|balanced|performance|ultra`,
`sharpness = 0..1` and `anti_aliasing = off|msaa|fxaa|smaa`. An unset key is the preset's own. A flag
(`--upscaler`, `--sharpness`, `--dlss-quality`, `--render-scale`, `--aa`) or its variable (`VOX_UPSCALER`,
`VOX_SHARPNESS`, `VOX_DLSS_QUALITY`, `VOX_RENDER_SCALE`, `VOX_AA`) wins over the file; a render scale or DLSS
quality given that way wins over the quality mode too. The quality modes set FSR's render scale to 1.0, 0.67,
0.58, 0.5 and 0.33, and DLSS's mode to DLAA, Quality, Balanced, Performance and Ultra Performance.

**Presets.** Every preset starts with the upscaler off, except **Steam Deck, which starts with FSR 1 at
Quality** (John's call: "turn it on with FSR if it is supported"; FSR 1 is a single pass with no prepass, and
FSR 2 has not been run on a real Deck, so changing the Deck's default to FSR 2 is one line, the `deck`
argument of `upscale::Settings::from_words`, once a Deck test says it is better). Choosing `Off` in the
settings keeps it off there. DLSS chosen on a machine that cannot run it uses FSR 2 and logs why.

**Anti-aliasing** (`vox_world::aa`): the preset's own by default (MSAA on Standard and High, off on Low and the
Steam Deck, as before). `fxaa` and `smaa` are Bevy's post-process filters on a camera with MSAA off.
They are **not used with an upscaler**: FSR 2 and DLSS do their own, and with FSR 1 the right order is
anti-aliasing before the upscale, which MSAA gives at the low render size and these filters (they run after
tonemapping, after our upscale) do not. The far ray march needs a multisampled camera, so with FXAA, SMAA or
Off it does not run and the far rings are drawn instead (the march is experimental and off in most
presets, so no preset loses its rings).

**Measured** (`tools/dev/perf_bench.sh`, `--detail deck`, upscaler off, a Radeon 890M that is *not* a Deck,
1280x720 window, two runs of each mode; the `load` pass stands still for 600 frames, the median frame time in
ms; run to run the same mode varied by about 3 ms, so read the differences as rough):

| anti-aliasing | run 1 | run 2 | mean |
|---|---|---|---|
| off (the Deck's own) | 20.5 | 15.7 | 18.1 |
| FXAA | 20.8 | 18.4 | 19.6 |
| SMAA (high) | 25.2 | 18.4 | 21.8 |
| MSAA 4x | 24.4 | 19.2 | 21.8 |

FXAA cost about 1.5 ms here, SMAA and MSAA about 3.5 ms each, and the flying pass shows the same order with
more noise (its worst frames are world loading, not drawing). That is not a clear enough win for FXAA over
off to change the Deck's default, so **no preset's anti-aliasing changed**: it stays what it was. The
picture (`docs/screenshots/aa-compare.png`, the same view at 3x: no AA, MSAA, FXAA, SMAA): FXAA smooths edges
softly and also softens textures and the leaf cards; SMAA keeps edges closer to MSAA's and leaves the
textures sharper; on thin dotted leaf cards neither filter does what MSAA does. The GPU pass timer in the
bench does not list the FXAA and SMAA passes by name, so these are whole-frame times.

**Builds.** The `dlss` feature is on for: CI's `Check the client with DLSS`, the PR Windows client, and the
Windows and Linux release depots (`steam.yml`; the Linux one builds inside the Steam Linux Runtime SDK
container, which gets clang from apt if the image has none). The SDK (tag v310.9.1, shallow) and the Khronos
Vulkan headers are cloned on the runner and cached, never committed. macOS and the browser build without it.

## Where Vox is today

- `--render-scale 0.25..1` (`VOX_RENDER_SCALE`, `bins/vox-client/src/display.rs`) shrinks the
  **window's surface**: it takes over the window's scale factor, so the whole window, 3D and HUD,
  is drawn at that share of its size and the compositor scales the picture up. That is a bilinear
  stretch of everything, HUD included (the HUD is laid out in logical pixels, so it keeps its size
  but is as soft as the rest). The Deck window is 1280x800 physical pixels already
  (`DECK_SIZE`).
- The client has no prepass of any kind: nothing adds `DepthPrepass`, `NormalPrepass` or
  `MotionVectorPrepass`, and nothing jitters the camera. The Deck camera runs `Msaa::Off` (MSAA
  on the desktop, on at the Medium and High levels), and the desktop has `Hdr`, bloom and depth
  of field (`bins/vox-client/src/lib.rs:623`, `:701`).
- Bevy 0.20.1, so what the engine offers is what is in `bevy_anti_alias` and `bevy_core_pipeline`
  at that version (checked in the registry sources, not from memory).

## The options

### A. FSR 1-style spatial upscale (EASU + RCAS) in our own shader

AMD's FidelityFX Super Resolution 1 is two fullscreen passes: **EASU** (edge-adaptive spatial
upsampling, a 12-tap kernel that follows edges) and **RCAS** (robust contrast-adaptive
sharpening). It is spatial: it needs the one finished frame and nothing else. No motion vectors,
no jitter, no history, no prepasses, so none of the work in the foliage PR (wind in the vertex
shader, cutout cards) interacts with it. It runs on any GPU, the Deck's included. The source is
MIT-licensed.

How it would go in: render the 3D camera at the internal size and upscale into the window.
Bevy 0.20 has the pieces: `MainPassResolutionOverride` (a 3D camera's main pass at a smaller
size than its viewport, which the DLSS integration uses; "does not affect post processing") or a
camera rendering into a smaller `Image`. A render-graph system in
`Core3dSystems::PostProcess`, after tonemapping and before Bevy's final blit
(`UpscalingPlugin`), runs EASU then RCAS from the small target to the full one. The HUD is a
separate pass at native size, so it becomes **crisp** where today it is stretched.

- **Cost on the Deck, est.:** under a millisecond at 1280x800 output. FSR 1's published cost at
  4K on a desktop RDNA 2 card is a few tenths of a millisecond; the Deck has about a twelfth of
  that GPU's compute for an eighth of the pixels, so **0.4 to 0.8 ms**. At 0.75 scale
  (960x600 internal) the main pass draws 56 % of the pixels, which is a bigger saving than that
  on a frame that is fill-bound (the Deck's is: `detail.rs` records 4.4 ms of GPU a frame in the
  yard with 3.0 of it blocks and rings).
- **Quality:** the best case is a clean, edge-heavy picture, which a voxel world is. The worst
  cases are thin sub-pixel detail (leaf cards, grass blades, rain) and the cutout foliage's
  shimmer, which a spatial pass cannot fix, only soften. FSR 1 is meant for 1.3x to 2x
  (Ultra Quality to Performance); below 0.67 it looks soft.
- **Effort:** 3 to 5 days: port EASU and RCAS (the algorithm is public, about 250 lines of
  WGSL), the render target and graph plumbing, the HUD split, an `--upscale off|fsr1` flag and a
  Detail knob, tests for the sizing logic, and Deck measurements. The LDR path (the Deck has no
  `Hdr`) is the simple one; the desktop's HDR path needs tonemapping first or FSR's HDR variant.
- **Risk:** low. It sits at the end of the frame and can be switched off.

### B. Bevy's built-ins: TAA, FXAA, SMAA, CAS

`bevy_anti_alias` has `TemporalAntiAliasing`, `Fxaa`, `Smaa` and `ContrastAdaptiveSharpening`.
None of them **upscales**:

- **CAS** sharpens at the size it is given. It is the same family as RCAS (RCAS is derived from
  CAS), so it is a cheap stand-in for FSR's second pass, not for its first.
- **FXAA/SMAA** are cheap screen-space anti-aliasing (a fraction of a millisecond on the Deck,
  est.) and would help the cutout cards' edges when MSAA is off. They are worth having whatever
  is decided here.
- **TAA** needs `MSAA` off (the Deck already is), a depth and a motion-vector prepass (extra GPU
  passes the client does not have today), `TemporalJitter`, and correct motion vectors. It anti-
  aliases at native size; it does not make a small picture bigger. Its prepass would also see
  the foliage wind's displacement unless the prepass shader carries last frame's wind
  (`foliage_prepass.wesl` deliberately leaves the previous position unchanged), so swaying
  leaves would ghost.

So B is a complement (FXAA/SMAA plus CAS for a sharper, cleaner small picture), not an
alternative. Cost: an hour or two each, mostly adding the components to the Deck camera; effect:
small.

### C. FSR 2 or 3 (temporal), integrated

A temporal upscaler accumulates jittered frames and reprojects them with motion vectors, so
it needs everything B's TAA needs, plus:

- motion vectors for every moving thing: characters (glTF meshes, unskinned, which helps),
  animals, the water's vertex swell, the wind in foliage, rain and snow particles, and the
  far-field march pass, which is a ray-march with no motion at all;
- a reactive/transparency mask for water, glass, flames, portals and the leaf cutouts, or they
  ghost;
- the SDK: AMD ships it as C++ with a Vulkan backend; there are no maintained Rust bindings,
  and handing it wgpu's resources needs the raw Vulkan device (Bevy 0.20 exposes
  `raw_vulkan_init` for its DLSS integration only). The alternative is porting the shaders
  into our own graph, which is a rewrite of what AMD calls the "FSR 2 core".
- **Cost on the Deck, est.:** 2 to 4 ms at 800p output (FSR 2 is some four to five times
  FSR 1's cost), plus the prepasses. On a frame whose GPU is about 4 ms in the yard that
  gives back more than it takes only at 0.5 scale or below.
- **Effort:** 3 to 6 weeks, and every moving-thing fix touches the code the foliage PR just
  moved. **Risk:** high. The quality win over A shows at 0.5 to 0.67 scale, which is the
  regime the Deck is in.

### D. DLSS (and "FSMR")

- **DLSS** is NVIDIA's, and runs on RTX tensor cores only. Bevy has an integration:
  `bevy_anti_alias`'s `dlss` feature (Vulkan, raw device init, the proprietary DLSS SDK), which
  needs an NVIDIA RTX GPU and driver. It cannot run on the Steam Deck (an AMD RDNA 2 APU) or
  any AMD or Intel GPU. As an *optional* extra for RTX desktops it is feasible later, behind a
  Cargo feature and a runtime check, and it needs the same motion vectors and jitter as C
  (and an SDK licence in the release process). It does nothing for the Deck. (Built that way: see
  "DLSS as built".)
- **"FSMR"** is, I take it, FSR (FidelityFX Super Resolution): options A and C above. AMD's
  newest machine-learning FSR (FSR 4) needs RDNA 4 and is not available on the Deck either.

## Recommendation

1. **Do A first**, as a separate PR: an in-engine FSR 1-style EASU + RCAS pass, internal render
   at 0.67 to 0.77 scale on the Deck, native-resolution HUD. It is the only option that works on
   the Deck, costs a few days and carries no dependencies. Measure on a real Deck before and
   after (`VOX_PERF_CAPTURE`), at the Deck's 1280x800, comparing internal scales 1.0, 0.77, 0.67.
2. **Add FXAA or SMAA** on the Deck's camera at the same time, if the cutout cards' edges look
   rough with MSAA off.
3. **Defer C** until A is measured. If A at 0.67 looks good and the frame has headroom, C is
   not worth its weeks; if A is too soft at the scales the Deck needs, C is the next step, and
   the foliage's wind and the far-march pass would need motion vectors first.
4. **Leave D** until there is a reason to serve RTX desktops. It would not help the Deck.

## Decisions for the owner

- Is it fine for `--render-scale` to change meaning (the 3D only, the HUD at native size)? Today
  it shrinks the whole window. The safe way is a new `--upscale` flag and leaving
  `--render-scale` alone.
- What is the Deck's target: 60 fps at 1280x800 with the upscaler, or 40 fps with the cap? That
  decides the internal scale, and so the quality of A.
