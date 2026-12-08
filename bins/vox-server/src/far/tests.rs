use super::*;
use vox_core::wire::MAX_VIEW_RADIUS;
use vox_core::world::World;

const BOUNDS: Bounds = Bounds { lo: [-4096, -64, -4096], hi: [4096, 192, 4096] };
const LIMITS: Limits = Limits { radius: 16, rings: 8 };

fn ys() -> RangeInclusive<i32> {
    -2..=5
}

fn view(c: [i32; 3], radius: u16, rings: u8) -> View {
    View { centre: ChunkKey(c), radius, rings, budget_kbps: 0 }
}

/// Ground: a layer of blocks at y = 0, across the chunk.
fn flat_chunk(k: ChunkKey) -> Chunk {
    let mut c = Chunk::default();
    let o = k.origin();
    for x in 0..CHUNK {
        for z in 0..CHUNK {
            c.set([o[0] + x, 0, o[2] + z], 1);
        }
    }
    c
}

/// Blocks of three kinds at random: a chunk that encodes big (about 9 KB at depth 9).
fn noisy_chunk(k: ChunkKey, seed: u32) -> Chunk {
    let mut c = Chunk::default();
    let o = k.origin();
    let mut s = seed.wrapping_mul(0x9E37_79B9) | 1;
    for x in 0..CHUNK {
        for y in 0..CHUNK {
            for z in 0..CHUNK {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                c.set([o[0] + x, o[1] + y, o[2] + z], (s % 3) as u16 + 1);
            }
        }
    }
    c
}

/// Flat ground in chunks x and z 0..4 (tile [0,0,0]), and one chunk in tile [2,0,0].
fn flat_world() -> World {
    let mut w = World::new(BOUNDS, 4);
    for cx in 0..4 {
        for cz in 0..4 {
            let k = ChunkKey([cx, 0, cz]);
            w.put_chunk(k, flat_chunk(k));
        }
    }
    let far = ChunkKey([64, 0, 0]);
    w.put_chunk(far, flat_chunk(far));
    w
}

fn build(field: &mut FarField, w: &World, key: TileKey, tick: u64) {
    field.ensure(key, |k| w.chunk(k), ys(), &Classes::all_solid(), tick);
}

#[test]
fn a_tile_built_off_the_thread_is_held_unless_an_edit_landed_in_it() {
    let w = flat_world();
    let classes = Classes::all_solid();
    let built = |k: TileKey| Tile::build(k, |c| w.chunk(c), ys(), &classes);
    let mut field = FarField::default();
    let i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);

    // a tile being built is not picked again, and is not held until it comes back
    field.begin_build([0, 0, 0]);
    assert_ne!(pick_build(&[&i], &field, 0, 0.0), Some([0, 0, 0]));
    field.insert_built([0, 0, 0], built([0, 0, 0]), 1);
    assert!(field.holds([0, 0, 0]) && !field.is_pending([0, 0, 0]));

    // an edit that lands while tile [2, 0, 0] is built is not in its chunks: the result is dropped,
    // and the tile is wanted again
    field.begin_build([2, 0, 0]);
    field.edit([2048, 0, 0], |_| 1, &classes, 0.0);
    field.insert_built([2, 0, 0], built([2, 0, 0]), 1);
    assert!(!field.holds([2, 0, 0]));
    assert!(pick_build(&[&i], &field, 0, 0.0).is_some());

    // the build begun after the edit is kept
    field.begin_build([2, 0, 0]);
    field.insert_built([2, 0, 0], built([2, 0, 0]), 1);
    assert!(field.holds([2, 0, 0]));
}

#[test]
fn a_remote_tile_is_held_as_its_encodings_and_never_edited() {
    let w = flat_world();
    let classes = Classes::all_solid();
    let tile = Tile::build([0, 0, 0], |c| w.chunk(c), ys(), &classes);
    let enc = encode_tile(&tile);
    assert_eq!(enc.depths.len(), usize::from(MAX_DEPTH));
    assert!(!enc.empty);
    let mut field = FarField::default();
    field.insert_remote([0, 0, 0], enc.clone(), 1, 0.0, usize::MAX, &HashMap::new());
    assert!(field.holds([0, 0, 0]) && !field.is_empty_tile([0, 0, 0]));
    assert_eq!(field.remote_bytes, enc.total_bytes());
    for d in 1..=MAX_DEPTH {
        assert_eq!(field.bytes([0, 0, 0], d), Some(tile.encode(d)), "depth {d}");
    }
    // an edit to the held remote tile changes nothing: its tree is not kept
    let version = field.version([0, 0, 0]);
    field.edit([0, 0, 0], |_| 0, &classes, 0.0);
    assert_eq!(field.version([0, 0, 0]), version);
    assert_eq!(field.bytes([0, 0, 0], 9), Some(tile.encode(9)));
    // dropping it gives its bytes back
    field.clear();
    assert_eq!(field.remote_bytes, 0);
}

#[test]
fn an_edit_in_a_remote_tile_is_rebuilt_after_its_wait_and_served_meanwhile() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    let mut field = FarField::default();
    let old = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
    field.insert_remote(key, old.clone(), 1, 0.0, usize::MAX, &HashMap::new());
    let old_bytes = field.bytes(key, 9).unwrap();

    // a whole half-metre cell of block 2 on the ground, at t = 1 s, as in the tree tile's edit test
    let cell: Vec<Cell> = (4..6).flat_map(|x| (0..2).flat_map(move |y| (4..6).map(move |z| [x, y, z]))).collect();
    for c in &cell {
        w.set(*c, 2);
    }
    for c in &cell {
        field.edit(*c, |c| w.get(c), &classes, 1.0);
    }
    // built at 0 s, so the rebuild waits for 30 s from then, which is later than 3 s from the edit
    assert_eq!(field.tiles[&key].rebuild_after, Some(30.0));
    assert!(!field.wants_build(key, 29.9), "within 30 s of its build: wait");
    assert!(field.wants_build(key, 30.0), "then due");
    assert_eq!(field.bytes(key, 9), Some(old_bytes.clone()), "meanwhile the old bytes are served");
    assert_eq!(field.remote_bytes, old.total_bytes());

    // the build the world starts at 30 s, from the edited chunks, lands at 31 s
    field.begin_build(key);
    assert!(!field.wants_build(key, 30.0), "being built: not picked again");
    let new = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
    assert_ne!(old_bytes, new.depths[8], "premise: the edit changed the depth 9 bytes");
    let version = field.version(key);
    field.insert_remote(key, new.clone(), 2, 31.0, usize::MAX, &HashMap::new());
    assert_ne!(field.version(key), version, "a newer version");
    assert_eq!(field.bytes(key, 9), Some(new.depths[8].clone()), "the new bytes are held");
    assert_eq!(field.remote_bytes, new.total_bytes(), "the budget counts the new bytes, not the old");
    assert!(!field.wants_build(key, 1000.0), "held and not edited since: nothing due");
}

#[test]
fn an_edit_during_a_remote_rebuild_drops_its_result_and_waits_another_30_seconds() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    let mut field = FarField::default();
    let old = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
    field.insert_remote(key, old.clone(), 1, 0.0, usize::MAX, &HashMap::new());
    let old_bytes = field.bytes(key, 9).unwrap();
    // a build of the chunks as they are now, then an edit at 40 s lands while it is built
    field.begin_build(key);
    let early = encode_tile(&Tile::build(key, |c| w.chunk(c), ys(), &classes));
    w.set([4, 1, 4], 2);
    field.edit([4, 1, 4], |c| w.get(c), &classes, 40.0);
    assert!(field.is_pending(key), "the build is still in flight");
    // its result comes back at 41 s: it is dropped, the held bytes stay, and the tile waits 30 s more
    field.insert_remote(key, early, 2, 41.0, usize::MAX, &HashMap::new());
    assert_eq!(field.bytes(key, 9), Some(old_bytes));
    assert_eq!(field.remote_bytes, old.total_bytes());
    assert!(!field.wants_build(key, 70.9), "30 s after the dropped build: wait");
    assert!(field.wants_build(key, 71.0), "then due again");
}

#[test]
fn remote_tiles_stay_within_the_byte_budget_and_the_farthest_go_first() {
    let w = flat_world();
    let enc = encode_tile(&Tile::build([0, 0, 0], |c| w.chunk(c), ys(), &Classes::all_solid()));
    let size = enc.total_bytes();
    let budget = 2 * size;
    let dists: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([5, 0, 0], 5), ([9, 0, 0], 9)]);
    let mut field = FarField::default();
    field.insert_remote([9, 0, 0], enc.clone(), 1, 0.0, budget, &dists);
    field.insert_remote([5, 0, 0], enc.clone(), 1, 0.0, budget, &dists);
    assert_eq!(field.remote_bytes, budget);
    // the nearest one fits only if the farthest goes
    field.insert_remote([0, 0, 0], enc.clone(), 1, 0.0, budget, &dists);
    assert!(field.holds([0, 0, 0]) && field.holds([5, 0, 0]) && !field.holds([9, 0, 0]));
    assert_eq!(field.remote_bytes, budget);
    // a build with no room, with every held tile nearer than it, waits
    // (the one at 5 is nearer than 6, so it stays: one build's share does not fit)
    let wanted: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([5, 0, 0], 5), ([7, 0, 0], 6)]);
    let mut mates = vec![[8, 0, 0]];
    assert!(!field.make_room_remote(budget, [7, 0, 0], &mut mates, &wanted));
    assert!(field.holds([5, 0, 0]) && field.holds([0, 0, 0]));
    assert_eq!(field.remote_bytes, budget);
    // the size of a build is the largest made so far
    assert_eq!(field.largest_remote, size);
}

#[test]
fn rings_double_with_distance_and_depth_halves_with_each_ring() {
    let r = 256;
    assert_eq!(ring_level(0, r), 1);
    assert_eq!(ring_level(r - 1, r), 1);
    assert_eq!(ring_level(r + 1, r), 1, "just past the radius is still level 1");
    assert_eq!(ring_level(2 * r, r), 2);
    assert_eq!(ring_level(4 * r, r), 3);
    assert_eq!(ring_level(8 * r, r), 4);
    assert_eq!(ring_level(i64::MAX, r), MAX_LEVEL, "saturates, never overflows");
    assert_eq!(depth_for_level(1), 9);
    assert_eq!(depth_for_level(2), 8);
    assert_eq!(depth_for_level(4), 6);
    assert_eq!(depth_for_level(9), 1);
    assert_eq!(depth_for_level(200), 1);
    assert_eq!(depth_for_level(0), 9);
}

#[test]
fn a_near_tile_is_depth_9_and_a_far_one_is_coarser() {
    let w = flat_world();
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    build(&mut field, &w, [2, 0, 0], 0);
    // radius 8 chunks (256 blocks), 4 rings: tile [2,0,0] is 2048 blocks off, level 4
    let mut i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);
    let due = i.due(0.0, &field);
    assert!(due.contains(&([0, 0, 0], 9)), "{due:?}");
    assert!(due.contains(&([2, 0, 0], 6)), "{due:?}");
    let sent = i.take_paced(100.0, 0.0, &mut field);
    assert!(sent.iter().any(|(k, d, _)| *k == [0, 0, 0] && *d == 9));
    assert!(sent.iter().any(|(k, d, _)| *k == [2, 0, 0] && *d == 6));
    for (k, d, bytes) in &sent {
        let t = Tile::decode(*k, bytes, 4).unwrap();
        assert_eq!(t.key(), *k, "depth {d}");
    }
}

#[test]
fn wanted_tiles_come_nearest_first() {
    let i = FarInterest::new(view([0, 0, 0], 8, 3), LIMITS, BOUNDS);
    // tiles are wanted by ground distance, so the tiles above and below the centre tile tie
    assert_eq!(i.wanted[0].dist, 0);
    assert!(i.wanted[..2].iter().all(|w| w.dist == 0 && w.key[0] == 0 && w.key[2] == 0));
    assert!(i.wanted.windows(2).all(|p| p[0].dist <= p[1].dist));
}

#[test]
fn an_edit_is_sent_at_a_newer_version_after_three_seconds() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    // one ring: the near tiles only
    let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    let first = i.take_paced(10.0, 0.0, &mut field);
    assert!(first.iter().any(|(k, d, _)| *k == [0, 0, 0] && *d == 9));
    let old_version = field.version([0, 0, 0]).unwrap();
    let old_bytes = field.bytes([0, 0, 0], 9).unwrap();

    // a whole half-metre cell of block 2 on the ground, at t = 1 s. One block alone would
    // not show: a leaf takes its commonest solid block (the far field's rule), so fill it.
    let cell: Vec<Cell> = (4..6).flat_map(|x| (0..2).flat_map(move |y| (4..6).map(move |z| [x, y, z]))).collect();
    for c in &cell {
        w.set(*c, 2);
    }
    for c in &cell {
        field.edit(*c, |c| w.get(c), &classes, 1.0);
    }
    assert_ne!(field.version([0, 0, 0]).unwrap(), old_version);
    assert_eq!(field.changed_at([0, 0, 0]), Some(1.0));
    assert!(!i.due(2.5, &field).contains(&([0, 0, 0], 9)), "1.5 s after the edit: wait");
    assert!(i.due(4.0, &field).contains(&([0, 0, 0], 9)), "3 s after the edit: due");

    let resent = i.take_paced(10.0, 4.0, &mut field);
    let (_, d, bytes) = resent.iter().find(|(k, _, _)| *k == [0, 0, 0]).expect("resent");
    assert_eq!(*d, 9);
    assert_ne!(bytes, &old_bytes, "the new block is in it");
    assert!(!i.due(5.0, &field).contains(&([0, 0, 0], 9)), "sent at the new version: not due");
}

#[test]
fn a_tile_too_big_for_one_frame_is_sent_at_a_depth_that_fits() {
    let mut w = World::new(BOUNDS, 4);
    // eight noisy chunks in tile [0,0,0]: about 75 KB at depth 9, about 9 KB at depth 8
    for cx in 0..8 {
        let k = ChunkKey([cx, 0, 0]);
        w.put_chunk(k, noisy_chunk(k, cx as u32 + 1));
    }
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    assert!(field.bytes([0, 0, 0], 9).unwrap().len() > MAX_MESSAGE, "premise: too big at depth 9");

    let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    let sent = i.take_paced(10.0, 0.0, &mut field);
    let (_, d, bytes) = sent.iter().find(|s| s.0 == [0, 0, 0]).expect("sent");
    assert_eq!(*d, 8);
    assert!(bytes.len() <= MAX_MESSAGE);
    assert_eq!(i.sent[&[0, 0, 0]], (9, field.version([0, 0, 0]).unwrap()), "recorded as the depth wanted");
    assert!(i.due(0.0, &field).iter().all(|(k, _)| *k != [0, 0, 0]), "sent: not due again");
}

#[test]
fn at_a_low_budget_one_tile_goes_per_second_of_budget() {
    let mut w = World::new(BOUNDS, 4);
    // two noisy chunks, in tiles [0,0,0] and [-1,0,0]: each about 9 KB at depth 9
    w.put_chunk(ChunkKey([0, 0, 0]), noisy_chunk(ChunkKey([0, 0, 0]), 7));
    w.put_chunk(ChunkKey([-1, 0, 0]), noisy_chunk(ChunkKey([-1, 0, 0]), 9));
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    build(&mut field, &w, [-1, 0, 0], 0);
    // 16 kbps is 2,000 bytes a second, and that is also the most saved up
    let mut i = FarInterest::new(View { budget_kbps: 16, ..view([0, 0, 0], 8, 1) }, LIMITS, BOUNDS);
    let a = i.take_paced(1.0, 0.0, &mut field);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].0, [0, 0, 0], "nearest first");
    assert!(i.take_paced(0.0, 0.0, &mut field).is_empty(), "in debt for the first");
    let b = i.take_paced(10.0, 0.0, &mut field);
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].0, [-1, 0, 0]);
}

#[test]
fn air_is_never_sent_but_is_not_due_again() {
    let w = flat_world();
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    // tile [1,0,0] has no chunks in it: air, 1024 blocks off, level 3 with 3 rings
    build(&mut field, &w, [1, 0, 0], 0);
    assert!(field.is_empty_tile([1, 0, 0]));
    let mut i = FarInterest::new(view([0, 0, 0], 8, 3), LIMITS, BOUNDS);
    let sent = i.take_paced(100.0, 0.0, &mut field);
    assert!(sent.iter().all(|(k, _, _)| *k != [1, 0, 0]), "air is not sent");
    assert!(!i.due(0.0, &field).contains(&([1, 0, 0], 7)), "but counts as sent");
}

#[test]
fn clear_forgets_every_tile() {
    let w = flat_world();
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    let before = field.version([0, 0, 0]).unwrap();
    field.clear();
    assert!(!field.holds([0, 0, 0]));
    assert!(field.bytes([0, 0, 0], 9).is_none());
    assert_eq!(field.version([0, 0, 0]), None);
    build(&mut field, &w, [0, 0, 0], 1);
    assert!(field.version([0, 0, 0]).unwrap() > before, "a rebuild is a newer version");
}

#[test]
fn past_256_held_tiles_the_least_recently_used_is_dropped() {
    let mut field = FarField::default();
    let classes = Classes::all_solid();
    for n in 0..MAX_HELD_TILES as i32 {
        field.ensure([n, 0, 0], |_| None, ys(), &classes, n as u64);
    }
    assert_eq!(field.tiles.len(), MAX_HELD_TILES);
    // use tile 0 again, so tile 1 is now the least recently used
    field.ensure([0, 0, 0], |_| None, ys(), &classes, 300);
    field.ensure([MAX_HELD_TILES as i32, 0, 0], |_| None, ys(), &classes, 301);
    assert_eq!(field.tiles.len(), MAX_HELD_TILES);
    assert!(field.holds([0, 0, 0]) && field.holds([MAX_HELD_TILES as i32, 0, 0]));
    assert!(!field.holds([1, 0, 0]), "the one used longest ago went");
}

#[test]
fn a_hostile_view_neither_panics_nor_grows_without_bound() {
    let hostile = View { centre: ChunkKey([i32::MAX; 3]), radius: u16::MAX, rings: 255, budget_kbps: u32::MAX };
    let limits = Limits { radius: u16::MAX, rings: u8::MAX };
    let field = FarField::default();
    // the world's own bounds, and a wide one whose tiles all lie within reach
    let wide = Bounds { lo: [-(1 << 30), -64, -(1 << 30)], hi: [1 << 30, 192, 1 << 30] };
    for bounds in [BOUNDS, wide] {
        let mut i = FarInterest::new(hostile, limits, bounds);
        assert!(i.view.radius <= MAX_VIEW_RADIUS && i.view.rings <= vox_core::wire::MAX_VIEW_RINGS);
        assert!(i.wanted.len() <= MAX_WANTED_TILES);
        assert!(i.due(0.0, &field).len() <= MAX_WANTED_TILES);
        assert!(i.take_paced(1.0, 0.0, &mut FarField::default()).is_empty());
    }
}

#[test]
fn a_view_that_only_changes_its_budget_changes_no_layout() {
    let mut i = FarInterest::new(view([0, 0, 0], 8, 2), LIMITS, BOUNDS);
    assert!(!i.set_view(View { budget_kbps: 500, ..view([0, 0, 0], 8, 2) }, LIMITS, BOUNDS));
    assert!(i.set_view(view([3, 0, 0], 8, 2), LIMITS, BOUNDS));
}

#[test]
fn a_tile_sent_far_behind_the_view_is_forgotten() {
    let w = flat_world();
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    assert_eq!(i.take_paced(10.0, 0.0, &mut field).len(), 1);
    // 3840 blocks off: past the 512-block span and two tiles more
    i.set_view(view([120, 0, 0], 8, 1), LIMITS, BOUNDS);
    assert!(!i.sent.contains_key(&[0, 0, 0]));
}

/// One tick of the world's far work with no chunks: touch what is held and wanted, then build
/// one tile, as `stream_far` does.
fn run_tick(field: &mut FarField, interests: &[&FarInterest]) {
    let tick = field.next_tick();
    for f in interests {
        f.touch_held(field, tick);
    }
    if let Some(key) = pick_build(interests, field, tick as usize, 0.0) {
        field.ensure(key, |_| None, ys(), &Classes::all_solid(), tick);
    }
}

#[test]
fn a_steady_set_past_the_cap_is_never_rebuilt() {
    // 300 tiles wanted, 150 by each of two players: more than MAX_HELD_TILES
    let mut a = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    let mut b = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    a.wanted = (0..150).map(|n| Want { key: [n, 0, 0], depth: 9, dist: n as i64 }).collect();
    b.wanted = (0..150).map(|n| Want { key: [n, 0, 1], depth: 9, dist: n as i64 }).collect();
    let interests = [&a, &b];
    let mut field = FarField::default();
    // the first pass: one build a tick, so 300 ticks
    for _ in 0..300 {
        run_tick(&mut field, &interests);
    }
    assert_eq!(field.builds, 300, "the first pass builds each wanted tile once");
    assert_eq!(field.tiles.len(), 300, "past the old cap, none of them was dropped");
    for _ in 0..20 {
        run_tick(&mut field, &interests);
    }
    assert_eq!(field.builds, 300, "the steady state builds nothing");
    assert_eq!(field.tiles.len(), 300);
}

#[test]
fn a_tile_used_in_this_tick_or_the_last_is_not_evicted() {
    let mut field = FarField::default();
    let classes = Classes::all_solid();
    for n in 0..MAX_HELD_TILES as i32 {
        field.ensure([n, 0, 0], |_| None, ys(), &classes, 10);
    }
    // all were used in tick 10, so the field grows past its cap rather than drop one
    field.ensure([1000, 0, 0], |_| None, ys(), &classes, 10);
    assert_eq!(field.tiles.len(), MAX_HELD_TILES + 1);
    // in tick 12 the tiles of tick 10 are stale, so one goes to make room
    field.ensure([1001, 0, 0], |_| None, ys(), &classes, 12);
    assert_eq!(field.tiles.len(), MAX_HELD_TILES + 1);
    assert!(field.holds([1001, 0, 0]));
}

#[test]
fn touch_marks_a_held_tile_only() {
    let mut field = FarField::default();
    assert!(!field.touch([0, 0, 0], 5), "not held: nothing to touch");
    field.ensure([0, 0, 0], |_| None, ys(), &Classes::all_solid(), 1);
    assert!(field.touch([0, 0, 0], 5));
    assert_eq!(field.tiles[&[0, 0, 0]].last_used, 5);
}

#[test]
fn a_failed_build_is_not_asked_for_again_for_a_minute() {
    let mut field = FarField::default();
    let mut i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);
    i.wanted = vec![
        Want { key: [0, 0, 0], depth: 9, dist: 0 },
        Want { key: [0, 1, 0], depth: 9, dist: 1 },
        Want { key: [5, 0, 0], depth: 9, dist: 5 },
    ];
    // the others in the column are made with it, and only those not held or backing off
    assert_eq!(column_mates(&[&i], &field, [0, 0, 0], 10.0), vec![[0, 1, 0]]);
    assert_eq!(pick_build(&[&i], &field, 0, 10.0), Some([0, 0, 0]));
    field.begin_build([0, 0, 0]);
    field.build_failed([0, 0, 0], 10.0);
    assert!(!field.is_pending([0, 0, 0]) && field.backed_off([0, 0, 0], 69.0));
    assert_ne!(pick_build(&[&i], &field, 0, 69.0), Some([0, 0, 0]));
    assert_eq!(pick_build(&[&i], &field, 0, 70.0), Some([0, 0, 0]));
}

#[test]
fn a_planet_world_holds_its_cap_and_drops_the_farthest_first() {
    let mut field = FarField::default();
    for k in [[0, 0, 0], [1, 0, 0], [9, 0, 0]] {
        field.insert_built(k, Tile::new(k), 1);
    }
    let dists: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([1, 0, 0], 1), ([9, 0, 0], 9), ([2, 0, 0], 2)]);
    // a tile at distance 2 with room for two: the one at 9 goes, then the one at 1 is nearer, so the
    // build waits and nothing else goes
    let mut mates = Vec::new();
    assert!(!field.make_room_under(2, [2, 0, 0], &mut mates, &dists));
    assert!(field.holds([0, 0, 0]) && field.holds([1, 0, 0]) && !field.holds([9, 0, 0]));
    // a nearer tile (distance 0) may take the place of the one at 1
    let nearer: HashMap<TileKey, i64> = HashMap::from([([0, 0, 0], 0), ([1, 0, 0], 1), ([3, 0, 0], 0)]);
    assert!(field.make_room_under(2, [3, 0, 0], &mut mates, &nearer));
    assert!(field.holds([0, 0, 0]) && !field.holds([1, 0, 0]));
    // mates that do not fit are taken off the end
    let mut mates = vec![[4, 0, 0], [5, 0, 0]];
    assert!(field.make_room_under(2, [3, 0, 0], &mut mates, &nearer));
    assert!(mates.is_empty());
}

#[test]
fn builds_at_once_follow_the_machine() {
    assert_eq!(builds_for(1, None), 2, "a small container keeps two");
    assert_eq!(builds_for(4, None), 2);
    assert_eq!(builds_for(16, None), 8);
    assert_eq!(builds_for(128, None), 8);
    assert_eq!(builds_for(16, Some(3)), 3, "the environment wins");
    assert_eq!(builds_for(16, Some(0)), 1);
}

#[test]
fn at_most_builds_at_once_run_in_the_process() {
    let held: Vec<BuildSlot> = (0..builds_at_once()).map(|_| BuildSlot::take().expect("a slot")).collect();
    assert!(BuildSlot::take().is_none(), "one more than the cap");
    drop(held);
    assert!(BuildSlot::take().is_some(), "given back when the builds end");
}

#[test]
fn the_build_goes_to_the_nearest_missing_tile_and_ties_rotate() {
    let mut a = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    let mut b = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    a.wanted = vec![Want { key: [0, 0, 0], depth: 9, dist: 0 }, Want { key: [5, 0, 0], depth: 9, dist: 5 }];
    b.wanted = vec![Want { key: [0, 0, 1], depth: 9, dist: 0 }, Want { key: [3, 0, 0], depth: 9, dist: 3 }];
    let mut field = FarField::default();
    assert_eq!(pick_build(&[&a, &b], &field, 0, 0.0), Some([0, 0, 0]), "a tie goes to the first from 0");
    assert_eq!(pick_build(&[&a, &b], &field, 1, 0.0), Some([0, 0, 1]), "and to the first from 1");
    field.ensure([0, 0, 0], |_| None, ys(), &Classes::all_solid(), 0);
    assert_eq!(pick_build(&[&a, &b], &field, 0, 0.0), Some([0, 0, 1]));
    field.ensure([0, 0, 1], |_| None, ys(), &Classes::all_solid(), 0);
    assert_eq!(pick_build(&[&a, &b], &field, 0, 0.0), Some([3, 0, 0]), "nearest across players");
    assert_eq!(pick_build(&[], &field, 0, 0.0), None);
}

#[test]
fn a_slow_build_skips_the_next_tick() {
    let mut field = FarField::default();
    assert!(field.may_build());
    field.note_build(SLOW_BUILD + Duration::from_millis(1));
    assert!(!field.may_build(), "the tick after a slow build builds nothing");
    assert!(field.may_build());
    field.note_build(Duration::from_millis(3));
    assert!(field.may_build());
}

#[test]
fn a_tile_an_edit_empties_is_sent_empty_once() {
    // a leaf is 2 blocks across and shows only when at least half its blocks are solid, so
    // fill a whole one (the cells 0..2 in each axis) and empty it again
    let leaf: Vec<Cell> = (0..2).flat_map(|x| (0..2).flat_map(move |y| (0..2).map(move |z| [x, y, z]))).collect();
    let mut w = World::new(BOUNDS, 4);
    let mut c = Chunk::default();
    for cell in &leaf {
        c.set(*cell, 1);
    }
    w.put_chunk(ChunkKey([0, 0, 0]), c);
    let classes = Classes::all_solid();
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    let mut i = FarInterest::new(view([0, 0, 0], 8, 1), LIMITS, BOUNDS);
    assert_eq!(i.take_paced(10.0, 0.0, &mut field).len(), 1, "the block is sent");
    for cell in &leaf {
        w.set(*cell, 0);
        field.edit(*cell, |c| w.get(c), &classes, 1.0);
    }
    assert!(field.is_empty_tile([0, 0, 0]), "premise: the edit emptied the tile");
    assert!(i.take_paced(10.0, 2.0, &mut field).is_empty(), "within the rebuild delay");
    let sent = i.take_paced(10.0, 4.0, &mut field);
    assert_eq!(sent.len(), 1, "the emptied tile is sent");
    assert_eq!(sent[0].0, [0, 0, 0]);
    assert!(Tile::decode([0, 0, 0], &sent[0].2, 4).unwrap().is_empty(), "as an empty tile");
    assert!(i.take_paced(10.0, 10.0, &mut field).is_empty(), "and not again");
}

#[test]
fn an_empty_tile_never_sent_is_not_sent_when_it_changes() {
    // a tile that was never sent (air) and is edited while empty: nothing goes out
    let mut w = World::new(BOUNDS, 4);
    w.put_chunk(ChunkKey([0, 0, 0]), flat_chunk(ChunkKey([0, 0, 0])));
    let classes = Classes::all_solid();
    let mut field = FarField::default();
    build(&mut field, &w, [0, 0, 0], 0);
    build(&mut field, &w, [1, 0, 0], 0);
    // four rings: tile [1,0,0] is 1024 blocks off, which is level 4
    let mut i = FarInterest::new(view([0, 0, 0], 8, 4), LIMITS, BOUNDS);
    assert!(i.wanted.iter().any(|w| w.key == [1, 0, 0]), "premise: the air tile is wanted");
    // the first take counts the air as sent
    let first = i.take_paced(100.0, 0.0, &mut field);
    assert!(first.iter().all(|(k, _, _)| *k != [1, 0, 0]));
    // an edit into the air tile (a held tile) makes it non-empty, then empty again, later
    w.set([1024, 0, 0], 1);
    field.edit([1024, 0, 0], |c| w.get(c), &classes, 1.0);
    w.set([1024, 0, 0], 0);
    field.edit([1024, 0, 0], |c| w.get(c), &classes, 1.0);
    assert!(field.is_empty_tile([1, 0, 0]), "premise: back to air");
    assert!(i.take_paced(100.0, 10.0, &mut field).iter().all(|(k, _, _)| *k != [1, 0, 0]), "never sent, so not sent empty");
}

/// A shape variant counts as its base in a far tile (block-catalogue.md, section 7): a stair
/// in a cube of planks makes the same tile as planks, and a cube of panes is a cube of glass
/// (clear). The classes are the palette's, with its variants.
#[test]
fn a_variant_is_its_base_in_a_far_tile() {
    let blocks = include_str!("../../../../data/blocks.json");
    let names = vox_core::palette_names_with(blocks, include_str!("../../../../data/shapes.json")).unwrap();
    let classes = Classes::from_palette(&names, blocks).unwrap();
    let id = |n: &str| names.iter().position(|m| m == n).unwrap() as u16 + 1;
    let (planks, stairs, glass, pane) = (id("planks"), id("planks_stairs_n_bottom"), id("glass"), id("glass_pane"));
    // a 32 block cube of `block` at the tile's corner, with `one` in its middle
    let tile_of_cube = |block: u16, one: Option<u16>| {
        let mut w = World::new(BOUNDS, names.len() as u16);
        for x in 100..132 {
            for y in 0..32 {
                for z in 100..132 {
                    w.set([x, y, z], block);
                }
            }
        }
        if let Some(b) = one {
            w.set([115, 10, 115], b);
        }
        let mut field = FarField::default();
        field.ensure([0, 0, 0], |k| w.chunk(k), ys(), &classes, 1);
        field.tiles.remove(&[0, 0, 0]).unwrap().tile
    };
    let stair = tile_of_cube(planks, Some(stairs));
    assert_eq!(stair.lookup([115, 10, 115]), planks, "a stair reads as its planks");
    assert_eq!(stair.encode(9), tile_of_cube(planks, None).encode(9), "the same tile as planks");
    assert!(classes.is_clear(pane), "a pane stays clear");
    assert_eq!(tile_of_cube(pane, None).lookup([115, 10, 115]), glass, "a pane cube is glass in the far field");
    assert_eq!(tile_of_cube(pane, None).encode(9), tile_of_cube(glass, None).encode(9));
}

#[test]
fn far_mood_a_charred_top_block_is_sent_as_version_2_at_level_3() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
    let mut field = FarField::default();
    assert!(field.ensure(key, |k| w.chunk(k), ys(), &classes, 1), "built, not held");
    field.build_mood(key, &w, ys(), &classes);
    let bytes = field.bytes(key, 9).unwrap();
    assert_eq!(bytes[0], 2);
    let tile = Tile::decode(key, &bytes, 4).unwrap();
    assert_eq!(tile.mood().len(), 1);
    assert_eq!(tile.mood().get(0), 3, "char 200 is level 3");
}

#[test]
fn far_mood_a_block_built_over_the_char_leaves_the_layer_empty() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
    w.set([1, 1, 1], 1);
    let mut field = FarField::default();
    field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
    field.build_mood(key, &w, ys(), &classes);
    let bytes = field.bytes(key, 9).unwrap();
    assert_eq!(bytes[0], 1, "no layer: version 1");
    assert_eq!(bytes, Tile::build(key, |k| w.chunk(k), ys(), &classes).encode(9));
}

#[test]
fn far_mood_two_charred_columns_of_one_patch_give_the_largest_level() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    w.set_state([1, 0, 1], Kind::Char, 50).unwrap();
    w.set_state([2, 0, 2], Kind::Char, 100).unwrap();
    // a third patch, one patch east, with char 255
    w.set_state([9, 0, 1], Kind::Char, 255).unwrap();
    let mut field = FarField::default();
    field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
    field.build_mood(key, &w, ys(), &classes);
    let tile = Tile::decode(key, &field.bytes(key, 9).unwrap(), 4).unwrap();
    assert_eq!(tile.mood().get(0), 2, "the largest of 50 (level 1) and 100 (level 2)");
    assert_eq!(tile.mood().get(1), 3);
    assert_eq!(tile.mood().len(), 2);
}

#[test]
fn far_mood_a_tile_with_no_char_gives_the_bytes_it_gave_before() {
    let w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    let mut field = FarField::default();
    field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
    field.build_mood(key, &w, ys(), &classes);
    let plain = Tile::build(key, |k| w.chunk(k), ys(), &classes);
    for d in 1..=MAX_DEPTH {
        assert_eq!(field.bytes(key, d), Some(plain.encode(d)), "depth {d}");
    }
    assert_eq!(field.bytes(key, 9).unwrap()[0], 1);
}

#[test]
fn far_mood_a_char_set_in_a_held_tile_changes_its_version_and_bytes_and_clearing_restores_them() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    let mut field = FarField::default();
    field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
    field.build_mood(key, &w, ys(), &classes);
    let before = field.bytes(key, 9).unwrap();
    let v0 = field.version(key).unwrap();

    w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
    field.note_mood([1, 0, 1]);
    field.flush_mood(&w, ys(), &classes, 5.0);
    assert_ne!(field.version(key), Some(v0), "a changed layer is a new version");
    assert_eq!(field.changed_at(key), Some(5.0), "and is due to be sent");
    let charred = field.bytes(key, 9).unwrap();
    assert_ne!(charred, before);
    assert_eq!(charred[0], 2);

    w.set_state([1, 0, 1], Kind::Char, 0).unwrap();
    field.note_mood([1, 0, 1]);
    field.flush_mood(&w, ys(), &classes, 6.0);
    assert_eq!(field.bytes(key, 9).unwrap(), before, "no layer again: the version 1 bytes of before");
}

#[test]
fn far_mood_a_block_edit_that_removes_the_charred_block_drops_the_level() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
    let mut field = FarField::default();
    field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
    field.build_mood(key, &w, ys(), &classes);
    assert_eq!(field.bytes(key, 9).unwrap()[0], 2);
    let v0 = field.version(key).unwrap();

    // the ground under the char goes: the edit notes the patch itself (no `note_mood` here)
    w.set([1, 0, 1], 0);
    field.edit([1, 0, 1], |c| w.get(c), &classes, 2.0);
    field.flush_mood(&w, ys(), &classes, 2.0);
    assert_ne!(field.version(key), Some(v0));
    let tile = Tile::decode(key, &field.bytes(key, 9).unwrap(), 4).unwrap();
    assert!(tile.mood().is_empty(), "no solid top under the char: the level is gone");
}

#[test]
fn far_mood_a_note_for_a_tile_not_held_is_ignored_and_no_note_changes_nothing() {
    let mut w = flat_world();
    let classes = Classes::all_solid();
    let key = [0, 0, 0];
    let mut field = FarField::default();

    // a char in a tile that is not held: noting it keeps nothing
    w.set_state([2048, 0, 0], Kind::Char, 200).unwrap();
    field.note_mood([2048, 0, 0]);
    assert!(field.mood_dirty.is_empty(), "a tile not held is not noted");

    field.ensure(key, |k| w.chunk(k), ys(), &classes, 1);
    field.build_mood(key, &w, ys(), &classes);
    let v0 = field.version(key).unwrap();
    // a char set without a note is not seen by the flush
    w.set_state([1, 0, 1], Kind::Char, 200).unwrap();
    field.flush_mood(&w, ys(), &classes, 1.0);
    assert_eq!(field.version(key), Some(v0), "no note means no change");
    assert_eq!(field.changed_at(key), None);
}
