//! What a planet tile takes from a neighbour's border (`border_in`), and the margin maths across
//! the wrap (`margin_span`, `in_margin`, `margin_dirs`, `wrap`, `map_key`). The tile is [3, 1] of a
//! 4 × 3 planet, so its east neighbour is [0, 1] across the wrap and its west neighbour is [2, 1].

use crate::world::*;
use std::sync::Arc;
use vox_core::{
    neighbour::{Border, BorderChunk},
    planet::{Params, Planet},
    terrain::{Tile, tile_id},
};

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// A world of tile [3, 1] of a 4 × 3 planet with no places.
fn tile_world() -> WorldState {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let tile = Tile::of_planet(&tile_id("earth", [3, 1]), "earth", planet).unwrap();
    let mut c = Config::new(":memory:", vox_core::palette_names(BLOCKS).unwrap());
    c.name = tile.id();
    c.tile = Some(tile);
    c.view_radius_m = 32.0;
    c.snow = false;
    c.wet = false;
    c.fire = false;
    WorldState::open(c).unwrap()
}

/// One chunk of stone at map key `key`, as a neighbour sends it.
fn stone_at(key: [i32; 3]) -> BorderChunk {
    BorderChunk { key, version: 1, data: Chunk::filled(1).encode() }
}

fn border(from: [i32; 2], chunks: Vec<BorderChunk>) -> Border {
    Border { from, chunks }
}

/// Nothing kept: no chunk in the neighbour copies and no ground made past the edge.
fn kept_nothing(s: &WorldState) -> bool {
    s.neighbour_chunks.is_empty() && s.borrowed.is_empty()
}

#[test]
fn accepts_from_the_east_across_the_wrap() {
    let mut s = tile_world();
    // [0, 1]'s origin is map x 0, so its west margin is map x -16..-13. This tile's origin is
    // 96 and the planet wraps at 128, so those land at this tile's keys 16..19, past its east edge.
    let chunks = (-16..=-13).map(|x| stone_at([x, 0, 32])).collect();
    s.border_in("atlas-earth-0-1".into(), border([0, 1], chunks));
    let mut kept: Vec<i32> = s.neighbour_chunks.keys().map(|k| k.0[0]).collect();
    kept.sort_unstable();
    assert_eq!(kept, vec![16, 17, 18, 19]);
    assert!(s.neighbour_chunks.keys().all(|k| k.0[1] == 0 && k.0[2] == 0));
    assert!(matches!(s.borrowed.get(&ChunkKey([16, 0, 0])), Some(Some(_))), "the ground past the edge is not made");
}

#[test]
fn accepts_from_the_west() {
    let mut s = tile_world();
    // [2, 1]'s east margin is map x 76..79 (its origin 64 chunks), which lands at -20..-17
    let chunks = (76..=79).map(|x| stone_at([x, 0, 32])).collect();
    s.border_in("atlas-earth-2-1".into(), border([2, 1], chunks));
    let mut kept: Vec<i32> = s.neighbour_chunks.keys().map(|k| k.0[0]).collect();
    kept.sort_unstable();
    assert_eq!(kept, vec![-20, -19, -18, -17]);
}

#[test]
fn refuses_a_world_that_is_not_a_neighbour() {
    let mut s = tile_world();
    // a real tile of the planet, but not next to this one
    s.border_in("atlas-earth-1-1".into(), border([1, 1], vec![stone_at([-16, 0, 32])]));
    // a name that is no tile at all
    s.border_in("yard".into(), border([0, 1], vec![stone_at([-16, 0, 32])]));
    assert!(kept_nothing(&s));
}

#[test]
fn refuses_a_from_that_does_not_match_the_sender() {
    let mut s = tile_world();
    // the id is the east neighbour's, but its tile says it is [0, 0]
    s.border_in("atlas-earth-0-1".into(), border([0, 0], vec![stone_at([-16, 0, 32])]));
    assert!(kept_nothing(&s));
}

#[test]
fn refuses_a_chunk_outside_the_senders_facing_margin() {
    let mut s = tile_world();
    // -12 is inside [0, 1]'s own ground, not its west margin; -17 is past it, and lands inside
    // this tile (key 15), so it is caught by the margin, not by the landing
    s.border_in("atlas-earth-0-1".into(), border([0, 1], vec![stone_at([-12, 0, 32]), stone_at([-17, 0, 32])]));
    assert!(kept_nothing(&s));
}

#[test]
fn refuses_a_chunk_outside_the_tiles_rows() {
    let mut s = tile_world();
    // a planet's tile runs from -512 to 8192 blocks on y (chunk rows -16..=255, 32 blocks a chunk)
    s.border_in("atlas-earth-0-1".into(), border([0, 1], vec![stone_at([-16, 256, 32]), stone_at([-16, -17, 32])]));
    assert!(kept_nothing(&s));
    // and a row inside them is kept, so the refusal is the rows and nothing else
    s.border_in("atlas-earth-0-1".into(), border([0, 1], vec![stone_at([-16, 255, 32])]));
    assert!(s.neighbour_chunks.contains_key(&ChunkKey([16, 255, 0])));
}

#[test]
fn refuses_a_chunk_past_the_senders_tile_along_the_edge() {
    let mut s = tile_world();
    // along the east edge the sender's own keys are -16..15 on z; 48 is its tile's row 16, and
    // 15 is row -17, both past it
    s.border_in("atlas-earth-0-1".into(), border([0, 1], vec![stone_at([-16, 0, 48]), stone_at([-16, 0, 15])]));
    assert!(kept_nothing(&s));
}

#[test]
fn refuses_garbled_data() {
    let mut s = tile_world();
    // a run that never ends: the varint is cut short
    let bad = BorderChunk { key: [-16, 0, 32], version: 1, data: vec![0xff, 0xff, 0xff] };
    s.border_in("atlas-earth-0-1".into(), border([0, 1], vec![bad]));
    assert!(kept_nothing(&s));
}

#[test]
fn refuses_past_the_cap_but_keeps_what_fits() {
    let mut s = tile_world();
    for i in 0..NEIGHBOUR_CHUNKS_MOST {
        s.neighbour_chunks.insert(ChunkKey([1000 + i as i32, 0, 0]), Chunk::filled(0));
    }
    s.border_in("atlas-earth-0-1".into(), border([0, 1], vec![stone_at([-16, 0, 32])]));
    assert_eq!(s.neighbour_chunks.len(), NEIGHBOUR_CHUNKS_MOST, "a chunk went past the cap");
    assert!(!s.borrowed.contains_key(&ChunkKey([16, 0, 0])));
}

#[test]
fn want_checks() {
    let mut s = tile_world();
    // [0, 1] (east of us, across the wrap, its origin at map z 32) is asked for its own keys
    // x -16..=-6 and z -16..=25, which are map x -16..=-6 and z 16..=57. The z end runs past
    // its tile's own keys (-16..=15), and the sender must not take that part
    s.asked.insert("atlas-earth-0-1".into(), [[-16, -6], [16, 57]]);
    let chunks = vec![
        stone_at([-10, 0, 28]), // in the rectangle: kept, at our key 22
        stone_at([-14, 0, 28]), // in its west margin: kept, at our key 18
        stone_at([-5, 0, 28]),  // in neither: dropped
        stone_at([-10, 0, 52]), // in the rectangle, past its tile on z: dropped
    ];
    s.border_in("atlas-earth-0-1".into(), border([0, 1], chunks));
    let mut kept: Vec<[i32; 3]> = s.neighbour_chunks.keys().map(|k| k.0).collect();
    kept.sort_unstable();
    assert_eq!(kept, vec![[18, 0, -4], [22, 0, -4]]);
    assert!(matches!(s.borrowed.get(&ChunkKey([22, 0, -4])), Some(Some(_))), "the kept chunk is not made ground");

    // nothing is asked of it any more (no view): the edits past the margin are forgotten, the margin stays
    s.links = Arc::new(neighbours::Links::new(s.cfg.name.clone(), Some("s".into())));
    s.links.set_for_test(["atlas-earth-0-1".to_string()].into_iter());
    assert!(s.links.up_for_test("atlas-earth-0-1").is_some(), "the neighbour's link is up");
    s.asked_at = Instant::now() - Duration::from_secs(2);
    s.want_step();
    assert!(!s.asked.contains_key("atlas-earth-0-1"), "the cleared rectangle is still held");
    let kept: Vec<[i32; 3]> = s.neighbour_chunks.keys().map(|k| k.0).collect();
    assert_eq!(kept, vec![[18, 0, -4]]);
    assert!(!s.borrowed.contains_key(&ChunkKey([22, 0, -4])), "a forgotten chunk is still made");
}

#[test]
fn want_step_asks_what_a_view_reaches_and_link_up_forgets_it() {
    let mut s = tile_world();
    s.links = Arc::new(neighbours::Links::new(s.cfg.name.clone(), Some("s".into())));
    s.links.set_for_test(["atlas-earth-0-1".to_string()].into_iter());
    assert!(s.links.up_for_test("atlas-earth-0-1").is_some(), "the neighbour's link is up");
    // a view at the east edge of [3, 1] reaches the neighbour's chunks at this tile's keys x 16..=19,
    // z -4..=4; rounded out to 8 (x 16..=23, z -8..=7) and moved to map keys (this tile's origin is 96, 32)
    let view = View { centre: ChunkKey([15, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
    s.watcher_interest.insert(1, Interest::new(view, s.limits(), s.cfg.bounds));
    s.asked_at = Instant::now() - Duration::from_secs(2);
    s.want_step();
    assert_eq!(s.asked.get("atlas-earth-0-1"), Some(&[[112, 119], [24, 39]]), "the rectangle asked of [0, 1]");
    // a chunk in that rectangle (map -10, 28: this tile's key 22, -4) is kept
    s.border_in("atlas-earth-0-1".into(), border([0, 1], vec![stone_at([-10, 0, 28])]));
    assert!(s.neighbour_chunks.contains_key(&ChunkKey([22, 0, -4])), "a chunk in the asked rectangle is not kept");
    // a link up again: nothing is asked until the next step, and the edits from the old rectangle go
    s.link_up("atlas-earth-0-1".into());
    assert!(!s.asked.contains_key("atlas-earth-0-1"), "the rectangle is still held after link up");
    assert!(!s.neighbour_chunks.contains_key(&ChunkKey([22, 0, -4])), "an edit from the old rectangle is kept after link up");
    // the next step asks for it again
    s.asked_at = Instant::now() - Duration::from_secs(2);
    s.want_step();
    assert_eq!(s.asked.get("atlas-earth-0-1"), Some(&[[112, 119], [24, 39]]), "the rectangle is not asked again");
}

#[test]
fn margins_are_four_chunks_at_each_edge() {
    assert_eq!(margin_span([1, 0]), (true, 12, 15));
    assert_eq!(margin_span([-1, 0]), (true, -16, -13));
    assert_eq!(margin_span([0, 1]), (false, 12, 15));
    assert_eq!(margin_span([0, -1]), (false, -16, -13));
    for x in -20..=20 {
        assert_eq!(in_margin([1, 0], [x, 0]), (12..=15).contains(&x), "east at {x}");
        assert_eq!(in_margin([-1, 0], [x, 0]), (-16..=-13).contains(&x), "west at {x}");
        assert_eq!(in_margin([0, 1], [0, x]), (12..=15).contains(&x), "south at {x}");
        assert_eq!(in_margin([0, -1], [0, x]), (-16..=-13).contains(&x), "north at {x}");
    }
}

#[test]
fn margins_at_negative_keys_ignore_the_other_axis() {
    assert!(in_margin([-1, 0], [-16, -1000]), "west margin, any z");
    assert!(in_margin([0, -1], [-14, -16]), "north margin, x is not looked at");
    assert!(!in_margin([0, -1], [-14, -12]));
    assert!(!in_margin([0, 1], [-14, -14]), "south margin is on the far side");
}

#[test]
fn margin_dirs_name_every_margin_a_chunk_lies_in() {
    assert_eq!(margin_dirs(ChunkKey([-16, 0, -16])), vec![[-1, 0], [0, -1]], "the north-west corner");
    assert_eq!(margin_dirs(ChunkKey([15, 0, 0])), vec![[1, 0]]);
    assert_eq!(margin_dirs(ChunkKey([12, 0, 12])), vec![[1, 0], [0, 1]], "the south-east corner");
    assert!(margin_dirs(ChunkKey([0, 0, 0])).is_empty(), "inside the tile");
}

#[test]
fn wrap_takes_a_key_to_its_nearest_copy_at_negative_values() {
    assert_eq!(wrap(0, 128), 0);
    assert_eq!(wrap(-16, 128), -16);
    assert_eq!(wrap(-112, 128), 16, "one span west of 16 is 16 again, across the wrap");
    assert_eq!(wrap(-129, 128), -1);
    assert_eq!(wrap(-200, 128), 56);
    // the top of the range is included, the bottom is not: (-64, 64]
    assert_eq!(wrap(64, 128), 64);
    assert_eq!(wrap(-64, 128), 64);
    assert_eq!(wrap(65, 128), -63);
}

#[test]
fn map_keys_at_negative_tile_keys() {
    assert_eq!(map_key([3, 1], ChunkKey([-16, 0, -16])), [80, 0, 16]);
    assert_eq!(map_key([0, 1], ChunkKey([-16, -2, -16])), [-16, -2, 16]);
}
