# A Teardown-like look: what it would take, and what it would cost

Written 2026-12-04, against `main` at 0.4.3. The question behind it: how do we move the game's
look towards Teardown's, and what does each step do to rendering and to the world?

The short answer: almost everything people recognise as "the Teardown look" is **light**, not
voxel size, and light is the one thing this renderer does not compute. Of the four tiers below,
three are affordable and one is not.

Measured here. Reproduce the frame numbers with a release build and one client in a local world:

```bash
cargo build --release -p vox-host -p vox-client
tools/dev/play-local.sh &                      # or vox-host by hand
VOX_FRAME_LOG=/tmp/f.csv VOX_FRAME_WARMUP=8 VOX_FRAME_FRAMES=600 \
  ./target/release/vox-client --world ws://127.0.0.1:7790/w/7782/ws --no-intro
```

Meshing numbers come from `cargo run --release -p vox-world --example mesh_profile`
([render-hot-path.md](render-hot-path.md)).

## 1. Where the frame goes today

One client, no other players, the islands, 600 recorded frames, release build, on a Radeon 890M
laptop iGPU (an integrated chip: a discrete card would move the GPU column, not the frame column).

| Run | frame mean | frame p99 | GPU opaque | GPU far march | RSS |
| --- | --- | --- | --- | --- | --- |
| default | 14.4 ms | 16.6 ms | 1.9 ms | off | 527 MB |
| `--quality low` | 7.1 ms | 9.8 ms | 2.2 ms | off | 502 MB |
| `--far-far=0` | 15.0 ms | 17.6 ms | 2.0 ms | off | 560 MB |
| `--far-march=1` | 19.5 ms | 24.2 ms | 1.8 ms | 5.4 ms | 499 MB |

**The renderer is CPU-bound.** The GPU draws the world in about 2 ms of a 14 ms frame. That one
fact decides this whole note:

- Style work that lives on the GPU (grading, shadows, a traced bounce) is spending from a pocket
  that is mostly full on desktop. The browser's pocket is much smaller and unmeasured.
- Work that adds cells, chunks or meshing (finer voxels) is spending from the pocket that is
  already empty.

The CPU time is meshing and the engine's per-frame work: `mesh_cells` is 64 to 87 % of meshing, and
meshing costs 0.80 ms a chunk on the sea, 0.47 on the islands, 0.20 in the Void.

## 2. What the look is made of, and what we have

Teardown's look is four things stacked. Taking them one at a time:

| Teardown | Vox today |
| --- | --- |
| Voxels at about 0.1 m, everything made of them, props included | `BLOCK_M` is 0.25 m (`vox-core`), 32³ chunks; props and characters may already be finer (okf `decisions/fine-voxel-parts-and-jar-fluid`: the Brain's head is at 1.25 cm) |
| A ray-traced voxel renderer: real occlusion, soft shadows, one bounce of colour, reflections, denoised | A greedy triangle mesher with a 20-byte packed vertex (`blocks::ATTRIBUTE_BLOCK_FACE`), a directional light with two to four cascades, and a 64-tree ray-march pass used **only** for the far field, off by default (`detail.rs`, [far-bench-2026-11-28.md](far-bench-2026-11-28.md)) |
| Light as the subject: dark interiors, strong emissives, shafts, heavy bloom, depth of field, a dirty palette | `TonyMcMapface` tonemapping, `Bloom::NATURAL` at Medium and High, `VolumetricFog`, per-vertex corner shading (`pack_face`, 8 bits), a "charged" bit for lit faces, a crude sky-exposed-top bit. **No sky light and no block light** (AGENTS.md, "Known gaps") |
| Destruction: voxel debris, dust, splinters | Nothing. Not a rendering feature: simulation and networking |

Two differences in the situation, not the picture, that bound everything below:

- **Teardown loads a small scene and keeps it.** We stream a 25 km world, to browsers, with other
  players in it. Their renderer can afford per-frame work per voxel that ours cannot.
- **Their worlds are authored; ours are generated and edited live.** Anything we bake must be
  cheap to rebuild when a player puts a block down.

## 3. Tier 1: grading and framing

**What.** Exposure and contrast as deliberate choices rather than defaults; a colour-grading LUT
per biome and per time of day; bloom confined to emissive materials rather than everything bright;
a warmer sun against a cooler sky ambient; vignette and a little grain; depth of field on the near
plane; a dustier, less saturated block palette (`data/materials.json`, the authored colours).

**Where.** `bins/vox-client/src/lib.rs` (the camera: `Tonemapping`, `Bloom`, `Hdr`),
`crates/vox-world/src/outdoors.rs` (sky, fog, sun colour by hour), `assets/shaders/block.wesl`.

**Rendering cost.** A LUT lookup and a few post-process passes: well under a millisecond of GPU on
desktop, where we have about 12 ms of slack. Bloom and DOF are already gated by quality level, so
Low keeps its budget.

**World cost.** None. No protocol change, no new data, no re-mesh.

**What it buys.** More than it sounds like. Most of what reads as "a game with a look" rather than
"a renderer with defaults" is in this tier, and it is days of work. It is also entirely reversible.

**How to check.** `tools/dev/screenshots.sh` before and after, and the avatar's visual suite
(`tools/test/visual_test.py`) must not change: these are world-client changes only.

## 4. Tier 2: light that is actually computed

**What.** Sky light and block light, propagated through the chunks and stored per cell, the way
every block game does it: a value per cell for daylight reaching it, a value for the brightest
nearby emitter, both flood-filled, both re-meshed into the vertex where `shade` already lives.

**Where.** The rules belong in `vox-core` beside the existing per-cell state (`state.rs` already
carries burning, char, snow, wet, charge, so the storage pattern exists); the mesher reads them in
`vox-world/src/blocks.rs` and packs them into `ATTRIBUTE_BLOCK_FACE`, which has spare bits (6 and
7) but not 16 spare, so the vertex grows or the packing is rethought; the server propagates on an
edit and sends the changed cells like any other state.

**Rendering cost.** Near zero per frame: it is a vertex attribute the shader multiplies in. The
vertex may grow from 20 bytes to 24, which is 20 % more vertex memory. The sea holds 288 MB of
vertices today, so call it 60 MB more on the heaviest level.

**World cost.** This is the real bill, and it is on the CPU:

- An edit no longer dirties its own chunk and six neighbours; it dirties everything the light
  reached. A torch in a dark room can touch a dozen chunks. At 0.47 ms a chunk on the islands, a
  single light placement could cost 5 to 10 ms of meshing, spread over frames by the existing
  budget (`mesh_budget_ms`: 8 desktop, 5 browser, 3 mobile).
- The server propagates too, since clients must agree: a flood fill per edit in the world thread,
  which is the thread that already hung twice this week when something scanned too much
  ([0.4.2 notes](../releases/0.4.2.md)). It must be bounded by construction, not by hope.
- Chunk storage grows by one or two bytes a cell before compression. Light is smooth, so zstd
  takes most of it back; the wire cost is a guess until measured.
- Generated terrain needs light at generation time, not just on edit, or a player walking into a
  fresh planet tile sees it light up in rings.

**What it buys.** Caves that are dark. Lamps that mean something. Night that differs from day by
more than sky colour. Interiors with contrast. It is the single biggest step towards the look, and
unlike Tier 1 it changes how the game plays.

**Risks.** Edit latency on big lights; the world thread; browser memory. Each wants its own
measurement before the design is settled.

## 5. Tier 3: traced shadows and one bounce

**What.** Point the machinery we already have at the near field: `tree64` on the GPU, the march
in `assets/shaders/far_march.wgsl`, the CPU twin in `cast_view`. Cone-trace it for soft sun
shadows and one bounce of colour, at half resolution, on alternate frames, denoised, desktop only.

**Rendering cost.** The far march measured 5.4 ms of GPU on this iGPU at `march_m` 1024 and 160
steps. A near-field cone trace at half resolution with far fewer steps is plausible inside the
desktop slack, and plainly not inside the browser's. It would be a flag like `--bevel`, off by
default, until measured on a discrete card.

**World cost.** The 64-tree is already built and uploaded for the far field; the near field would
need it at a finer depth, which is more build time (`far_build_ms` measured 5.4 ms in the march
run) and more GPU memory (`tree_mb`: 64 desktop, 16 browser).

**What it buys.** The thing that actually distinguishes Teardown from a lit mesh renderer: contact
shadows that are soft and right, and colour bleeding off big surfaces.

**Why it is third.** It is worth little without Tier 2: a traced bounce on a world with no light
field is a bounce of flat ambient. And it is the one tier where the honest answer is "measure,
then decide" — [far-bench-2026-11-28.md](far-bench-2026-11-28.md) already records one march that
lost to the mesh rings.

## 6. Tier 4: 0.1 m blocks. Do not

The arithmetic, from `BLOCK_M` = 0.25:

| Target | Cells | Meshing per chunk | The sea's cell lists (519 MB today) |
| --- | --- | --- | --- |
| 0.125 m | ×8 | ×8 | ~4 GB |
| 0.1 m | ×15.6 | ×15.6 | ~8 GB |

And the cells are the cheap part. It would move the wire protocol, the octree and far tiles, the
physics, every saved world, every level file, the editor's volumes and the directory's
coordinates. [block-scale.md](block-scale.md) describes the last such conversion, from 1 m to
0.25 m, and that was done when the worlds were small and there was no far field, no planet and no
browser client.

**The way to get the detail without the bill:** keep the world at 0.25 m and let props, characters
and set pieces be finer, which they already can be. Dense fine props on a coarse world read much
closer to Teardown than a uniformly finer world does, because the eye reads detail where it looks,
and it looks at objects. This is a content decision more than an engine one, and it costs a prop
pipeline that already exists (`vox-art`, `bins/vox-props`, [props.md](props.md)).

## 7. A second opinion, and what it changes

After this note was written, the same question was put to a second reader, told to answer as an art
director and forbidden to propose renderer features:
[natural-light-art-direction.md](natural-light-art-direction.md). It is worth reading in full. Its
finding, checked against the tree:

| world | ambient | where |
| --- | --- | --- |
| earth, noon | about 800 | `outdoors.rs:626`, `450.0 + 350.0 * day` |
| the dark sea | 900 | `outdoors.rs:931` |
| the islands | 1,600 | `outdoors.rs:962` |

**The worlds that are meant to be dark and mysterious are filled more brightly than a sunny
afternoon.** That is why the islands' three coloured moons cannot key anything, why a lamp means
nothing, and why the whole game reads flat. It is three numbers in one file, and no renderer
feature at all.

Its other points: the yard's `"time": 16.5` with `"clouds": 0.45` is the stock mid-afternoon
picture (change to 17.6 and 0.25 for a warm key against a cool sky); the noon zenith is more
saturated than any real sky and competes with the materials for the eye; the biome fog tints in
`data/biomes.json` are good and under-used; the palette has no anchor black and the cloths are the
most saturated things in the game, which is exactly what reads as plastic when nothing bounces.

This changes the order below. **Tier 1 is no longer first: the ambient numbers are.** They cost an
afternoon, they need no design, and if that note is right they will take back most of the
perceived distance to Teardown before a line of renderer code is written. It also sharpens what
Tier 2 is really for: once the fill comes down, interiors are too dark to read, and the authored
answer (put a fire in every room) works until it doesn't. That is the honest case for a light
field, and it is a better one than "the look".

## 8. Order, and what each step must prove

| Step | What it is | Cost | Gate |
| --- | --- | --- | --- |
| 0 | The ambient numbers, the yard's hour, the sky's saturation, the biome fog | an afternoon, data only | screenshots of each world before and after, side by side, for the owner to judge |
| 1 | Grading, bloom on emissives, DOF, palette anchors | days, GPU only | screenshots; the avatar's visual suite unchanged |
| 2 | Sky light and block light | weeks, CPU and storage | an edit's worst case meshing time measured; the world thread's tick stays inside its budget on a planet tile |
| 3 | Near-field cone trace, desktop flag | weeks, GPU | `VOX_FRAME_LOG` on a discrete card and on this iGPU: mean and p99 inside the desktop budget with the flag on, unchanged with it off |
| 4 | Finer props, not finer worlds | content | the prop checks (`bins/vox-props`) and a frame-time run with a dense scene |

Nothing here should start before step 0 ships, because step 0 is an afternoon, entirely
reversible, and tells us how much of the feeling was authored values all along. It is quite
possible that it is most of it.

## 9. What this note does not know

- Every GPU number is from one integrated GPU. Nothing is measured on a discrete card.
- The browser is unmeasured throughout. Tier 2's memory and Tier 3's feasibility there are guesses.
- The wire cost of a light field after compression is a guess.
- Destruction and debris, Teardown's other half, is not in scope here at all: it is simulation and
  networking, and the current design has no answer for it.
