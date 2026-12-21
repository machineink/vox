# Upscaling for Vox: an assessment

Status: **FSR 1 is built** (the section below); FSR 2/3 is not. The assessment was written alongside the foliage PR (`docs/design/foliage.md`)
because both aim at the same thing: the Steam Deck is GPU-bound at high resolution, and drawing
fewer pixels is the other half of drawing fewer triangles.

Numbers marked **est.** are estimates from published figures and the Deck's size, not
measurements; the first job of any option below is to measure it on a Deck.

## FSR 1 as built

`--upscaler fsr1` (`VOX_UPSCALER=fsr1`) draws the 3D view at `--render-scale` (default 0.67, AMD's
"Quality", 1.5x per axis) and brings it up to the window with FSR 1; the Deck starts with it on
(`--upscaler off` turns it off). `--sharpness 0..1` (default 0.8, `VOX_SHARPNESS`) sets RCAS. With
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

Not done in this stage: no launcher UI or `settings.toml` key (flags and environment only), no
mip bias, no FXAA/SMAA pass alongside it.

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
  (and an SDK licence in the release process). It does nothing for the Deck.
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
