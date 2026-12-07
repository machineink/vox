//! A planet tile's borrowed chunks (`stream_borrowed`, `trim_borrowed`): a wanted chunk is kept
//! by a trim, a chunk queued without its ground is still made when sent, and no borrowed chunk
//! is kept once the last view has left.

use crate::world::*;
use std::sync::Arc;
use vox_core::{
    planet::{Params, Planet},
    terrain::{Tile, tile_id},
    wire::View,
};

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// A world of tile [1, 1] of a planet with no places. Its ground past the east edge is the
/// neighbour's, made as the edge test makes it.
fn tile_world() -> WorldState {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let tile = Tile::of_planet(&tile_id("earth", [1, 1]), "earth", planet).unwrap();
    let mut c = Config::new(":memory:", vox_core::palette_names(BLOCKS).unwrap());
    c.name = tile.id();
    c.tile = Some(tile);
    c.view_radius_m = 32.0;
    c.snow = false;
    c.wet = false;
    c.fire = false;
    WorldState::open(c).unwrap()
}

/// A view 15 chunks east of the tile's middle, 4 chunks out: chunks 16 to 19 past the edge are
/// wanted by it.
fn east_view(s: &WorldState) -> Interest {
    let view = View { centre: ChunkKey([15, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
    Interest::new(view, s.limits(), s.cfg.bounds)
}

#[test]
fn a_trim_never_drops_a_wanted_chunk() {
    let mut s = tile_world();
    let wanted: HashMap<ChunkKey, i64> = (16..19).map(|x| (ChunkKey([x, 0, 0]), 0)).collect();
    for x in 16..30 {
        s.borrowed.insert(ChunkKey([x, 0, 0]), None);
        s.encoded.borrow_mut().insert(ChunkKey([x, 0, 0]), (0, vec![0]));
    }
    // 14 borrowed, 3 wanted: a cap of 4 drops the 10 unwanted, and no wanted chunk
    s.trim_borrowed(4, &wanted);
    assert_eq!(s.borrowed.len(), 4);
    assert!(wanted.keys().all(|k| s.borrowed.contains_key(k)), "a wanted chunk was dropped");
    assert!(s.encoded.borrow().keys().all(|k| s.borrowed.contains_key(k)), "an encoding outlived its chunk");
    // a cap below the wanted count drops the one unwanted left, and no wanted chunk
    s.trim_borrowed(1, &wanted);
    assert_eq!(s.borrowed.len(), 3);
    assert!(wanted.keys().all(|k| s.borrowed.contains_key(k)), "a wanted chunk was dropped");
}

#[test]
fn borrowed_is_empty_once_the_last_view_leaves() {
    let mut s = tile_world();
    s.watcher_interest.insert(1, east_view(&s));
    s.stream_borrowed();
    let k: ChunkKey = s.borrowed.iter().find_map(|(k, c)| c.as_ref().map(|_| *k)).expect("no ground made past the edge");
    assert!(s.chunk_message(k).is_some());
    assert!(s.encoded.borrow().contains_key(&k));
    s.leave(1);
    s.stream_borrowed();
    assert!(s.borrowed.is_empty(), "a chunk is kept with no view");
    assert!(!s.encoded.borrow().contains_key(&k), "an encoding is kept with no view");
}

#[test]
fn a_queued_chunk_whose_ground_is_missing_is_made_when_sent() {
    let s = tile_world();
    let k = (16..20)
        .flat_map(|x| (-4..=4).flat_map(move |y| (-4..=4).map(move |z| ChunkKey([x, y, z]))))
        .find(|k| borrowed_chunk(&s.cfg, &s.neighbour_chunks, *k).is_some())
        .expect("no ground past the edge in view");
    assert!(!s.borrowed.contains_key(&k));
    assert!(matches!(s.chunk_message(k), Some(ToClient::Chunk { key, .. }) if key == k));
}
