use super::*;

const STONE: u16 = 1;
const LAMP: u16 = 2;

fn solid(id: u16) -> bool {
    id == STONE
}
fn emit(id: u16) -> u8 {
    if id == LAMP { 15 } else { 0 }
}
fn block(out: &LightMap, c: Cell) -> u8 {
    out.get(ChunkKey::of(c)).map_or(0, |l| l.get(index(c) as u16).1)
}
/// A world three columns wide (chunks x = 0, 1, 2) with a roof, so the sky does not drown the
/// block light being measured.
fn roofed() -> World {
    let b = Bounds { lo: [0, 0, 0], hi: [3 * CHUNK, CHUNK, CHUNK] };
    let mut w = World::new(b, 4);
    for x in 0..3 * CHUNK {
        for z in 0..CHUNK {
            w.set([x, CHUNK - 1, z], STONE);
        }
    }
    w
}
fn light(w: &World, col: (i32, i32), lit: &[(i32, i32)], out: &mut LightMap) -> Relit {
    let is_lit = |c: (i32, i32)| lit.contains(&c);
    light_column(w, &solid, &emit, col, &is_lit, out)
}

/// A lamp near a column's border lights the neighbour when that neighbour is already lit, and
/// does not when it is not: `spread` writes only into listed chunks (light.rs `open_to`).
#[test]
fn a_lamp_near_the_border_lights_a_lit_neighbour_and_not_an_unlit_one() {
    let mut w = roofed();
    w.set([CHUNK - 3, 2, 16], LAMP); // three blocks inside column 0, next to column 1
    let over = [CHUNK + 1, 2, 16]; // in column 1, five blocks from the lamp

    let mut alone = LightMap::default();
    light(&w, (0, 0), &[], &mut alone);
    assert_eq!(block(&alone, over), 0, "an unlit neighbour is not written into");

    let mut with = LightMap::default();
    light(&w, (1, 0), &[], &mut with); // column 1 first, so it counts as lit
    light(&w, (0, 0), &[(1, 0)], &mut with);
    assert!(block(&with, over) > 0, "a lit neighbour takes the lamp's light across the border");
}

/// The seam heals: lighting both columns in either order ends at the same light as lighting
/// them together, because a column lists its lit neighbours and `spread` only raises.
#[test]
fn lighting_the_neighbour_afterwards_heals_the_seam() {
    let mut w = roofed();
    w.set([CHUNK - 3, 2, 16], LAMP);
    let mut apart = LightMap::default();
    light(&w, (0, 0), &[], &mut apart);
    light(&w, (1, 0), &[(0, 0)], &mut apart);

    let keys: Vec<ChunkKey> = (0..2).map(|x| ChunkKey([x, 0, 0])).collect();
    let mut together = LightMap::default();
    sky_pass(&w, &solid, &keys, &mut together);
    block_pass(&w, &emit, &solid, &keys, &mut together);
    for k in keys {
        assert_eq!(apart.get(k), together.get(k), "chunk {k:?} after the seam healed");
    }
}

/// The case the reviewer of bead vox-lo1.29 found: a column must not **recompute** its lit
/// neighbours, only raise them. The first draft listed them in the passes, which reset their
/// levels and erased the light they had taken from a third column outside the listed set.
#[test]
fn lighting_a_column_does_not_erase_what_a_third_column_gave_its_neighbour() {
    let mut w = roofed();
    w.set([2 * CHUNK + 2, 2, 16], LAMP); // in column 2, near column 1's border
    let in_one = [2 * CHUNK - 2, 2, 16]; // in column 1, four blocks from the lamp

    let mut out = LightMap::default();
    light(&w, (1, 0), &[], &mut out);
    light(&w, (2, 0), &[(1, 0)], &mut out); // column 2 raises column 1 across the border
    let from_two = block(&out, in_one);
    assert!(from_two > 0, "column 2's lamp reached column 1");

    // now light column 0, which lists column 1 as a lit neighbour. Column 1 must keep the light
    // column 2 gave it: column 0 does not list column 2 and cannot recompute it.
    light(&w, (0, 0), &[(1, 0)], &mut out);
    assert_eq!(block(&out, in_one), from_two, "column 1 kept the light from column 2");
}

fn sky_at(out: &LightMap, c: Cell) -> u8 {
    out.get(ChunkKey::of(c)).map_or(0, |l| l.get(index(c) as u16).0)
}

/// A digest of a whole result: every chunk's encoded light, then the chunks that changed, in
/// order. FNV-1a, so a pinned value does not depend on the standard library's hasher.
fn digest(out: &LightMap, relit: &Relit) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for &b in bytes {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for (k, l) in out.iter() {
        for v in k.0 {
            eat(&v.to_le_bytes());
        }
        eat(&l.encode());
    }
    for k in relit.iter() {
        for v in k.0 {
            eat(&v.to_le_bytes());
        }
    }
    h
}

/// The sky and block passes over three by two by two chunks: a roof with a hole that straddles
/// both the x and the z border of the chunks, a wall under the roof, and three lamps, one on an
/// x border, one above the roof beside the hole, one on a corner of four chunks. The passes
/// list `keys`.
fn scene(keys: &[ChunkKey]) -> (LightMap, Relit) {
    let b = Bounds { lo: [0, 0, 0], hi: [3 * CHUNK, 2 * CHUNK, 2 * CHUNK] };
    let mut w = World::new(b, 4);
    for x in 0..3 * CHUNK {
        for z in 0..2 * CHUNK {
            if !((30..=33).contains(&x) && (30..=33).contains(&z)) {
                w.set([x, 40, z], STONE);
            }
        }
    }
    for y in 0..20 {
        w.set([32, y, 10], STONE);
    }
    w.set([31, 10, 40], LAMP);
    w.set([33, 50, 31], LAMP);
    w.set([64, 2, 32], LAMP);
    let mut out = LightMap::default();
    let mut relit = sky_pass(&w, &solid, keys, &mut out);
    relit.changed.extend(block_pass(&w, &emit, &solid, keys, &mut out).changed);
    (out, relit)
}

/// The full result of the passes is the one the per-cell seeding gave before `vox-lo1.31`: the
/// digests were taken from the code before that change, over every chunk and over a listed set
/// that leaves some chunks out. The readable cells are the same scene's light by hand: the hole
/// is open to the sky, and the lamp's light falls a step a block across the x border.
#[test]
fn the_full_result_over_several_chunks_is_unchanged() {
    let all: Vec<ChunkKey> = (0..3).flat_map(|x| (0..2).flat_map(move |y| (0..2).map(move |z| ChunkKey([x, y, z])))).collect();
    let (out, relit) = scene(&all);
    assert_eq!(sky_at(&out, [31, 20, 31]), 15, "sky comes down the hole");
    assert_eq!(sky_at(&out, [29, 20, 31]), 14, "and falls a block beside it");
    assert_eq!(block(&out, [31, 10, 40]), 15, "the lamp");
    assert_eq!(block(&out, [32, 10, 40]), 14, "the lamp's light across the x border");
    assert_eq!(digest(&out, &relit), 11014282812730293931, "the full result");

    let part: Vec<ChunkKey> = all.iter().copied().filter(|k| k.0[0] < 2).collect();
    let (out, relit) = scene(&part);
    assert_eq!(digest(&out, &relit), 3855129061275331304, "the result over the listed chunks only");
}
