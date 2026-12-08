use super::*;

const STONE: u16 = 1;
const GLASS: u16 = 2;
/// A 2 x 2 x 2 chunk world, so there are chunk boundaries at 32.
const B: Bounds = Bounds { lo: [0; 3], hi: [64; 3] };

fn stone(id: u16) -> bool {
    id == STONE
}

fn all_keys() -> Vec<ChunkKey> {
    let mut v = Vec::new();
    for x in 0..2 {
        for y in 0..2 {
            for z in 0..2 {
                v.push(ChunkKey([x, y, z]));
            }
        }
    }
    v
}

fn fill(w: &mut World, lo: Cell, hi: Cell, id: u16) {
    for x in lo[0]..hi[0] {
        for y in lo[1]..hi[1] {
            for z in lo[2]..hi[2] {
                w.set([x, y, z], id);
            }
        }
    }
}

/// The `(sky, block)` at a cell that the map holds.
fn light_at(out: &LightMap, c: Cell) -> (u8, u8) {
    out.get(ChunkKey::of(c)).expect("a listed chunk").get(index(c) as u16)
}

fn sky(out: &LightMap, c: Cell) -> u8 {
    light_at(out, c).0
}

/// A world with a stone floor below y 10 and a stone roof at y 40 over x < 40: a cave of air
/// between them, open on its east side at x 40, where the air goes up to the sky.
fn cave() -> World {
    let mut w = World::new(B, 2);
    fill(&mut w, [0, 0, 0], [64, 10, 64], STONE);
    fill(&mut w, [0, 40, 0], [40, 41, 64], STONE);
    w
}

#[test]
fn an_open_column_is_15_all_the_way_down() {
    let w = World::new(B, 2);
    let mut out = LightMap::default();
    let relit = sky_pass(&w, &stone, &all_keys(), &mut out);
    for y in [0, 1, 31, 32, 63] {
        assert_eq!(sky(&out, [5, y, 5]), 15, "y {y}");
    }
    // every chunk went from dark to lit
    assert_eq!(relit.len(), 8);
}

#[test]
fn a_roof_puts_0_under_it() {
    let mut w = World::new(B, 2);
    fill(&mut w, [0, 40, 0], [64, 41, 64], STONE);
    let mut out = LightMap::default();
    let relit = sky_pass(&w, &stone, &all_keys(), &mut out);
    for y in [0, 39, 40] {
        assert_eq!(sky(&out, [9, y, 9]), 0, "under the roof at y {y}");
    }
    for y in [41, 63] {
        assert_eq!(sky(&out, [9, y, 9]), 15, "above the roof at y {y}");
    }
    // the dark chunk under the roof is one byte, and it did not change
    assert!(out.get(ChunkKey([0, 0, 0])).expect("listed").is_uniform());
    assert!(!relit.contains(ChunkKey([0, 0, 0])));
    assert!(relit.contains(ChunkKey([0, 1, 0])));
}

#[test]
fn a_cave_mouth_is_lit_falling_by_one_a_block() {
    let w = cave();
    let mut out = LightMap::default();
    sky_pass(&w, &stone, &all_keys(), &mut out);
    assert_eq!(sky(&out, [40, 20, 5]), 15, "the opening");
    assert_eq!(sky(&out, [39, 20, 5]), 14);
    assert_eq!(sky(&out, [38, 20, 5]), 13);
    assert_eq!(sky(&out, [37, 20, 5]), 12);
    assert_eq!(sky(&out, [30, 20, 5]), 5);
    // too far from the opening to reach
    assert_eq!(sky(&out, [10, 20, 5]), 0);
    // the roof itself and the sky above it
    assert_eq!(sky(&out, [10, 40, 5]), 0);
    assert_eq!(sky(&out, [10, 41, 5]), 15);
}

#[test]
fn the_spread_crosses_a_chunk_boundary_when_both_chunks_are_listed() {
    let w = cave();
    let mut out = LightMap::default();
    sky_pass(&w, &stone, &[ChunkKey([0, 0, 0]), ChunkKey([1, 0, 0])], &mut out);
    // x 31 is in the chunk at x 0, x 32 in the chunk at x 1
    assert_eq!(sky(&out, [32, 20, 5]), 7);
    assert_eq!(sky(&out, [31, 20, 5]), 6);
}

#[test]
fn the_spread_stops_at_a_chunk_that_is_not_listed() {
    let w = cave();
    let mut out = LightMap::default();
    sky_pass(&w, &stone, &[ChunkKey([1, 0, 0])], &mut out);
    assert!(out.get(ChunkKey([0, 0, 0])).is_none(), "an unlisted chunk is not written");
    assert_eq!(sky(&out, [32, 20, 5]), 7);
}

#[test]
fn a_column_with_nothing_in_it_stays_uniform() {
    let w = World::new(B, 2);
    let mut out = LightMap::default();
    // a key far outside the world lists nothing and must not overflow
    let mut keys = all_keys();
    keys.push(ChunkKey([1 << 30, 0, 0]));
    let relit = sky_pass(&w, &stone, &keys, &mut out);
    for k in all_keys() {
        let l = out.get(k).expect("listed");
        assert!(l.is_uniform(), "{k:?}");
        assert_eq!(l.get(0), (15, 0));
    }
    assert!(!relit.contains(ChunkKey([1 << 30, 0, 0])));
}

#[test]
fn only_the_solid_ids_block_light() {
    let mut w = World::new(B, 2);
    fill(&mut w, [0, 40, 0], [64, 41, 64], GLASS);
    let mut out = LightMap::default();
    sky_pass(&w, &stone, &all_keys(), &mut out);
    // glass is not in `stone`, so the light goes straight through it
    assert_eq!(sky(&out, [9, 0, 9]), 15);
    assert_eq!(light_at(&out, [9, 40, 9]), (15, 0));
    assert_eq!(w.get([9, 40, 9]), GLASS);
}

#[test]
fn tall_bounds_with_empty_chunks_skips_them() {
    // A world with tall bounds (like a planet tile, 8704 blocks of empty air)
    // and a stone floor. The sky scan should skip empty chunks efficiently.
    let tall_bounds = Bounds { lo: [0, -8704, 0], hi: [64, 64, 64] };
    let mut w = World::new(tall_bounds, 2);
    // Place a stone floor at y=0
    for x in 0..64 {
        for z in 0..64 {
            w.set([x, 0, z], STONE);
        }
    }

    let mut out = LightMap::default();
    // List the floor chunk (y=0) and one above it
    let keys = vec![ChunkKey([0, 0, 0]), ChunkKey([0, 1, 0])];

    // Run the sky pass: should complete quickly even with tall bounds
    // because it skips the many absent chunks above and below.
    let relit = sky_pass(&w, &stone, &keys, &mut out);

    // Verify the light is correct: the cells above the stone are lit (15).
    // We can only check cells in the listed chunks ([0, 0, 0] and [0, 1, 0]).
    assert_eq!(sky(&out, [0, 1, 0]), 15, "air above stone is lit");
    assert_eq!(sky(&out, [0, 32, 0]), 15, "air in chunk above is lit");

    // The floor chunk should have been relit
    assert!(relit.contains(ChunkKey([0, 0, 0])));
}
