use super::*;

const STONE: u16 = 1;
/// a lamp: emits 15
const LAMP: u16 = 2;
/// a dimmer lamp: emits 9
const DIM: u16 = 3;
/// a block with no emit (0)
const PLAIN: u16 = 4;
/// emits 200, past the 0..=15 range, so it is clamped
const BRIGHT: u16 = 5;
/// the same 2 x 2 x 2 chunk world as the sky tests
const B: Bounds = Bounds { lo: [0; 3], hi: [64; 3] };

fn emit(id: u16) -> u8 {
    match id {
        LAMP => 15,
        DIM => 9,
        BRIGHT => 200,
        _ => 0,
    }
}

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

/// A world of open air with the given blocks placed.
fn world_with(blocks: &[(Cell, u16)]) -> World {
    let mut w = World::new(B, 6);
    for &(c, id) in blocks {
        w.set(c, id);
    }
    w
}

/// The `(sky, block)` at a cell that the map holds.
fn light_at(out: &LightMap, c: Cell) -> (u8, u8) {
    out.get(ChunkKey::of(c)).expect("a listed chunk").get(index(c) as u16)
}

fn block(out: &LightMap, c: Cell) -> u8 {
    light_at(out, c).1
}

fn sky(out: &LightMap, c: Cell) -> u8 {
    light_at(out, c).0
}

#[test]
fn one_lamp_in_open_air_falls_by_one_a_block() {
    let w = world_with(&[([10, 10, 10], LAMP)]);
    let mut out = LightMap::default();
    let relit = block_pass(&w, &emit, &stone, &all_keys(), &mut out);
    assert_eq!(block(&out, [10, 10, 10]), 15, "the source");
    assert_eq!(block(&out, [11, 10, 10]), 14);
    assert_eq!(block(&out, [12, 10, 10]), 13);
    assert_eq!(block(&out, [13, 10, 10]), 12);
    // the spread goes in six directions, so a diagonal cell is as far as its steps: 2 away
    assert_eq!(block(&out, [11, 11, 10]), 13);
    assert_eq!(block(&out, [10, 8, 7]), 10, "five steps away");
    assert_eq!(block(&out, [0, 10, 10]), 5, "ten steps away");
    // fourteen steps is the last cell that gets any light: 15 falls by 1 a step, so a cell
    // fifteen steps away would be 0, which is no light at all
    assert_eq!(block(&out, [10, 24, 10]), 1, "fourteen steps away, the last lit cell");
    assert_eq!(block(&out, [10, 25, 10]), 0, "fifteen steps away");
    assert_eq!(block(&out, [10, 26, 10]), 0, "sixteen steps away");
    assert!(relit.contains(ChunkKey([0, 0, 0])));
}

#[test]
fn two_lamps_take_the_brighter() {
    let w = world_with(&[([10, 10, 10], LAMP), ([14, 10, 10], DIM)]);
    let mut out = LightMap::default();
    block_pass(&w, &emit, &stone, &all_keys(), &mut out);
    // two steps from the lamp (13) and from the dim lamp (7): the lamp
    assert_eq!(block(&out, [12, 10, 10]), 13);
    // the dim lamp's own cell: the lamp is four steps off, 11, which beats its 9
    assert_eq!(block(&out, [14, 10, 10]), 11);
    // two steps past the dim lamp (7) and six from the lamp (9): the lamp's 9 is the brighter
    assert_eq!(block(&out, [16, 10, 10]), 9);
}

#[test]
fn a_lamp_behind_a_wall_does_not_light_the_far_side() {
    let mut w = world_with(&[([10, 10, 10], LAMP)]);
    // a wall across the whole world at x 12
    fill(&mut w, [12, 0, 0], [13, 64, 64], STONE);
    let mut out = LightMap::default();
    block_pass(&w, &emit, &stone, &all_keys(), &mut out);
    assert_eq!(block(&out, [11, 10, 10]), 14, "this side");
    assert_eq!(block(&out, [12, 10, 10]), 0, "the wall takes no light");
    assert_eq!(block(&out, [13, 10, 10]), 0, "the far side");
    assert_eq!(block(&out, [20, 10, 10]), 0, "the far side, further on");
}

#[test]
fn an_emit_of_zero_is_not_a_source() {
    let w = world_with(&[([10, 10, 10], PLAIN)]);
    let mut out = LightMap::default();
    let relit = block_pass(&w, &emit, &stone, &all_keys(), &mut out);
    assert!(relit.is_empty(), "nothing lit");
    for k in all_keys() {
        let l = out.get(k).expect("listed");
        assert!(l.is_uniform(), "{k:?}");
        assert_eq!(l.get(0), (0, 0));
    }
}

#[test]
fn strength_above_15_is_clamped() {
    let w = world_with(&[([10, 10, 10], BRIGHT)]);
    let mut out = LightMap::default();
    block_pass(&w, &emit, &stone, &all_keys(), &mut out);
    assert_eq!(block(&out, [10, 10, 10]), 15, "the source, clamped from 200");
    assert_eq!(block(&out, [11, 10, 10]), 14);
}

#[test]
fn the_block_pass_keeps_the_sky_light() {
    let w = world_with(&[([10, 10, 10], LAMP)]);
    let mut out = LightMap::default();
    sky_pass(&w, &stone, &all_keys(), &mut out);
    block_pass(&w, &emit, &stone, &all_keys(), &mut out);
    assert_eq!(sky(&out, [10, 10, 10]), 15, "the open sky stays");
    assert_eq!(sky(&out, [11, 10, 10]), 15);
    assert_eq!(block(&out, [11, 10, 10]), 14);
}

#[test]
fn a_lamp_in_an_unlisted_chunk_does_not_light_a_listed_one() {
    // the lamp is in the chunk at x 0; only the chunk at x 1 is listed, as the sky pass does
    let w = world_with(&[([30, 10, 10], LAMP)]);
    let mut out = LightMap::default();
    block_pass(&w, &emit, &stone, &[ChunkKey([1, 0, 0])], &mut out);
    assert!(out.get(ChunkKey([0, 0, 0])).is_none(), "an unlisted chunk is not written");
    assert_eq!(block(&out, [32, 10, 10]), 0);
}

#[test]
fn a_dark_world_is_uniform_and_relights_nothing() {
    let w = World::new(B, 6);
    let mut out = LightMap::default();
    let relit = block_pass(&w, &emit, &stone, &all_keys(), &mut out);
    assert!(relit.is_empty());
    assert!(out.get(ChunkKey([0, 0, 0])).expect("listed").is_uniform());
}
