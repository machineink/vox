use std::sync::Arc;

use vox_core::planet::{Formula, Params, Planet};

use super::*;

fn tile(planet: &Arc<Planet>, i: i32) -> Source {
    Source::Planet { planet: planet.clone(), origin: [i * TILE, 3 * TILE], sky: Arc::new(Formula { planet: planet.clone() }) }
}

/// The point where two tiles meet is one point of the field, whichever tile asks: the sea does
/// not change its look at a border, nor where the map wraps.
#[test]
fn neighbouring_tiles_read_one_field() {
    let planet = Arc::new(Planet::new(7, [8, 6], Params::default()).unwrap());
    for block_m in [0.25, 0.5] {
        let across = TILE as f32 * block_m / REGION_M;
        for i in 0..8 {
            let here = water_region(Some(&tile(&planet, i)), block_m, 1.0);
            let next = water_region(Some(&tile(&planet, (i + 1) % 8)), block_m, 1.0);
            assert_eq!(here.z, 8.0 * across, "the field comes round with the map");
            let gap = (here.x + across - next.x).rem_euclid(here.z);
            assert!(gap.min(here.z - gap) < 1e-3, "tile {i} at {block_m} m: {here} {next}");
            assert_eq!(here.y, next.y);
        }
    }
}

#[test]
fn a_world_off_a_planet_starts_the_field_at_its_origin() {
    assert_eq!(water_region(None, 0.25, 0.5), Vec4::new(0.0, 0.0, 0.0, 0.5));
}

#[test]
fn the_shader_has_the_same_cell() {
    let src = include_str!("../../../../assets/shaders/water.wesl");
    let line = src.lines().find_map(|l| l.strip_prefix("const REGION_M: f32 = ")).expect("REGION_M in water.wesl");
    assert_eq!(line.trim_end_matches(';').parse::<f32>().unwrap(), REGION_M);
}
