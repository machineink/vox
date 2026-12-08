use super::*;

const STONE: u16 = 1;
const LAMP: u16 = 2;

fn solid(id: u16) -> bool {
    id == STONE
}

fn emit(id: u16) -> u8 {
    if id == LAMP { 15 } else { 0 }
}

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

fn same(out: &LightMap, want: &LightMap, keys: &[ChunkKey]) {
    for &k in keys {
        assert_eq!(out.get(k), want.get(k), "chunk {k:?}");
    }
}

/// The sky scan crosses an absent chunk in one budget cell, but never the chunk it is relighting:
/// a listed chunk with no blocks is open sky and must end at 15, as a full pass leaves it, not
/// dark from its `uniform(0, 0)` entry. The reviewer of bead vox-lo1.28 caught this.
#[test]
fn relighting_a_chunk_that_is_not_in_the_world_still_lights_it_open() {
    let b = Bounds { lo: [0, 0, 0], hi: [CHUNK, 3 * CHUNK, CHUNK] };
    let w = World::new(b, 4); // no blocks at all: every chunk is absent, and the sky is open
    let empty = ChunkKey([0, 1, 0]);
    let mut out = LightMap::default();
    let mut q = LightQueue::default();
    q.push_chunk(empty);
    drain(&mut q, &w, &[empty], &mut out);
    assert_eq!(sky(&out, [1, CHUNK + 1, 1]), 15, "an absent chunk under open sky is open, not dark");
    same(&out, &full(&w, &[empty]), &[empty]);
}

/// What the skip is for: a column under 8,704 blocks of empty air (a planet tile's bounds) must
/// cost of the order of hundreds of budget cells, not the 8.9 million the old scan spent, which
/// is why the whole-world pass never finished.
#[test]
fn a_tall_empty_column_costs_hundreds_of_cells_not_millions() {
    let b = Bounds { lo: [0, 0, 0], hi: [CHUNK, 8704, CHUNK] };
    let mut w = World::new(b, 4);
    // a whole floor, so the cells under it are shadowed rather than lit from the side
    for x in 0..CHUNK {
        for z in 0..CHUNK {
            w.set([x, 1, z], STONE);
        }
    }
    let k = ChunkKey([0, 0, 0]);
    let mut out = LightMap::default();
    let mut q = LightQueue::default();
    q.push_chunk(k);
    let spent: usize = drain(&mut q, &w, &[k], &mut out).iter().sum();
    // one chunk is 32x32 cells of column: 1,024 columns, each crossing 271 absent chunks at one
    // cell apiece and walking only its own 32 levels. The old scan walked all 8,704.
    let old = CHUNK as usize * CHUNK as usize * 8704;
    assert!(spent < old / 20, "spent {spent} cells, the old scan would spend {old}");
    assert_eq!(sky(&out, [16, 0, 16]), 0, "under the floor is dark");
    assert_eq!(sky(&out, [16, 2, 16]), 15, "over it is open sky through 8,700 blocks of air");
}

fn sky(out: &LightMap, c: Cell) -> u8 {
    out.get(ChunkKey::of(c)).expect("a listed chunk").get(index(c) as u16).0
}

/// A world of stone floor at y 0 over the whole footprint of `b`.
fn floor_world(b: Bounds) -> World {
    let mut w = World::new(b, 4);
    for x in b.lo[0]..b.hi[0] {
        for z in b.lo[2]..b.hi[2] {
            w.set([x, 0, z], STONE);
        }
    }
    w
}

/// Steps the queue until it is empty, and returns the cells each call spent.
fn drain(q: &mut LightQueue, w: &World, keys: &[ChunkKey], out: &mut LightMap) -> Vec<usize> {
    let mut spent = Vec::new();
    while !q.is_empty() {
        q.step(w, &solid, &emit, keys, out);
        spent.push(LIGHT_CELLS_PER_TICK - q.budget.left());
        assert!(spent.len() < 1_000_000, "a queue that never empties");
    }
    spent
}

#[test]
fn an_empty_queue_costs_nothing() {
    let b = Bounds { lo: [0; 3], hi: [64; 3] };
    let keys = chunks(b);
    let w = floor_world(b);
    let mut out = LightMap::default();
    let mut q = LightQueue::default();
    let relit = q.step(&w, &solid, &emit, &keys, &mut out);
    assert!(relit.is_empty());
    assert!(out.is_empty(), "no chunk is touched");
    assert_eq!(q.budget.left(), 0, "no allowance is handed out");
    assert!(q.is_empty());
}

#[test]
fn a_few_placements_finish_inside_one_tick() {
    let b = Bounds { lo: [0; 3], hi: [64; 3] };
    let keys = chunks(b);
    let mut w = floor_world(b);
    let mut out = full(&w, &keys);
    let mut q = LightQueue::default();
    for c in [[10, 40, 10], [50, 40, 50]] {
        w.set(c, STONE);
        q.push_edit(c);
    }
    q.step(&w, &solid, &emit, &keys, &mut out);
    assert!(q.is_empty(), "two placements are a small job");
    assert!(LIGHT_CELLS_PER_TICK - q.budget.left() < LIGHT_CELLS_PER_TICK);
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn placements_pushed_in_one_go_spend_at_most_the_cap() {
    let b = Bounds { lo: [0; 3], hi: [64; 3] };
    let keys = chunks(b);
    let mut w = floor_world(b);
    let mut out = full(&w, &keys);
    let mut q = LightQueue::default();
    // 256 stones under open sky: each cuts the light down to the floor under it
    for x in 0..64 {
        for z in 0..4 {
            let c = [x, 40, z];
            w.set(c, STONE);
            q.push_edit(c);
        }
    }
    q.step(&w, &solid, &emit, &keys, &mut out);
    assert_eq!(q.budget.left(), 0, "a queue this long uses the whole allowance");
    assert!(!q.is_empty(), "and leaves the rest for later ticks");
    let spent = drain(&mut q, &w, &keys, &mut out);
    assert!(spent.iter().all(|&s| s <= LIGHT_CELLS_PER_TICK), "{spent:?}");
    assert!(spent.len() > 1);
    same(&out, &full(&w, &keys), &keys);
}

/// A roof of stone at y 230 over a 64 x 64 footprint, with one hole at (32, 230, 32): a daylight
/// shaft 230 blocks deep, to the floor.
fn shaft_world() -> (World, Bounds) {
    let b = Bounds { lo: [0; 3], hi: [64, 256, 64] };
    let mut w = floor_world(b);
    for x in 0..64 {
        for z in 0..64 {
            if (x, z) != (32, 32) {
                w.set([x, 230, z], STONE);
            }
        }
    }
    (w, b)
}

#[test]
fn a_tall_shaft_converges_over_several_ticks_to_a_full_pass() {
    let (mut w, b) = shaft_world();
    let keys = chunks(b);
    let mut out = full(&w, &keys);
    assert_eq!(sky(&out, [32, 100, 32]), 15, "the shaft before the cut");
    let mut q = LightQueue::default();
    // the block at the top of the shaft: the sky walk goes all the way down
    w.set([32, 230, 32], STONE);
    q.push_edit([32, 230, 32]);
    let spent = drain(&mut q, &w, &keys, &mut out);
    assert!(spent.len() > 1, "it takes several ticks, got {}", spent.len());
    assert!(spent.iter().all(|&s| s <= LIGHT_CELLS_PER_TICK), "{spent:?}");
    assert_eq!(sky(&out, [32, 100, 32]), 0, "the shaft under the cut is dark");
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn a_pending_edit_keeps_the_chunks_it_began_with() {
    let (mut w, b) = shaft_world();
    let keys = chunks(b);
    let mut out = full(&w, &keys);
    let mut q = LightQueue::default();
    w.set([32, 230, 32], STONE);
    q.push_edit([32, 230, 32]);
    q.step(&w, &solid, &emit, &keys, &mut out);
    assert!(q.budget.is_pending(), "the fill is still going after one tick");
    // a chunk leaves the list while the fill is pending: it must finish with the list it began with
    drain(&mut q, &w, &keys[..10], &mut out);
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn past_the_cap_an_edit_is_dropped_for_a_whole_relight_of_its_chunk() {
    // one chunk, so the whole relight of it is the whole world
    let b = Bounds { lo: [0; 3], hi: [CHUNK; 3] };
    let keys = chunks(b);
    let mut w = floor_world(b);
    let mut out = full(&w, &keys);
    let mut q = LightQueue::default();
    let n = LIGHT_QUEUE_MOST + 50;
    for i in 0..n {
        // distinct cells, inside the chunk, above the floor
        let c = [(i % 32) as i32, 1 + ((i / 32) % 30) as i32, (i / 960) as i32];
        w.set(c, STONE);
        q.push_edit(c);
        assert!(q.edits.len() <= LIGHT_QUEUE_MOST, "the queue grew past its cap");
    }
    assert_eq!(q.edits.len(), LIGHT_QUEUE_MOST);
    assert!(q.whole.contains(&ChunkKey([0, 0, 0])), "the dropped edits' chunk is relit whole");
    let spent = drain(&mut q, &w, &keys, &mut out);
    assert!(spent.iter().all(|&s| s <= LIGHT_CELLS_PER_TICK));
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn an_edit_goes_ahead_of_a_backlog_in_another_column() {
    // nine chunks along x, two deep and two across: 36 chunks of floor
    let b = Bounds { lo: [0; 3], hi: [CHUNK * 9, 64, 64] };
    let keys = chunks(b);
    let mut w = floor_world(b);
    let mut out = full(&w, &keys);
    let mut q = LightQueue::default();
    let at = [10, 40, 10];
    // the backlog: every chunk at least two chunks away in x, so no light from the edit reaches it
    for k in keys.iter().filter(|k| k.0[0] >= 2) {
        q.push_chunk(*k);
    }
    w.set(at, STONE);
    q.push_edit(at);
    let relit = q.step(&w, &solid, &emit, &keys, &mut out);
    assert!(relit.edited().any(|k| k == ChunkKey::of(at)), "the edit is relit in the first call, ahead of the backlog");
    assert!(!q.has_edit(), "the edit is done");
    assert!(!q.is_empty(), "the backlog is still queued");
    drain(&mut q, &w, &keys, &mut out);
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn an_edit_waits_for_a_whole_relight_beside_it() {
    let b = Bounds { lo: [0; 3], hi: [CHUNK * 9, 64, 64] };
    let keys = chunks(b);
    let mut w = floor_world(b);
    let mut out = full(&w, &keys);
    let mut q = LightQueue::default();
    let at = [10, 40, 10];
    // the backlog holds the edit's own column and the chunks beside it in x: the edit must wait
    for k in keys.iter().filter(|k| k.0[0] <= 1) {
        q.push_chunk(*k);
    }
    w.set(at, STONE);
    q.push_edit(at);
    let relit = q.step(&w, &solid, &emit, &keys, &mut out);
    assert!(!relit.edited().any(|k| k == ChunkKey::of(at)), "the whole relight beside it goes first");
    assert!(q.has_edit(), "the edit is still waiting");
    drain(&mut q, &w, &keys, &mut out);
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn a_long_chunk_list_is_paid_for_one_chunk_at_a_time() {
    let b = Bounds { lo: [0; 3], hi: [64; 3] };
    let orig = chunks(b);
    let mut keys = orig.clone();
    // ten thousand more listed chunks, far off the world: each is an entry a fill has to make
    keys.extend((0..10_000).map(|i| ChunkKey([1_000 + i, 0, 0])));
    let w = floor_world(b);
    let mut out = full(&w, &orig);
    let before = out.len();
    let mut q = LightQueue::default();
    // edits to a stone cell that changes nothing: each one's work is the list
    for _ in 0..100 {
        q.push_edit([10, 0, 10]);
    }
    q.step(&w, &solid, &emit, &keys, &mut out);
    // the entries made are the work this call did, counted in the map and not in the budget
    let made = out.len() - before;
    assert!(made <= LIGHT_CELLS_PER_TICK, "one call made {made} chunk entries");
    assert!(q.edits.len() >= 99, "the first edit alone does not finish in one call");
    drain(&mut q, &w, &keys, &mut out);
    same(&out, &full(&w, &orig), &orig);
}

#[test]
fn a_whole_relight_reads_the_light_beside_it_across_a_seam() {
    // two chunks side by side in x. A roof over the first lets the second one's sky, and a lamp in
    // the first, cross the seam, so the first chunk's border cells must take it from the second
    let b = Bounds { lo: [0; 3], hi: [2 * CHUNK, CHUNK, CHUNK] };
    let keys = chunks(b);
    let mut w = floor_world(b);
    for x in 0..CHUNK {
        for z in 0..CHUNK {
            w.set([x, 20, z], STONE);
        }
    }
    w.set([CHUNK + 5, 10, 5], LAMP);
    let want = full(&w, &keys);
    let first = ChunkKey([0, 0, 0]);
    let mut out = full(&w, &keys);
    // the first chunk's light is lost, and a whole relight of it brings it back
    out.insert(first, ChunkLight::uniform(0, 0));
    assert_ne!(out.get(first), want.get(first), "the wiped chunk differs before the relight");
    let mut q = LightQueue::default();
    q.push_chunk(first);
    drain(&mut q, &w, &keys, &mut out);
    same(&out, &want, &keys);
}

#[test]
fn a_whole_chunk_relight_matches_the_passes_on_one_chunk() {
    let b = Bounds { lo: [0; 3], hi: [CHUNK; 3] };
    let keys = chunks(b);
    let mut w = floor_world(b);
    for x in 0..CHUNK {
        w.set([x, 12, 16], STONE);
    }
    for i in 0..40 {
        w.set([i % 32, 2 + (i * 7) % 28, (i * 5) % 32], if i % 3 == 0 { LAMP } else { STONE });
    }
    let mut out = LightMap::default();
    let mut q = LightQueue::default();
    q.push_chunk(ChunkKey([0, 0, 0]));
    drain(&mut q, &w, &keys, &mut out);
    same(&out, &full(&w, &keys), &keys);
}

#[test]
fn tall_bounds_with_many_empty_chunks_costs_per_chunk_not_per_level() {
    // A world with tall bounds (like a planet tile, 8704 blocks) where only one
    // floor chunk exists. Without the optimization that skips empty chunks,
    // the Columns phase alone would cost 1024 columns * 8704 levels = 8.9M cells.
    // With the optimization, it should cost 1024 * (1 skip for chunk above +
    // 32 cells for the floor chunk + 271 skips for chunks below) = ~312k cells,
    // plus overhead from Seed and Spread phases, for a total under 500k cells.
    let tall_bounds = Bounds { lo: [0, -8704, 0], hi: [64, 64, 64] };
    let w = floor_world(tall_bounds);
    // All chunks except the floor chunk (y=0) are absent from the world.

    // List only the chunks at the floor (y=0).
    let keys = vec![ChunkKey([0, 0, 0]), ChunkKey([1, 0, 0])];

    let mut out = LightMap::default();
    // First, light the floor with a full pass to establish the baseline.
    sky_pass(&w, &solid, &keys, &mut out);
    block_pass(&w, &emit, &solid, &keys, &mut out);

    // Now, test the queue-based relight of the floor chunk.
    // With the optimization, this should complete in a few ticks (~500k cells max).
    // Without it, the Columns phase alone would take 8.9M cells (over 2000 ticks).
    let mut q = LightQueue::default();
    q.push_chunk(ChunkKey([0, 0, 0]));

    let spent_before = drain(&mut q, &w, &keys, &mut out);
    // The total should be dominated by the Columns phase skip optimization.
    // A generous limit based on the expected Columns (312k) + Seed/Spread overhead.
    let total_spent: usize = spent_before.iter().sum();
    assert!(
        total_spent < 500_000,
        "tall bounds relight costs per-chunk not per-level; spent {} cells",
        total_spent
    );
}
