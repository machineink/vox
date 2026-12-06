# Oracle review of the light design, 2026-12-04

The opus oracle's review of [light.md](light.md), kept as written. Verdict: **PASS WITH FIXES**.
Every fix is applied in that document; the three blockers were the vertex bit arithmetic (three
bits short), the bound on sky-light removal (a tall shaft is seven times a chunk), and lighting
old worlds on read (unbounded work in the world thread). Its answers to the five open questions
are the design's "Settled by the review" section.

---

I have enough to write the review.

Verdict: **PASS WITH FIXES**

The design is well-written, honest about what it does not know, and the order (authored values → grading → light field) is right. But the vertex-packing scheme does not add up arithmetically, the bound in §2.4 has one real hole (sky-light removal through tall air columns), three beads are too big for a haiku writer, and several things a reviewer of the finished work will want to see are not thought about at all (far tiles, props, the avatar app's mesher, box fills, planet neighbours, scripting). The two-outages test — "the world thread must not run long" — is not yet passed by this plan.

Findings, most severe first.

---

### 1. [blocker] docs/design/light.md §2.5 — the vertex bit arithmetic does not close

Claim: "takes the eight bits of corner shading down to four … and puts sky and block in the rest, or adds a third `u32` attribute and the vertex grows from 20 to 24 bytes. **The first is preferable**."

Evidence, `crates/vox-world/src/blocks.rs:814-818` (the `ATTRIBUTE_BLOCK_FACE` comment) and §2.5 itself: bits in use are 0-2 (face, 3), 3-4 (wet, 2), 5 (shaped), 6 (charged), 8-15 (shading, 8), 16-27 (place, 12), 28-31 (mood, 4) = 31 used, bit 7 free. Cutting shading to 4 bits frees bits 12-15 = 4 bits; plus bit 7 = **5 bits**. Sky+block light is 4+4 = **8 bits**. You are 3 bits short. The "preferable" option is not implementable.

Fix: pick the scheme now, not during bead 12.
- Either (a) reclaim more bits by moving per-cell quantities **off** the vertex: `Wet` (bits 3-4), the two char bits (28-29) and the sky-exposed-top bit (30) are per-cell, not per-corner, so the shader can look them up from the state/light textures the chunk is about to upload anyway. That frees 5 bits in addition to the 5 freed by shading 8→4, more than enough.
- Or (b) commit to the 24-byte vertex and name the memory cost (≈60 MB on the sea, per §2.5). This is not disastrous on desktop and is honest about browser memory.
- The current text should strike "the first is preferable", because the first as written is impossible.

Related: once sky light exists, the sky-exposed-top mood bit (30) is redundant information. The design should say so and reclaim it.

---

### 2. [blocker] §2.4 — the bound is not airtight for sky-light removal

Claim: "block light cannot travel more than 15 blocks from its emitter, so the worst case for a single edit is a 31³ box, about 30,000 cells. **Sky light removal is bounded by the same falloff sideways and by the world's height**."

Evidence, `crates/vox-core/src/world.rs:147-152`: default bounds are `[-512, -64, -512] .. [512, 192, 512]` → 256 blocks tall. Minecraft-style sky-light removal when a block is placed in a vertical air column is: for every cell in the former daylight shaft down to the first obstruction (up to 256), un-light it, then flood-remove its 15-block horizontal halo. Worst case for **one placed block** that caps a tall shaft over an open interior: ~256 × 31² ≈ **246,000 cells**. That is 7× the stated per-edit cap.

Fix:
- Do not apportion the bound per edit. Apportion it per tick (`LIGHT_CELLS_PER_TICK`) only, and make an edit's pending-light work resumable across many ticks, as `BuildJob`/`pending_states` already do (`bins/vox-server/src/world.rs:3275-3290`, `build_step` loop).
- Name the worst case explicitly in the doc with the planet tile's bounds, not Minecraft's (planet tiles may be deeper); the measurement bead (6) must include a synthetic "cap over a tall shaft" scenario, not just a bright lamp in a dark room.
- Hold the invariant: "a light fill may be delayed by seconds; a chunk with stale light must still render, with its old value". Say so.

---

### 3. [blocker] §2.3 — "lit on read" is a rebranded unbounded-work-in-the-world-thread

Claim: "No migration pass, no downtime, and an old snapshot stays readable."

Evidence, `crates/vox-format/src/zone.rs:49`: a zone is 16×16 chunk columns × (world's height in chunks). On a 256-block world that is 16×16×8 = 2,048 chunks, ≈67 M cells. Zones are loaded by `load_chunks` on world start (`bins/vox-server/src/world.rs:272`) and lazily as players move. A sky pass over 67 M cells, on the world thread, on first touch, is the exact shape of the 0.4.2 outages §2.4 cites.

Fix one of:
- Migrate at zone **write** time: the first time any zone changes after upgrade, it is written with light. Reads never pay. Old snapshots remain readable because the writer version detects.
- Or make the initial pass a `borrowed_chunks`-shaped background job (`world.rs:275-283`: `BORROWED_PER_TICK` is already 4 ms/tick, and planet tiles already generate off the world thread). Serve the zone with a conservative light (sky=15, block=0) until the pass lands; the first look is "a bit too bright", then settles — the exact inverse of the "rings lighting up" worry §2.3 raises for generation, and the correct trade.

Also: the zone format change is called "a flag" in §2.3 but `FORMAT_VERSION` in `zone.rs:44` is a `u16` and `VERSION_CHUNKS_ONLY = 1`, `FORMAT_VERSION = 2`. A new version 3 is the clean path (and must appear in ·tools/dev/oxen_probe.sh paths and the launcher/host readers). Say "bump `FORMAT_VERSION` to 3, keep 1 and 2 readable" rather than "the zone format gains a flag".

---

### 4. [major] §2.5 — the new messages are not specified with the same rigor as the existing ones

Evidence, `crates/vox-core/src/wire.rs:70,163,169-192`: every existing message with a `Vec<T>` or `Vec<u8>` ships with a named cap (`MAX_STATE_CHANGES`, `MAX_PACKS`, `MAX_RIGHTS_PLOTS`) and a `sane_*` helper that the receiver calls before use. `crates/vox-core/src/state.rs:158-181` shows the discipline for a `Vec<u8>` blob: count-first, bounds check, trailing-bytes check, per-entry range checks, no allocation before validation.

The design names `ToClient::ChunkLight { key, data: Vec<u8> }` and `ToClient::Light(Vec<LightChange>)` and says only "capped like `ToClient::State` is". It does not name:
- `MAX_LIGHT_BLOB` (the zone's `MAX_STATE_BLOB = 64 KiB` is the right analogue; the raw dense field is 32 KiB so 64 KiB is a safe cap).
- `MAX_LIGHT_CHANGES` and a `sane_light_changes` helper (mirror `sane_changes`).
- The decode routine's invariants (run-length validated like `Chunk::decode`, values each < 16, total run length == VOL, no allocation before the length is known).
- Which variant number the new entries get. The code uses postcard enum discriminants by declaration order, and every new variant is "added last" (wire.rs:379, 441-470). The doc should say so for 18.

Fix: add a short "wire" subsection to §2.5 that names every constant, every helper, and the decode invariants, in the shape of `state.rs:158-181`. Do not leave this to the writer of bead 10.

---

### 5. [major] §2.6 — face merging: the right first bead, but the mitigation is underspecified

The measurement bead is correct. The mitigation ("merge on quantised light, two bits rather than four") is on the right track but as written is a single knob. The reader cannot tell what to measure the mitigation against.

Evidence, `crates/vox-world/src/blocks.rs:1343-1348`: faces merge today when `(r, shade, md)` all equal. Adding light into the merge key is the problem; the question is what equivalence class to use.

Fix: pre-decide three options, implement them all in bead 6, and name the one to ship per the numbers:
- **Full**: merge requires 4+4 light equal. Correct, probably hostile to merging in lit interiors.
- **Quantised**: merge requires the top 2 bits of each equal. Store 4 bits for the shader.
- **Separate buckets**: merge only within same sky-light bucket (2 bits) and same block-light bucket (2 bits), i.e. identical to Quantised but phrased as the merge key.

If the finished numbers say "quantised halves face count vs full", ship quantised; if they say "quantised is within 10 % of full", ship full and keep the simpler shader. The design should name the gating number now.

---

### 6. [major] Beads 8, 9, 10, 12 are too big for a haiku writer

AGENTS.md: "about eight files to read and a few to change". Beads as proposed:

- **Bead 8** — "`relight` — sky, block, the edit fill, the caps" — four distinct subsystems. Split:
  - 8a: sky pass (top-down + sideways flood, pure function over `World`, in-memory tests only).
  - 8b: block pass (emitter seeds + flood, deterministic).
  - 8c: incremental edit fill (place/remove, with the removal-then-respread algorithm).
  - 8d: the per-tick drain queue and `LIGHT_CELLS_PER_TICK` with the arithmetic-explicit test §2.4 asks for.

- **Bead 9** — "the zone format's flag; lighting on read; lighting at generation" — three cross-cutting changes. Split:
  - 9a: zone `FORMAT_VERSION` bump to 3, read of 1/2/3, write of 3; blob-level tests.
  - 9b: initial-pass worker (not on the world thread) with the serve-with-defaults policy.
  - 9c: lighting during planet-tile generation, inside the existing `generate_tile` path, with a cap test.

- **Bead 10** — "server — the fill queue, the per-tick cap, the new messages, protocol 18" — four pieces. Split:
  - 10a: `PROTOCOL` 17 → 18 and the two new `ToClient` variants with their caps and `sane_*` helpers (receiver-only checks, no sender yet).
  - 10b: the fill queue plumbed into the world thread's tick loop, bounded by `LIGHT_CELLS_PER_TICK`, with the "N lamps in one tick" test.
  - 10c: `ToClient::ChunkLight` sender in the join path and after an edit's light settles.
  - 10d: `ToClient::Light` batching and per-tick cap, mirroring `broadcast_states` at `world.rs:3275`.

- **Bead 12** — "the vertex and the shaders" — two different Rust/WESL skills. Split:
  - 12a: the vertex packing change (`blocks.rs` pack/unpack, mesh_cells plumbing).
  - 12b: the shader read (`block.wesl`, `block_vertex.wesl`, sky-tinted application).

The haiku-sized ones are 1-5 and 6 and 7 and 11 and 13. The bead table should reflect this split in the design, not during execution.

---

### 7. [major] Omissions a reviewer of the finished work will raise

The design does not mention any of these; they are the ones your "angry reviewer" test will catch:

1. **The editor's box fills.** `FILL_CELLS_PER_MINUTE = 262_144` (`bins/vox-server/src/lib.rs:120`); a single 64³ fill can touch 262,144 cells, each a potential light edit. The design discusses "an edit" and "a lamp" but not a fill. Fix: a fill marks every touched chunk once in the light queue (not every cell), and the queue's cap applies as for any edit. Say so.
2. **Build.** Same as fills: `BUILD_PER_TICK = 4_096` (`world.rs:225`). Say the light queue is populated after a batch, not per-block, so a large Build does not multiply light work by a factor.
3. **The far field and far tiles.** `ToClient::FarTile` (wire.rs:438) is drawn by the far-march pass (`assets/shaders/far_march.wgsl`). If near-field surfaces are lit and far-field surfaces stay at the global ambient, there will be a seam where meshes end and the tree64 march begins. Fix: a one-line decision in §2 ("far tiles keep today's shading; the seam lives in the fog") is acceptable, but silence is not.
4. **The avatar app's shared mesher.** `bins/vox-avatar/` re-exports `vox-world::blocks` (`bins/vox-avatar/src/lib.rs`). The signature change `mood: impl Fn(IVec3) -> u8` → `u16` breaks the avatar. §2.5 mentions widening the closure's return but not that the avatar must pass `|_| 0`.
5. **Props.** `data/props/` voxel blobs are their own meshes (see `vox-art::prop`). They will keep today's flat shading against lit walls. The design does not address whether props sample the chunk light field at their placement cell. Fix: name the policy (probably "a prop samples the light at its origin cell and that is its `light`").
6. **Scripting.** `SCRIPT_PLAYER` edits (`wire.rs:63-66`) go through the same edit path as a player's. Scripts can `set_block` as fast as their `ScriptBuckets` (`world.rs:9971`) permit. Light work should spend from the same cell bucket (or a new "light cells" bucket) or scripts are the next outage vector.
7. **Neighbour borders between planet tiles.** `vox-server::neighbours` (ADR 0005 step 2) keeps world-to-world links; sky light can propagate across a tile edge. The design silently assumes each chunk is self-contained. At minimum: "sky light stops at the tile's bounds; the seam is hidden by the fog" or an explicit edge-light exchange.
8. **Portal echoes.** `ToClient::Prepare` (wire.rs:422-427) pre-fetches the next world's chunks. Must `ChunkLight` ride with those too? Say yes.
9. **Snapshots and restore.** `<db>.snapshots/` hold zone blobs; `--restore-at` reads them back (`bins/vox-server/src/snapshot.rs`). A snapshot made in format 3 must be restorable on format 3 servers; a snapshot made in format 2 must still restore on a format 3 server. Say so.
10. **Browser memory.** Wasm32 is 32-bit. If a browser holds 1,024 chunks in view, dense light at 32 KiB/chunk is 32 MiB worst case, but with `Uniform` compression for sky=0 and sky=15 chunks it collapses to a byte. The design should put the budget in one line: "wasm32 holds the light in the same `Store` shape; expected ≤ 8 MiB in view".

---

### 8. [minor] Fact corrections

- §Where things stand, bullet on shading: "Bits 7 is free; nothing else is." — true (verified by counting the comment at `blocks.rs:814-818`), but write "bit 7" (singular).
- §0.1, "`outdoors.rs:626`" — correct for `ambient: 450.0 + 350.0 * day,`.
- §0.3, "`outdoors.rs:597-598`, the daylight constants" and later "`597-604`" — the constants are on lines 597-602 (`day_zen`, `day_hor`, `dusk_zen`, `dusk_hor`, `night_zen`, `night_hor`). 604 is `ground`. Harmless, but pick one range and use it.
- §1.1, "`bins/vox-client/src/lib.rs:528-540`" — Tonemapping is at 530, `Hdr`/`Bloom::NATURAL` at 533-535. Close enough, but call it 520-540 or just 519-536.
- §2.2, "beside the block store" and "same shape as the block store — `Uniform(u8) | Packed { .. }`" — `world::Store` uses palette + packed indices for a reason (`world.rs:66-84`). Light is a smooth scalar: a palette gains you nothing and the packing is the wrong shape. A better analogue is a plain 32 KiB `Box<[u8; VOL]>` plus a `Uniform(u8)` fast path, plus the run-length on the wire. Say so; do not invite the writer to reimplement `Store` for a value with 16 kinds.
- §2.1, "taken from the material's emissive strength, rounded into 0..15 by one table in `vox-core`" — `vox-core` does not know about `materials.json` (that is `vox-world::materials`). The emissive→light-level table has to live where the ids are resolved, i.e. in `vox-world` or at pack-load time with the result cached by block id. Name the right crate.
- §2.4, "`BUILD_PER_TICK` (4,096) and `STATE_PER_TICK` (2,048) in `world.rs`" — correct, lines 225 and 238.

---

### Answers to the five open questions

1. **Client-computed light vs server-sent.** Server-sent. Three reasons: (a) faces merge on light (§2.6), so a drifting client value would re-merge and re-upload the whole visible wall every time the view edge shifts; (b) the server needs block light for gameplay — the dark/light distinction is a natural handle for fire rekindling, mob rules later, trigger "is it dark here", none of which work if only the client knows; (c) the client is already the bottleneck (14.4 ms frame, 2 ms GPU). Store the field.

2. **Vertex layout.** Neither of the stated options as written. Reclaim the per-cell bits (wet 2, char 2, sky-exposed-top 1, plus bit 7) by moving them off the vertex into a per-cell lookup the shader does alongside the light lookup. That frees 6 bits; with shading 8→4 you have 10 bits and comfortable room for 4+4 light with two spare. If that is too intrusive for 0.5, go to 24 bytes — not 20 with 4-bit shading, which does not fit.

3. **Quantise for merging.** Yes — 2 bits each for the merge key (so faces within the same quartile of sky and block light merge), full 4 bits per vertex for the shader. The visible cost is a stepped boundary where lighting changes sharply; that is where you want faces to not merge anyway. Do not even bother shipping a "full-precision merge" variant.

4. **Lit on read vs. a migration.** Neither alone. Migration at **write** time only (first edit to a zone re-writes it with light), plus a background pre-pass worker for the common zones at server start (seeded from the world's spawn, bounded by the same `BORROWED_PER_TICK` budget planet-tile generation uses). The world thread does **no** light work on cold read. If the zone arrives unlit (nothing pre-lit yet), serve it with sky=15/block=0 and let the background job fix it within a few hundred ms. "Lit on read" as the design writes it will cause a 0.4.4 outage.

5. **Part 0 stopgap.** Ship part 0 immediately. The interior-dark problem is the whole point — a dark interior reads as a dark interior. The authored "fire in every hearth" is a four-line level tweak and good discipline regardless of part 2 (interiors with a hearth are more inviting than interiors lit by nothing in particular). Do **not** hold part 0 behind part 2; the whole reorder of this plan is on the premise that part 0 is cheap and reversible.

---

### Verified OK

- The quoted ambient numbers at `outdoors.rs:626` (`450.0 + 350.0 * day`), `:931` (sea 900.0), `:962` (islands 1600.0) and the day/dusk/night sky constants at `:597-602`.
- The vertex bit map at `crates/vox-world/src/blocks.rs:814-818` and `mesh_cells` at `blocks.rs:1154`.
- `PROTOCOL = 17` at `crates/vox-core/src/wire.rs:50`, `MAX_STATE_CHANGES = 4096` at `:71`, `MAX_MESSAGE = 64 * 1024` at `:225`, every existing `ToClient` variant "added last" discipline.
- `ChunkStates` is a `BTreeMap<(u16, u8), u16>` as described (`state.rs:84-87`), capped by `MAX_STATES_PER_CHUNK = 4096` and `MAX_STATE_BLOB = 64 * 1024`.
- `yard.json` line 7 `"time": 16.5`, line 11 `"clouds": 0.45`.
- Biome fog tints: `forest [0.86, 0.95, 0.86]`, `swamp [0.82, 0.9, 0.76]`, `ash_wastes [0.82, 0.74, 0.7]` at `data/biomes.json:22,58,70`.
- Emissive strengths at `data/materials.json`: `lamp_brass 6.0` (:370), `lumen_plaster 2.2` (:410), `crystal_ice 3.5` (:430), `magma_lava 7.0` (:450), `fire_hearth 8.0` (:510).
- `BUILD_PER_TICK = 4_096` (`bins/vox-server/src/world.rs:225`), `STATE_PER_TICK = 2048` (`:238`), the `cfg.edit_rate` Bucket at `:1686`, `EDIT_RATE = 10.0` (`lib.rs:114`), `FILL_CELLS_PER_MINUTE = 262_144` (`lib.rs:120`).
- `FORMAT_VERSION = 2` and the readable `VERSION_CHUNKS_ONLY = 1` at `crates/vox-format/src/zone.rs:44-46`.
- The fire scheduler's per-tick cap and rotating window at `sim.rs:606-615` — the exact pattern §2.4 should copy and does roughly describe.
- Camera init at `bins/vox-client/src/lib.rs:520-536` (Tonemapping, Hdr+Bloom::NATURAL at Medium+).

### Commands for the supervisor to run

- `cargo test --workspace` — nothing to run against this design yet; both predecessor docs and this plan are prose. Once bead 6 lands, the mesh_profile numbers it produces should be pasted back into §2.6 before bead 7 starts.
- `tools/dev/screenshots.sh` — baseline every world before bead 1 lands (§0.5 asks for it; worth queueing now so the diff is ready).
- `tools/dev/check_links.sh docs/design/light.md` — verify the four relative links (`teardown-look-and-light.md`, `natural-light-art-direction.md`, `../releases/0.4.2.md`, `render-hot-path.md`).