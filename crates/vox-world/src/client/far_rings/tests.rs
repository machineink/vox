//! Tests for the far rings (`super`): replanning, the queue, ring meshes and parts, mood, and the chunk handover.

use super::*;
use crate::blocks::{RING_DEPTH, mesh_cells, mesh_cells_with_tables, test_tables};

fn palette() -> Palette {
    Palette::load(&crate::files::base().join("data/blocks.json")).expect("data/blocks.json")
}

/// The material index and the atlas's rectangles, as `setup` builds them.
fn tables() -> (crate::materials::MaterialIndex, HashMap<String, [f32; 4]>) {
    let (_, mats, atlas) = test_tables();
    (mats, atlas.rects)
}

/// A grid with the given cells set (chunk-local coordinates, `0..32`), the rest air.
fn grid_with(cells: &[([usize; 3], u16)]) -> RingGrid {
    let mut g = RingGrid { cells: vec![0; GRID_SIDE * GRID_SIDE * GRID_SIDE], drawn: 0, mood: Vec::new(), chunks: Vec::new() };
    for &([x, y, z], id) in cells {
        g.cells[grid_index(x + 1, y + 1, z + 1)] = id;
        g.drawn += 1;
    }
    g
}

#[test]
fn a_chunk_mesh_shows_once_no_ring_stands_in_for_it() {
    // far field off: everything shows
    assert!(!chunk_hidden(false, true, true, false));
    // rings: hidden exactly while covered, inside the sphere or out
    assert!(chunk_hidden(true, true, true, true), "inside, the ring not yet made without it");
    assert!(!chunk_hidden(true, true, false, true), "inside and handed over");
    assert!(!chunk_hidden(true, true, false, false), "left the sphere, no ring draws it yet");
    assert!(chunk_hidden(true, true, true, false), "outside, the ring draws it");
    // the march: by the sphere, as before
    assert!(chunk_hidden(true, false, false, false));
    assert!(!chunk_hidden(true, false, true, true));
}

#[test]
fn covers_count_each_ring_and_drop_on_a_new_frame() {
    let mut st = FarState::default();
    let mut w = WorldClient::default();
    // the first frame: nothing to drop, and the covers made after it stay
    st.follow_frame(&w);
    let (a, b) = (RingKey { level: 1, at: [0, 0, 0] }, RingKey { level: 1, at: [1, 0, 0] });
    st.cover(a, vec![[0, 0, 0], [1, 0, 0]]);
    st.cover(b, vec![[1, 0, 0]]);
    st.apply_cover(&mut w);
    assert_eq!(w.ring_cover.get(&ChunkKey([1, 0, 0])), Some(&2));
    let v = w.ring_cover_version;
    // remade without a chunk: its count goes down, and the version moves
    st.cover(a, vec![[0, 0, 0]]);
    st.apply_cover(&mut w);
    assert_eq!(w.ring_cover.get(&ChunkKey([1, 0, 0])), Some(&1));
    assert_ne!(w.ring_cover_version, v);
    // nothing changed: the version stays
    let v = w.ring_cover_version;
    st.apply_cover(&mut w);
    assert_eq!(w.ring_cover_version, v);
    // an empty ring covers nothing; a despawn uncovers
    st.cover(b, Vec::new());
    st.apply_cover(&mut w);
    assert!(!w.ring_cover.contains_key(&ChunkKey([1, 0, 0])));
    // a crossing renames the chunks: every cover goes
    st.cover(a, vec![[0, 0, 0]]);
    st.apply_cover(&mut w);
    assert!(!w.ring_cover.is_empty());
    w.chunk_frame += 1;
    st.follow_frame(&w);
    st.apply_cover(&mut w);
    assert!(w.ring_cover.is_empty() && st.covers.is_empty());
}

fn inputs() -> PlanInputs {
    PlanInputs { chunk: [0, 0, 0], radius_chunks: 8, rings: 3, y: (-64, 256) }
}

#[test]
fn far_needs_replan_when_inputs_or_the_far_field_change() {
    let a = inputs();
    assert!(needs_replan(None, a, false), "the first plan");
    assert!(!needs_replan(Some(a), a, false), "nothing moved");
    assert!(needs_replan(Some(a), a, true), "a tile came or went");
    assert!(needs_replan(Some(a), PlanInputs { chunk: [1, 0, 0], ..a }, false), "camera in another chunk");
    assert!(needs_replan(Some(a), PlanInputs { radius_chunks: 9, ..a }, false));
    assert!(needs_replan(Some(a), PlanInputs { rings: 2, ..a }, false));
    assert!(needs_replan(Some(a), PlanInputs { y: (0, 256), ..a }, false));
}

#[test]
fn a_rebuild_of_the_blocks_clears_the_tables_and_the_rings() {
    let pal = Palette { size: 0.25, defs: vec![] };
    let mut st = FarState::default();
    let mut world = World::new();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    let mut commands = Commands::new(&mut queue, &world);
    st.follow_generation(0, &mut commands);
    st.tables.insert(1, Arc::new(MeshTables::for_rings(&pal, &HashMap::new(), &crate::materials::MaterialIndex::empty())));
    st.hashes.insert(ring(0), 7);
    st.plan.inputs = Some(inputs());
    st.follow_generation(0, &mut commands);
    assert!(st.tables.contains_key(&1) && st.hashes.contains_key(&ring(0)), "the same blocks: nothing is forgotten");
    st.follow_generation(1, &mut commands);
    assert!(st.tables.is_empty() && st.hashes.is_empty(), "rebuilt blocks: the tables and fingerprints go");
    assert!(st.plan.inputs.is_none(), "and the plan starts over, so every ring is queued again");
    assert_eq!(st.generation, Some(1));
    queue.apply(&mut world);
}

#[test]
fn far_changes_are_complete_within_the_log() {
    assert!(changes_complete(10, 10));
    assert!(changes_complete(10, 10 + LOG_REACH));
    assert!(!changes_complete(10, 11 + LOG_REACH), "one change was dropped from the log");
}

/// A level-1 ring chunk at x `x` (each 64 blocks; the tile is 1024 blocks, so x 16 is tile 1).
fn ring(x: i32) -> RingKey {
    RingKey { level: 1, at: [x, 0, 0] }
}

fn set(keys: &[RingKey]) -> BTreeSet<RingKey> {
    keys.iter().copied().collect()
}

#[test]
fn far_a_tile_arrival_mid_move_keeps_the_stale_rings_queued() {
    // A camera move made rings 1, 2 and 3 stale, and none is meshed yet. A tile arrives over
    // ring 2 and 3 before they are: the replan must still queue ring 1 too, not only the tile's.
    let a = inputs();
    let plan = [ring(0), ring(1), ring(16), ring(17)];
    let prev = ReplanState { inputs: Some(a), stale: set(&plan[1..]), known_empty: BTreeSet::new() };
    let got = next_queue(&prev, &a, &plan, &[[1, 0, 0]], |_| false, false, |k| k == ring(0));
    assert_eq!(got.queue, plan[1..].to_vec(), "every stale ring, nearest first");
    assert_eq!(got.stale, set(&plan[1..]));
    assert!(got.known_empty.is_empty());
}

#[test]
fn far_a_ring_that_left_the_plan_is_forgotten() {
    let a = inputs();
    let prev = ReplanState { inputs: Some(a), stale: set(&[ring(5)]), known_empty: set(&[ring(6)]) };
    let plan = [ring(0)];
    let got = next_queue(&prev, &a, &plan, &[], |_| false, false, |_| true);
    assert!(got.stale.is_empty(), "a stale ring out of the plan is dropped");
    assert!(got.known_empty.is_empty(), "a known-empty ring out of the plan is dropped");
    assert!(got.queue.is_empty());
}

#[test]
fn far_an_empty_ring_is_not_requeued() {
    let a = inputs();
    let plan = [ring(0), ring(1)];
    let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(0)]) };
    // ring 1 has no mesh and is not known empty: it is queued; ring 0 is not
    let got = next_queue(&prev, &a, &plan, &[], |_| false, false, |_| false);
    assert_eq!(got.queue, vec![ring(1)]);
    assert_eq!(got.known_empty, set(&[ring(0)]));
    // a tile changes elsewhere: still not requeued
    let got = next_queue(&prev, &a, &plan, &[[40, 0, 0]], |_| false, false, |_| false);
    assert_eq!(got.queue, vec![ring(1)]);
    // the camera moves to another chunk, but not over ring 0's boundary: still not requeued
    let moved = PlanInputs { chunk: [1, 0, 0], ..a };
    let got = next_queue(&prev, &moved, &plan, &[], |k| k == ring(1), false, |_| false);
    assert_eq!(got.queue, vec![ring(1)]);
    assert_eq!(got.known_empty, set(&[ring(0)]));
}

#[test]
fn far_a_dirty_empty_ring_is_requeued() {
    let a = inputs();
    let plan = [ring(0), ring(16)];
    let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&plan) };
    // a tile over ring 16 changed: that ring is queued again, ring 0 stays out
    let got = next_queue(&prev, &a, &plan, &[[1, 0, 0]], |_| false, false, |_| false);
    assert_eq!(got.queue, vec![ring(16)]);
    assert_eq!(got.stale, set(&[ring(16)]));
}

#[test]
fn far_a_chunk_crossing_marks_only_the_rings_on_a_boundary() {
    let a = inputs();
    let plan = [ring(0), ring(1), ring(2)];
    let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: BTreeSet::new() };
    let moved = PlanInputs { chunk: [1, 0, 0], ..a };
    let got = next_queue(&prev, &moved, &plan, &[], |k| k == ring(1), false, |_| true);
    assert_eq!(got.stale, set(&[ring(1)]));
    assert_eq!(got.queue, vec![ring(1)]);
    // a new ring (no mesh) is queued too, as is every ring the crossing touches
    let got = next_queue(&prev, &moved, &plan, &[], |k| k == ring(1), false, |k| k != ring(2));
    assert_eq!(got.queue, vec![ring(1), ring(2)]);
}

#[test]
fn far_a_radius_rings_or_y_change_marks_everything() {
    let a = inputs();
    let plan = [ring(0), ring(1), ring(2)];
    let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(2)]) };
    for now in [PlanInputs { radius_chunks: 9, ..a }, PlanInputs { rings: 2, ..a }, PlanInputs { y: (0, 256), ..a }] {
        let got = next_queue(&prev, &now, &plan, &[], |_| false, false, |_| true);
        assert_eq!(got.stale, set(&plan), "{now:?}");
        assert!(got.known_empty.is_empty(), "{now:?}");
        assert_eq!(got.queue, plan.to_vec(), "{now:?}");
    }
}

#[test]
fn far_a_lost_log_or_a_first_plan_marks_everything() {
    let a = inputs();
    let plan = [ring(0), ring(1)];
    let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(0)]) };
    let got = next_queue(&prev, &a, &plan, &[], |_| false, true, |_| true);
    assert_eq!(got.queue, plan.to_vec());
    assert!(got.known_empty.is_empty());
    let first = next_queue(&ReplanState::default(), &a, &plan, &[], |_| false, false, |_| false);
    assert_eq!(first.queue, plan.to_vec());
    assert_eq!(first.stale, set(&plan));
}

#[test]
fn far_ring_drop_sinks_each_coarser_level() {
    assert!((ring_drop(1) + 0.1).abs() < 1e-6, "level 1 is 0.1 m down");
    assert!((ring_drop(3) + 0.3).abs() < 1e-6, "level 3 is 0.3 m down");
    assert!((ring_drop(8) + 0.8).abs() < 1e-6, "level 8 is 0.8 m down");
    for level in 1..rings::MAX_LEVEL {
        assert!(ring_drop(level + 1) < ring_drop(level), "level {level}");
    }
    assert_eq!(ring_drop(0), ring_drop(1), "a level below 1 is clamped");
    assert_eq!(ring_drop(200), ring_drop(rings::MAX_LEVEL), "a level above the cap is clamped");
}

#[test]
fn far_a_camera_jump_replans_every_ring() {
    let a = inputs();
    let plan = [ring(0), ring(1)];
    let prev = ReplanState { inputs: Some(a), stale: BTreeSet::new(), known_empty: set(&[ring(0)]) };
    // a step of one chunk on every axis is not a jump: ring 0 stays out of the queue
    let step = PlanInputs { chunk: [1, 1, 1], ..a };
    let got = next_queue(&prev, &step, &plan, &[], |_| false, false, |_| true);
    assert!(got.queue.is_empty());
    assert_eq!(got.known_empty, set(&[ring(0)]));
    // a teleport of more than one chunk on one axis (here z) plans every ring again
    for jump in [[0, 0, -2], [0, 5, 0], [9, 0, 0]] {
        let far = PlanInputs { chunk: jump, ..a };
        let got = next_queue(&prev, &far, &plan, &[], |_| false, false, |_| true);
        assert_eq!(got.queue, plan.to_vec(), "{jump:?}");
        assert_eq!(got.stale, set(&plan), "{jump:?}");
        assert!(got.known_empty.is_empty(), "{jump:?}");
    }
}

#[test]
fn far_chunk_visible_is_inside_the_sphere() {
    let c = ChunkKey([0, 0, 0]);
    assert!(chunk_visible(c, c, 2), "the centre");
    assert!(chunk_visible(ChunkKey([2, 0, 0]), c, 2), "on the boundary: dist2 == r^2");
    assert!(chunk_visible(ChunkKey([-1, -1, 0]), c, 2), "inside, diagonal");
    assert!(!chunk_visible(ChunkKey([2, 1, 0]), c, 2), "just outside: dist2 5 > 4");
    assert!(!chunk_visible(ChunkKey([3, 0, 0]), c, 2), "outside");
    assert!(!chunk_visible(ChunkKey([i32::MIN, 0, 0]), ChunkKey([i32::MAX, 0, 0]), 2), "far apart, no overflow");
}

#[test]
fn far_a_mesh_fingerprint_follows_the_cells() {
    let a = grid_with(&[([1, 2, 3], 4)]);
    let b = grid_with(&[([1, 2, 3], 4)]);
    let c = grid_with(&[([1, 2, 4], 4)]);
    assert_eq!(cells_hash(&a), cells_hash(&b));
    assert_ne!(cells_hash(&a), cells_hash(&c));
}

#[test]
fn far_cells_for_maps_a_patch_to_its_ring_cells() {
    // a 2 × 2 patch of stone at chunk-local x, z in 0..2, drawn with a remapped id 7
    let key = RingKey { level: 2, at: [1, 0, -1] };
    let g = grid_with(&[([0, 0, 0], 3), ([1, 0, 0], 3), ([0, 0, 1], 3), ([1, 0, 1], 3)]);
    let mut got = cells_for(key, &g, |id| if id == 3 { 7 } else { id });
    got.sort_by_key(|(p, _)| (p.y, p.z, p.x));
    // the chunk's origin is key.at * 32 cells
    let base = IVec3::new(32, 0, -32);
    let want = vec![(base, 7), (base + IVec3::X, 7), (base + IVec3::Z, 7), (base + IVec3::X + IVec3::Z, 7)];
    assert_eq!(got, want);
}

#[test]
fn far_grid_block_is_air_outside_the_grid() {
    let key = RingKey { level: 1, at: [0, 0, 0] };
    let g = grid_with(&[([0, 0, 0], 3)]);
    assert_eq!(grid_block(&g, key, IVec3::ZERO, |id| id + 1), 4);
    assert_eq!(grid_block(&g, key, IVec3::new(1, 0, 0), |id| id + 1), 0);
    assert_eq!(grid_block(&g, key, IVec3::new(-2, 0, 0), |id| id + 1), 0, "outside the grid");
    assert_eq!(grid_block(&g, key, IVec3::new(40, 0, 0), |id| id + 1), 0, "outside the grid");
}

#[test]
fn far_scaled_palette_is_a_ring_cell_in_metres() {
    let pal = palette();
    assert_eq!(pal.size, 0.25, "data/blocks.json's block size");
    let scaled = scaled_palette(&pal, 2);
    assert_eq!(scaled.size, 1.0);
    assert_eq!(scaled.defs.len(), pal.defs.len());
}

#[test]
fn far_a_ring_stone_is_one_scaled_cell_in_metres() {
    let pal = palette();
    let scaled = scaled_palette(&pal, 2);
    let stone = pal.id("stone").unwrap();
    // one stone at ring cell (1, 0, 0) of a level-2 ring chunk at the origin
    let key = RingKey { level: 2, at: [0, 0, 0] };
    let g = grid_with(&[([1, 0, 0], stone)]);
    let cells = cells_for(key, &g, |id| id);
    assert_eq!(cells, vec![(IVec3::new(1, 0, 0), stone)]);
    let (mats, rects) = tables();
    let m = mesh_cells(cells, |p| grid_block(&g, key, p, |id| id), |_| 0, &scaled, &rects, &mats, true);
    assert_eq!(m.opaque.faces(), 6, "a lone block: six faces");
    let lo = m.opaque.pos.iter().fold([f32::MAX; 3], |a, p| [0, 1, 2].map(|i| a[i].min(p[i])));
    let hi = m.opaque.pos.iter().fold([f32::MIN; 3], |a, p| [0, 1, 2].map(|i| a[i].max(p[i])));
    // x from 1 × 0.25 × 4 = 1.0 m to 2.0 m; y from 0 to 1.0 m (the top)
    assert_eq!(lo, [1.0, 0.0, 0.0]);
    assert_eq!(hi, [2.0, 1.0, 1.0]);
}

#[test]
fn far_ring_water_is_flat_and_deep_with_no_flow() {
    // a level-2 ring of water: a full cell beside a level-3 one, on air, with no neighbours
    // to scan. Its water is 4 m deep at every vertex, no flow, and bits 1 (open top) and 2
    // (side) as its faces demand: no foot and no fall.
    let pal = palette();
    let scaled = scaled_palette(&pal, 2);
    let (mats, rects) = tables();
    let (full, low) = (pal.id("water_8").unwrap(), pal.id("water_3").unwrap());
    let cells: HashMap<IVec3, u16> = [(IVec3::ZERO, full), (IVec3::X, low)].into();
    let get = |p: IVec3| cells.get(&p).copied().unwrap_or(0);
    let list: Vec<(IVec3, u16)> = cells.iter().map(|(p, id)| (*p, *id)).collect();
    let ring = MeshTables::for_rings(&scaled, &rects, &mats);
    let w = mesh_cells_with_tables(list.clone(), get, |_| 0, &ring, true).water;
    assert!(w.faces() > 0, "the ring's water is drawn");
    for ((n, c), p) in w.nrm.iter().zip(&w.col).zip(&w.pos) {
        assert_eq!(c[0], RING_DEPTH, "depth at {p:?} is 4 m");
        assert_eq!((c[1], c[2]), (0.0, 0.0), "no flow at {p:?}");
        let want = if *n == [0.0, 1.0, 0.0] {
            1.0
        } else if *n == [0.0, -1.0, 0.0] {
            0.0
        } else {
            2.0
        };
        assert_eq!(c[3], want, "bits at {p:?} facing {n:?}");
    }
    // the same cells scanned (the chunks' tables) do have flow, so the ring's zero is the rule
    let scan = MeshTables::new(&scaled, &rects, &mats);
    let s = mesh_cells_with_tables(list, get, |_| 0, &scan, true).water;
    assert!(s.col.iter().any(|c| c[1] != 0.0 || c[2] != 0.0), "a scanned level step has flow");
}

#[test]
fn far_ring_parts_at_level_one_keep_every_mesh() {
    let all = ring_parts(1, true, true, true, true);
    assert_eq!(all, RingParts { opaque: true, glass: true, flame: true, water: true, single: false });
    let opaque = ring_parts(1, true, false, false, false);
    assert_eq!(opaque, RingParts { opaque: true, glass: false, flame: false, water: false, single: true });
    let water = ring_parts(1, false, false, false, true);
    assert_eq!(water, RingParts { opaque: false, glass: false, flame: false, water: true, single: true }, "water alone is the ring");
    let opaque_water = ring_parts(1, true, false, false, true);
    assert_eq!(opaque_water, RingParts { opaque: true, glass: false, flame: false, water: true, single: false }, "level 1 with water: not single");
    let glass = ring_parts(1, true, true, false, false);
    assert!(glass.glass && !glass.single, "glass at level 1 is a second part");
    let nothing = ring_parts(1, false, false, false, false);
    assert_eq!(nothing, RingParts { opaque: false, glass: false, flame: false, water: false, single: false }, "no parts: no single");
}

#[test]
fn far_ring_parts_from_level_two_drop_glass_and_flame_but_keep_water() {
    for level in 2..=rings::MAX_LEVEL {
        let all = ring_parts(level, true, true, true, true);
        assert_eq!(all, RingParts { opaque: true, glass: false, flame: false, water: true, single: false }, "level {level}");
        let opaque_water = ring_parts(level, true, false, false, true);
        assert_eq!(opaque_water, RingParts { opaque: true, glass: false, flame: false, water: true, single: false }, "level {level}");
        let water = ring_parts(level, false, false, false, true);
        assert_eq!(water, RingParts { opaque: false, glass: false, flame: false, water: true, single: true }, "level {level}: water alone is one entity");
        let opaque = ring_parts(level, true, false, false, false);
        assert_eq!(opaque, RingParts { opaque: true, glass: false, flame: false, water: false, single: true }, "level {level}");
        let glass_flame = ring_parts(level, false, true, true, false);
        assert_eq!(glass_flame, RingParts { opaque: false, glass: false, flame: false, water: false, single: false }, "level {level}");
    }
}

#[test]
fn far_mood_at_reads_the_level_of_a_charred_top_cell() {
    const STONE: u16 = 3;
    let key = RingKey { level: 1, at: [0, 0, 0] };
    for level in 1..=3u8 {
        // stone at (4, 0, 4) and (4, 1, 4), the column charred to `level`; stone at (5, 0, 4) beside it
        let mut g = grid_with(&[([4, 0, 4], STONE), ([4, 1, 4], STONE), ([5, 0, 4], STONE)]);
        g.mood = vec![0; 32 * 32];
        g.mood[4 * 32 + 4] = level;
        let at = |x: i32, y: i32, z: i32| mood_at(&g, key, IVec3::new(x, y, z));
        assert_eq!(at(4, 1, 4), level, "the top cell of the charred column, level {level}");
        assert_eq!(at(4, 0, 4), 0, "a cell with a solid cell above it stays clean");
        assert_eq!(at(5, 0, 4), 0, "a cell beside it, in a clean column");
        assert_eq!(at(4, 2, 4), 0, "air in the charred column");
        assert_eq!(at(-1, 1, 4), 0, "outside the chunk");
    }
}

#[test]
fn far_a_mood_change_alone_changes_the_mesh_fingerprint() {
    let mut a = grid_with(&[([1, 2, 3], 4)]);
    let mut b = grid_with(&[([1, 2, 3], 4)]);
    a.mood = vec![0; 32 * 32];
    b.mood = vec![0; 32 * 32];
    a.mood[5] = 1;
    b.mood[5] = 2;
    assert_eq!(a.cells, b.cells);
    assert_ne!(cells_hash(&a), cells_hash(&b));
}

/// Every face of a ring is lit as under open sky, charred or not: at light 0 the shader draws it black.
#[test]
fn far_ring_faces_are_under_open_sky() {
    let (mats, rects) = tables();
    let pal = palette();
    let stone = pal.id("stone").expect("stone");
    let key = RingKey { level: 1, at: [0, 0, 0] };
    let mut grid = grid_with(&[([3, 3, 3], stone), ([9, 3, 3], stone)]);
    grid.mood = vec![0; (SIDE * SIDE) as usize];
    grid.mood[(3 * SIDE + 9) as usize] = 7;
    let cells = cells_for(key, &grid, |id| id);
    let get = |p: IVec3| grid_block(&grid, key, p, |id| id);
    let made = mesh_cells(cells, get, |p| mood_and_light(&grid, key, p), &pal, &rects, &mats, true).opaque;
    assert_eq!(made.faces(), 12);
    assert!(made.light.iter().all(|&l| l == 0xF0), "{:?}", made.light);
    // the char is still read: only the charred stone's top differs from the clean one's
    let tops: std::collections::BTreeSet<u8> = made.nrm.iter().zip(&made.mood).filter(|(n, _)| n[1] > 0.5).map(|(_, &m)| m).collect();
    assert_eq!(tops.len(), 2, "{tops:?}");
}

#[test]
fn far_two_stones_of_different_mood_draw_two_top_faces() {
    const STONE: u16 = 3;
    let pal = palette();
    let scaled = scaled_palette(&pal, 2);
    let key = RingKey { level: 2, at: [0, 0, 0] };
    let (mats, rects) = tables();
    // the top faces of two neighbouring stones on a floor: one merged face when their moods agree
    let top_faces = |a: u8, b: u8| {
        let mut g = grid_with(&[([0, 0, 0], STONE), ([1, 0, 0], STONE)]);
        g.mood = vec![0; 32 * 32];
        g.mood[0] = a;
        g.mood[1] = b;
        let cells = cells_for(key, &g, |id| id);
        let m = mesh_cells(cells, |p| grid_block(&g, key, p, |id| id), |p| u16::from(mood_at(&g, key, p)), &scaled, &rects, &mats, true);
        // four vertices a face, and a top's normal points up
        m.opaque.nrm.iter().filter(|n| n[1] > 0.5).count() / 4
    };
    assert_eq!(top_faces(2, 2), 1, "equal moods merge their tops");
    assert_eq!(top_faces(1, 2), 2, "different moods draw two tops");
}

#[test]
fn ring_parts_are_not_shadow_casters() {
    // the rings are the far field: a shadow view each would cost every cascade for nothing
    let mut world = World::new();
    let mut commands = world.commands();
    let ring = commands.spawn_empty().id();
    let single = part_host(&mut commands, ring, true);
    let many = part_host(&mut commands, ring, false);
    world.flush();
    assert_eq!(single, ring);
    assert_ne!(many, ring);
    for e in [single, many] {
        assert!(world.get::<NotShadowCaster>(e).is_some(), "{e:?}");
    }
}
