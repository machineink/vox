use super::*;

const STONE: u16 = 1;
/// a lamp that lets light through
const LAMP: u16 = 2;
/// a lamp that blocks light: solid, and it emits 12
const SOLID_LAMP: u16 = 3;
/// a block that lets light through and emits nothing
const GLASS: u16 = 4;
/// the height of the roof in the shaft worlds
const ROOF_Y: i32 = 40;

fn solid(id: u16) -> bool {
    id == STONE || id == SOLID_LAMP
}

fn emit(id: u16) -> u8 {
    match id {
        LAMP => 15,
        SOLID_LAMP => 12,
        _ => 0,
    }
}

/// 64 x 64 x 64 blocks: eight chunks.
const SMALL: Bounds = Bounds { lo: [0; 3], hi: [64; 3] };

/// Every chunk of a world whose bounds start at 0 and are whole chunks.
fn chunks(b: Bounds) -> Vec<ChunkKey> {
    let mut v = Vec::new();
    for x in 0..b.hi[0] / CHUNK {
        for y in 0..b.hi[1] / CHUNK {
            for z in 0..b.hi[2] / CHUNK {
                v.push(ChunkKey([x, y, z]));
            }
        }
    }
    v
}

/// The light a full pass gives: the sky, then the block light.
fn full(w: &World, keys: &[ChunkKey]) -> LightMap {
    let mut out = LightMap::default();
    sky_pass(w, &solid, keys, &mut out);
    block_pass(w, &emit, &solid, keys, &mut out);
    out
}

/// Runs one edit to its end, `cells` cells a call. Returns the relit set and the call count.
fn edit_all(w: &World, at: Cell, keys: &[ChunkKey], out: &mut LightMap, cells: usize) -> (Relit, usize) {
    let mut budget = Budget::new(cells);
    let mut relit = edit(w, &solid, &emit, at, keys, out, &mut budget);
    let mut calls = 1;
    while budget.is_pending() {
        // a call that leaves work behind has spent its whole allowance
        assert_eq!(budget.left(), 0, "a pending call spends its allowance");
        budget.refill(cells);
        relit = edit(w, &solid, &emit, at, keys, out, &mut budget);
        calls += 1;
        assert!(calls < 10_000_000, "a fill that never finishes");
    }
    (relit, calls)
}

fn same(out: &LightMap, want: &LightMap, keys: &[ChunkKey]) {
    for &k in keys {
        assert_eq!(out.get(k), want.get(k), "chunk {k:?}");
    }
}

fn sky(out: &LightMap, c: Cell) -> u8 {
    out.get(ChunkKey::of(c)).expect("a listed chunk").get(index(c) as u16).0
}

fn block(out: &LightMap, c: Cell) -> u8 {
    out.get(ChunkKey::of(c)).expect("a listed chunk").get(index(c) as u16).1
}

/// A roof of stone at y `ROOF_Y` over the whole floor, with one hole at (50, ROOF_Y, 50). Air
/// under the hole is open to the sky; air under the roof is not. `capped` closes the hole.
fn shaft_world(capped: bool) -> World {
    let mut w = World::new(SMALL, 4);
    for x in 0..64 {
        for z in 0..64 {
            if (x, z) != (50, 50) {
                w.set([x, ROOF_Y, z], STONE);
            }
        }
    }
    if capped {
        w.set([50, ROOF_Y, 50], STONE);
    }
    w
}

#[test]
fn a_cap_on_a_shaft_darkens_the_shaft_and_its_halo() {
    let keys = chunks(SMALL);
    let mut w = shaft_world(false);
    let mut out = full(&w, &keys);
    assert_eq!(sky(&out, [50, 20, 50]), 15, "the shaft before the cap");
    assert_eq!(sky(&out, [40, 20, 50]), 5, "the halo before the cap");

    w.set([50, ROOF_Y, 50], STONE);
    edit_all(&w, [50, ROOF_Y, 50], &keys, &mut out, usize::MAX);
    for y in 0..ROOF_Y {
        assert_eq!(sky(&out, [50, y, 50]), 0, "the shaft under the cap, y {y}");
    }
    assert_eq!(sky(&out, [40, 20, 50]), 0, "the halo goes dark with the shaft");
    assert_eq!(sky(&out, [49, 39, 50]), 0);
    // the sky above the roof is untouched
    assert_eq!(sky(&out, [50, ROOF_Y + 1, 50]), 15);
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn removing_the_cap_brings_back_exactly_a_full_pass() {
    let keys = chunks(SMALL);
    let mut w = shaft_world(true);
    let mut out = full(&w, &keys);
    assert_eq!(sky(&out, [50, 20, 50]), 0);

    w.set([50, ROOF_Y, 50], 0);
    edit_all(&w, [50, ROOF_Y, 50], &keys, &mut out, usize::MAX);
    same(&out, &full(&w, &keys), &keys);
    assert_eq!(sky(&out, [50, 20, 50]), 15);
    assert_eq!(sky(&out, [40, 20, 50]), 5);
}

#[test]
fn a_cap_on_a_tall_shaft_takes_the_whole_column_down() {
    // 128 blocks of air under a roof at y 100: the worst case of the sky walk, in miniature
    let b = Bounds { lo: [0; 3], hi: [32, 128, 32] };
    let keys = chunks(b);
    let mut w = World::new(b, 4);
    for x in 0..32 {
        for z in 0..32 {
            if (x, z) != (16, 16) {
                w.set([x, 100, z], STONE);
            }
        }
    }
    let mut out = full(&w, &keys);
    assert_eq!(sky(&out, [16, 0, 16]), 15);

    w.set([16, 100, 16], STONE);
    let mut budget = Budget::new(usize::MAX);
    edit(&w, &solid, &emit, [16, 100, 16], &keys, &mut out, &mut budget);
    assert!(!budget.is_pending());
    assert!(usize::MAX - budget.left() >= 100, "the walk went down the column");
    for y in 0..100 {
        assert_eq!(sky(&out, [16, y, 16]), 0, "y {y}");
    }
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn a_fill_that_runs_out_of_budget_gives_the_same_light_and_relit_as_one_call() {
    let keys = chunks(SMALL);
    let mut w = shaft_world(false);
    let start = full(&w, &keys);
    w.set([50, ROOF_Y, 50], STONE);

    let mut one = start.clone();
    let (relit_one, calls_one) = edit_all(&w, [50, ROOF_Y, 50], &keys, &mut one, usize::MAX);
    assert_eq!(calls_one, 1);

    let mut many = start.clone();
    let (relit_many, calls_many) = edit_all(&w, [50, ROOF_Y, 50], &keys, &mut many, 8);
    assert!(calls_many > 10, "eight cells a call takes many calls, got {calls_many}");
    assert_eq!(relit_many, relit_one);
    same(&many, &one, &keys);
    same(&many, &full(&w, &keys), &keys);
}

#[test]
fn a_lamp_placed_and_broken_matches_a_block_pass() {
    let keys = chunks(SMALL);
    let mut w = World::new(SMALL, 4);
    let mut out = full(&w, &keys);
    let lamp = [10, 10, 10];

    w.set(lamp, LAMP);
    edit_all(&w, lamp, &keys, &mut out, usize::MAX);
    same(&out, &full(&w, &keys), &keys);
    assert_eq!(block(&out, lamp), 15);
    assert_eq!(block(&out, [11, 10, 10]), 14);
    // fourteen steps away is the last lit cell, as in the block pass
    assert_eq!(block(&out, [10, 24, 10]), 1);
    assert_eq!(block(&out, [10, 25, 10]), 0);

    w.set(lamp, 0);
    edit_all(&w, lamp, &keys, &mut out, usize::MAX);
    same(&out, &full(&w, &keys), &keys);
    assert_eq!(block(&out, [11, 10, 10]), 0);
}

#[test]
fn breaking_one_of_two_lamps_keeps_the_light_of_the_other() {
    let keys = chunks(SMALL);
    let mut w = World::new(SMALL, 4);
    let (a, b) = ([10, 10, 10], [14, 10, 10]);
    w.set(a, LAMP);
    w.set(b, LAMP);
    let mut out = full(&w, &keys);

    w.set(a, 0);
    edit_all(&w, a, &keys, &mut out, usize::MAX);
    same(&out, &full(&w, &keys), &keys);
    assert_eq!(block(&out, b), 15, "the other lamp still shines");
    assert_eq!(block(&out, [12, 10, 10]), 13);
}

#[test]
fn a_lamp_placed_and_broken_in_a_shaft_by_a_resumed_fill_matches_a_full_pass() {
    let keys = chunks(SMALL);
    let mut w = shaft_world(false);
    let lamp = [45, 30, 50];
    let mut out = full(&w, &keys);
    w.set(lamp, SOLID_LAMP);
    edit_all(&w, lamp, &keys, &mut out, 8);
    same(&out, &full(&w, &keys), &keys);
    w.set(lamp, 0);
    edit_all(&w, lamp, &keys, &mut out, 8);
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn a_pending_fill_refuses_another_cell() {
    let keys = chunks(SMALL);
    let mut w = World::new(SMALL, 4);
    w.set([10, 10, 10], LAMP);
    let mut out = full(&World::new(SMALL, 4), &keys);
    let mut budget = Budget::new(0);
    edit(&w, &solid, &emit, [10, 10, 10], &keys, &mut out, &mut budget);
    assert!(budget.is_pending());
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        edit(&w, &solid, &emit, [11, 10, 10], &keys, &mut out, &mut budget);
    }));
    assert!(refused.is_err(), "a second cell must not start while one is pending");
}

#[test]
fn a_cell_outside_the_listed_chunks_changes_nothing() {
    let keys = vec![ChunkKey([0, 0, 0])];
    let mut w = World::new(SMALL, 4);
    w.set([40, 10, 10], STONE);
    let mut out = full(&World::new(SMALL, 4), &keys);
    let before = out.clone();
    let mut budget = Budget::new(usize::MAX);
    let relit = edit(&w, &solid, &emit, [40, 10, 10], &keys, &mut out, &mut budget);
    assert!(relit.is_empty());
    assert!(!budget.is_pending());
    same(&out, &before, &keys);
}

#[test]
fn random_edits_match_a_full_pass() {
    let b = Bounds { lo: [0; 3], hi: [64, 32, 64] };
    let keys = chunks(b);
    let mut w = World::new(b, 4);
    // a roof with a hole in one cell in five, so there are caves and shafts
    for x in 0..64 {
        for z in 0..64 {
            if (x * 7 + z * 3) % 5 != 0 {
                w.set([x, 20, z], STONE);
            }
        }
    }
    let mut out = full(&w, &keys);
    let mut seed: u64 = 0x5eed;
    let mut next = move |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let ids = [0, STONE, LAMP, SOLID_LAMP, GLASS];
    let mut edits = 0;
    for step in 0..120 {
        let c = [next(64) as i32, next(32) as i32, next(64) as i32];
        let id = ids[next(ids.len() as u64) as usize];
        if w.get(c) == id {
            continue;
        }
        w.set(c, id);
        edits += 1;
        // half the edits run in one call, half a few cells at a time
        let cells = if step % 2 == 0 { usize::MAX } else { 8 };
        edit_all(&w, c, &keys, &mut out, cells);
        same(&out, &full(&w, &keys), &keys);
    }
    assert!(edits > 60);
}
