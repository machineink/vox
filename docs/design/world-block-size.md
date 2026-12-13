# Block size per world: a planet of half-metre blocks

Status: proposed, 2026-12-13. Owner's request: a separate planet whose blocks are bigger than
today's quarter-metre blocks. Owner's choice (of 0.375 m real, 0.5 m real, 0.5 m faked on the
0.25 m grid): **real 0.5 m blocks**.

Related: [block-scale.md](block-scale.md) (the move to 0.25 m everywhere, and the rule "metres in
the code, blocks from one constant"), [planet.md](planet.md) (planets as tiles),
[far-field-octree.md](far-field-octree.md), [ai-navigation.md](ai-navigation.md).

## Why 0.5 m, not 1.5 times (0.375 m)

| | 0.375 m | 0.5 m |
| --- | --- | --- |
| Prop positions (5 cm units) | 7.5 a block: not whole | 10 a block |
| Prop footprints (0.5 m cells) | 1.33 blocks | 1 block |
| Far-tile cells (0.5 m) | 1.33 blocks | 1 block |
| Step up (0.525 m) | 1.4 blocks | 1.05 blocks, as before 0.25 m |
| Crossing from a 0.25 m world | positions × 1.5, rounded | × 2 (or ÷ 2), exact |
| Voxels for the same space | 30 % | 12.5 % |

Every size that is a whole number of half-metres stays whole at 0.5 m. 0.375 m would need its own
fix in each row.

## What changes for a player on that planet

| | 0.25 m worlds | 0.5 m planet |
| --- | --- | --- |
| A block | 0.25 m | 0.5 m |
| A player | 7.2 × 2.4 blocks (1.8 m) | 3.6 × 1.2 blocks (1.8 m) |
| Stepping up | two blocks | one block |
| Reach, speeds, jump | in metres, unchanged | the same in metres |
| Textures | 1 m across (4 × 4 blocks) | 1 m across (2 × 2 blocks); the shader already works in metres |
| Building | 200 blocks per Authority | the same per block, so a wall costs a quarter as much |

## The rule: a world's scale, not a constant

`vox_core::BLOCK_M` (0.25) is a compile-time constant today, and about 80 constants are written
`in_blocks(metres)` from it (`body`, `moves`, `edit`, `portal`, `nav`, `entity`, `trigger`, the
server's `world/consts.rs`, the client's reach, push, voice and editor sizes, the directory's
plots). Half the plumbing is already there: the server keeps `cfg.block_size`, sends it in
`Welcome`, and the client keeps `w.block_size` and draws with it.

- **`vox_core::Scale`**: a world's block size, one of a fixed set (`Quarter` = 0.25 m,
  `Half` = 0.5 m). `scale.blocks(metres)`, `scale.whole(metres)`, `scale.block_m()`. Nothing
  else: no free-form sizes.
- Each `const X: f32 = in_blocks(m)` becomes `const X_M: f32 = m` plus a use site that asks the
  world's scale. Where the same few sizes are read in a hot loop (the body sweep, the move check,
  A\*), a small `Sizes` struct is worked out once per world from its scale.
- `BLOCK_M` and `in_blocks` stay as the default (`Scale::Quarter`) for tests and tools, so the
  0.25 m worlds' behaviour is checked to be the same before and after (their existing tests
  unchanged).
- `blocks.json`'s `block_size` stops being checked against one constant; a world's `world.ron`
  gets `block_m: 0.5` (absent means 0.25), and the server refuses any other value.

## Protocol and crossings

- Protocol 19: `Welcome.block_size` becomes binding. A 18 client would draw a 0.5 m world with
  0.25 m physics, so it is refused ("update the game").
- Positions, motion and tickets are in the receiving world's blocks. A trip between worlds of
  different scales converts through metres in one place (`travel::Motion::rescaled`, and the
  arrival point the destination already chooses). Neighbour links only join tiles of one planet,
  so they never cross scales; the link handshake refuses a scale mismatch.
- Props are stored in 5 cm units and half-metre cells already; at 0.5 m a cell is one block
  (`PROP_CELL_BLOCKS` from the scale).

## The planet: the Dark Sea

Owner's choice (2026-12-13): the half-metre planet is the Dark Sea made into its own planet, with
the hand-built sea (the Landing, the pier and the Lighthouse, the stacks, the wreck) as its first
place, as the yard is Home's. Its look (a stormy sky, the sea, the climate) comes from the
per-planet `planet.ron` knobs built with the other scenes' planets, not from this work.

- Its name is **Tempest**. Its folder is `data/worlds/tempest/` (built): `world.ron` with
  `generator: Planet` (seed `0x7E3D_5EA0`, 256 × 128 tiles), `block_m: 0.5` and the sea as its
  place; `planet.ron` with an ocean planet's numbers (a fifth land, half the lows storms). The sea
  stands on tile (12, 91), 30° south in open water about 400 m off low islands (generator 4, with two moons and tides),
  its water at the planet's sea level. `vox-host --world tempest` serves it; every tile takes the
  planet's block size, and a place of another size than its planet is refused.
- **The generator runs unchanged, in blocks.** Its heights are written `metres * 4` (quarter-metre
  blocks), so at 0.5 m its land is twice as tall and wide in metres. `planet.ron` halves the
  height numbers (`mountain_m`, `continent_m`, `ocean_m`) to give the heights wanted; a tile is
  1,024 blocks, 512 m. What it grows (trees, plants) is twice its Home size, which suits a stormy
  coast; settlements are off on this planet (`settlement_permille: 0`) until their recipes take a
  scale. Making the generator itself scale-aware is left for when a second half-metre planet needs it.
- **The place:** the sea is a quarter-metre level, so it is converted once to half-metre blocks
  (each 2 × 2 × 2 cube becomes one block, the most common solid block winning; positions halved) by
  `vox-convert --half data/worlds/sea data/worlds/sea-half` (built; a test keeps it current). The
  sea was drawn in half-metre units to begin with (`tools/assets/build_sea.py`), so this mostly
  gives back its first shape. The quarter-metre Dark Sea world stays as it
  is for whoever links to it.
- Far tiles are in blocks too (a tile of 1,024 blocks, cells of two), so they need no change.
- Plots on that planet (directory): its plot size and spawn clearance in its blocks; the directory
  learns each world's scale from the world's report.
- Reached by a doorway in Limbo first (cheapest); the gates between planets come with the other
  scenes' planets.

## Cost

- **Voxels:** 1/8 per volume, faces about 1/4 per area. Draw and fog distances are in metres and
  stay put, so the same view holds a quarter of the faces and an eighth of the chunks: the
  Steam Deck's main cost (meshing and upload, docs/design/load-performance.md) goes down.
- **Code:** about 270 sites read `BLOCK_M` or `in_blocks` (vox-core 95, vox-world 115,
  vox-server 43, the rest in the directory and client). Most are a mechanical rewrite.
- **Risk:** the 0.25 m worlds must not change. Their tests stay as they are, and a witness run of
  the orbit fall and the portal loop before and after.

## Order of work

1. `Scale` in `vox-core`; body, moves, edit, portal, health, relief, trigger, entity and wire take
   a scale. Tests at both scales for body and moves.
2. Server: `world.ron`'s `block_m`, `cfg.block_size` from it, `world/consts.rs` and agents' sizes
   from the scale; protocol 19; motion rescaled on trips; link handshake checks the scale.
3. Client: reach, push, camera, portals, voice, editor sizes from `w.block_size`; far tiles and
   rings by the world's scale.
4. The planet: world folder, generator in metres, plants and settlements at the scale, a Limbo
   doorway, directory plots by scale.
5. Navigation and agents at the world's scale (after the villagers' pull request, #205, merges:
   it changes `nav` and `agents`).
6. Measure on the Deck profile: join, frame time and memory on the new planet against Home.

## Open questions

- Its look (a stormy sky, the sea's water colour) waits on `planet.ron`'s look knobs; its tiles
  have Home's sky until then. Ground relief's dips are sized in quarter-metre blocks, so they come
  out twice as deep there.
- Tiles 512 m (proposed: no grid changes) or 256 m (512 blocks; the far grid and atlas change).
