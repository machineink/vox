use crate::world::*;
use std::sync::Arc;
use vox_core::planet::{Params, Planet};
use vox_core::terrain::{TILE, Tile, tile_id};

#[test]
fn a_planet_tile_is_forced_at_its_corner_and_a_plain_world_is_not() {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let tile = Tile::of_planet(&tile_id("earth", [2, 1]), "earth", planet).unwrap();
    let settings = serde_json::json!({});
    let w = weather_from(Climate::default(), &settings, 7, Some(&tile), None).unwrap();
    let f = w.forcing.as_ref().expect("a planet's tile has forcing");
    // the grid's corner is the tile's origin less the grid's half-width (512 blocks)
    assert_eq!(f.corner, [2 * TILE - 512, TILE - 512]);
    let plain = weather_from(Climate::default(), &settings, 7, None, None).unwrap();
    assert!(plain.forcing.is_none());
}
