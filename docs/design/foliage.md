# Foliage: three sizes, leaf cards, wind in the vertex shader

Status: built (this PR). The upscaler is a separate assessment (`docs/upscaling.md`).

The ideas come from NVIDIA's RTX Mega Geometry forest demo: one shared mesh per plant size, the GPU
choosing the size and culling, distant leaves as flat alpha-cutout cards, and wind computed in the
vertex shader. This file records what the engine already did, what was added, and why the one
part that was asked for and not built (a bespoke compute cull pass) was left out.

## What was there (the survey)

| Thing | Where | What it did |
| --- | --- | --- |
| Trees, shrubs, cacti, kelp, crystals | `crates/vox-world/src/plants.rs` | One plant per 4 m cell (`vox_core::plants::place_cell`), grown by `vox_art::grow` at 6.25 cm voxels. A few shared variants per species. |
| Ground cover (grass, ferns, flowers) | `crates/vox-world/src/cover.rs` | Up to 800 tufts within 24 m, one mesh per species and variant. |
| Two sizes | `plants.rs` | **Near** (the voxels, to 18 m) and **Far** (the same plant at block size, 25 cm, a tenth of the quads, to 96 m, 40 m in a browser), crossfaded with Bevy's `VisibilityRange`. The Far size was always held, so every plant had two or three entities (a root and a child per material). |
| Mesh cost | `docs/design/audit-2026-12-19-engine-rendering.md` | A full-grown oak is some 123,000 quads at Near, about a tenth at Far. Plants cast shadows into three cascades. |
| Materials | `plants.rs`, `cover.rs` | Plain `StandardMaterial`, vertex colours, **one material resource each** in `Plants` and `Cover`. |
| Detail profiles | `crates/vox-world/src/detail.rs` | `Profile::Deck` (`--detail deck`, picked by itself on a Steam Deck) had **no foliage settings at all**: the Deck drew what the desktop drew, all the distances const in `plants.rs`/`cover.rs`. |
| Wind | `outdoors.rs`, `shaders/water.wesl` | The weather's wind (`air().wind`) leans flames and drives water. Plants did not move. |
| Shaders | `assets/shaders/*.wesl` | `block*.wesl`, `water.wesl` and others are `MaterialExtension`s; plants had none. |

### What the engine already does for plants (checked in the Bevy 0.20.1 sources)

Every plant of one species, variant and look shares a mesh and a material, so Bevy batches them
into one instanced draw. On a GPU that supports it, the **engine's mesh preprocessing**
(`bevy_pbr/src/render/mesh_preprocess.wesl`, a compute pass) does, per instance, on the GPU:

- the frustum cull (`view_frustum_intersects_obb`), and
- the **visibility-range test** (`camera_distance < lod_range.x || >= lod_range.w`), which is the
  LOD choice,

and writes the indirect draw arguments. Where the GPU cannot (WebGL, an adapter without the
feature), Bevy runs the same work on the CPU by itself (`check_visibility` also tests the range).
So "shared meshes, GPU culling and LOD selection, indirect draw, a CPU fallback" is what plants
already got from the engine, for any entity that carries a `VisibilityRange`. A bespoke compute
pass writing our own indirect arguments would **re-implement that** and also have to
re-implement shadows, the prepass, fog and the PBR lighting for a custom draw, none of which a
`StandardMaterial` entity needs. It was not built, and the reasons are in
"Not built and why" below.

What the engine does *not* do is make the far plants cheap. That is where the work was.

## What was built

### 1. Three sizes, one table, per level (`foliage/lod.rs`)

`Lods::for_level(Detail::foliage)` is the only place the distances live:

| Level | Profile | Near (full voxels) | Mid (block size) | Cards to | Cover | Sway |
| --- | --- | --- | --- | --- | --- | --- |
| 0 minimal | Mobile | 6 m | 16 m | 40 m | 14 m, 200 | off |
| 1 lite | **Deck**, Browser | 10 m | 26 m | 72 m | 18 m, 400 | on |
| 2 full | Desktop | 18 m | 44 m | 96 m | 24 m, 800 | on |
| 3 high | High | 24 m | 56 m | 128 m | 32 m, 1,400 | on |

Override: `--far-foliage <0..3>` / `VOX_FAR_FOLIAGE`, like the other detail keys
(`detail::OVERRIDE_KEYS`, `vox_settings::FAR_KEYS`, the launcher's lists). Each size is a shared
mesh per (species, variant, look); each entity carries the `VisibilityRange` from `Lods::range`,
whose end margin is the next size's start margin, so the sizes dither into each other.

The Deck's change from before is the point: it used to draw the desktop's 18 m of full voxels
(an oak at 123,000 quads) and a block-size mesh to 96 m.

### 2. Leaf cards (`foliage/cards.rs`, `shaders/foliage_card.wesl`)

The third size is the crown as **alpha-cutout cards**: the crown's leaf voxels are counted in
cubes (three-quarters of a metre; a metre on the Deck), and each cube with enough leaves becomes a cluster of
three crossed cards (two upright, one flat) with one outward normal, so the crown is lit as a ball.
The trunk stays as block-size voxels. A card plant is a few hundred to a few thousand triangles,
under 3 % of the same plant at Near (the tests hold this to a bound).

No blending: the material is `AlphaMode::AlphaToCoverage`. With MSAA on, the edge of each
procedural leaf shape (`leaf_alpha`, noise and gaps in the shader, no texture) is anti-aliased;
with MSAA off (the Deck) Bevy falls back to a plain cutoff, so a card writes depth and nothing
is sorted. Cards cast no shadow (a shadow of a card would be its whole square, since the shadow
pass does not run the cutout); the Mid size, which does, covers the nearer shadows.

A plant with no crown to make cards of (a cactus, a snag, kelp, a crystal, a tree burnt bare)
has no cards; its Mid size reaches the far distance instead, as its Far size did before.

### 3. Wind in the vertex shader (`foliage/wind.rs`, `shaders/foliage.wesl`)

No CPU animation. Each vertex's **colour alpha is its bend weight** (0 to 1, set when the mesh
is built: leaves swing more the higher they are, wood a quarter as much, dead wood, cactus and
crystal none). The shader adds the clock (`globals.time`), the wind (a `wind` uniform, set from
the weather by `foliage::wind_system` a few times a second, and still at level 0), and a phase
hashed from where the plant roots, so plants sharing a mesh sway out of step while a gust front
travelling downwind leans a stand together. The same function is in `foliage_prepass.wesl`, so a
shadow sways with its tree; a test asserts the two files carry the same constants and the same
`wind_offset` body as the Rust mirror (`wind::offset`).

### 4. Fewer entities

A plant used to be a root entity with one child per material for each of its two sizes, each
with a `Name` built with `format!`. A mesh now sits on the root's own entity when there is one
material (nearly always), there is no `Name`, and every plant and tuft shares three material
handles from `FoliageMats` (before, `Plants` and `Cover` each held two).

## Not built, and why

- **A bespoke compute cull + LOD pass with indirect draw.** The engine's own does this (above)
  for entities with a `VisibilityRange`. A custom one would re-implement shadows, prepass and PBR
  for its own draw and would need `NoIndirectDrawing` on the camera in the way of Bevy's example
  (that would turn off GPU-driven rendering for the whole world's chunks). The gain would be
  fewer entities, and entities are the cheap part: a static entity costs a frustum test and nothing
  in the render world until it changes. If a world ever has 100,000 instances to cull, grass
  at a high density say, it is worth it, and the plan is the one in Bevy's
  `custom_shader_instancing.rs`, with the cull in `Opaque3d`'s binned phase.
- **Instance-buffer packing and CPU cull math** as pure logic: not needed by the above.
  (The tests cover the LOD ranges and weights, the card budget, the wind weights and the
  shader constants instead.)
- **Cards cast shadows**, **per-instance LOD crossfade for cards in the shader**: the engine's
  dither does the crossfade.
- **The upscaler**: `docs/upscaling.md`.

## Pictures and numbers

Side by side, main on the left and this branch on the right, both `--detail deck`, 960x540, on the
planet's meadow and birch/oak land (`docs/screenshots/foliage/`): `cmp-ground` (grass height),
`cmp-eye` (first person), `cmp-overhead` (looking down a little, from 35 m up), `cmp-far` and
`cmp-farwide` (trees 30 to 70 m off: the leaf-card ring, and the dithered hand-over from the block
size).

`tools/dev/perf_bench.sh` (load and fly passes against a vox-host), `--detail deck`, 900 flown
frames, an AMD Radeon 890M (not a Deck: more compute, so read the change and not the figure):

| | main | this branch |
| --- | --- | --- |
| fly: frame median | 18.5 ms | 16.7 ms |
| fly: GPU main opaque, median | 4.66 ms | 2.32 ms |
| fly: GPU main transparent, median | 0.36 ms | 0.29 ms |
| fly: frames over 16.7 ms | 602 | 451 |
| fly: frame p95 / max | 45.8 / 131.8 ms | 49.5 / 656 ms |
| fly: mesh backlog max | 105 | 1,767 |
| load: frame median / p95 | 20.3 / 24.8 ms | 19.2 / 25.7 ms |

The median gets better, but the **worst frames get worse**: flying at 16 m/s brings plants in
faster than their three meshes are built, and one frame stalled for 656 ms. That is the first thing
to look at after this (budgeting builds per frame, or building the card mesh off the main thread);
it was not done here.
