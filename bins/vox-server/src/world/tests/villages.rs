//! A generator-5 planet tile with a village or town opens with its rules zones and its people
//! (`agents::stock`, `Planet::village_zones`), once.

use crate::world::*;
use std::sync::Arc;
use vox_core::generator::TemplatePools;
use vox_core::planet::{Params, Planet};
use vox_core::terrain::{Tile, tile_id};

const BLOCKS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/blocks.json"
));

fn planet() -> Arc<Planet> {
    let mut p = Planet::new(
        7,
        [200, 200],
        Params {
            generator: 5,
            settlement_permille: 1000,
            ..Params::default()
        },
    )
    .unwrap();
    p.set_sites(&TemplatePools::default());
    Arc::new(p)
}

fn open(planet: &Arc<Planet>, at: [i32; 2], db: &std::path::Path) -> WorldState {
    let tile = Tile::of_planet(&tile_id("home", at), "home", planet.clone()).unwrap();
    let mut c = Config::new(
        db.to_str().unwrap(),
        vox_core::palette_names(BLOCKS).unwrap(),
    );
    c.name = tile.id();
    c.tile = Some(tile);
    c.snow = false;
    c.wet = false;
    c.fire = false;
    WorldState::open(c).unwrap()
}

fn agents_in(s: &WorldState) -> Vec<vox_core::agent::Agent> {
    s.entities
        .all_from([0.0, 0.0, 0.0])
        .into_iter()
        .filter_map(|c| match c.component {
            Some(Component::Agent(a)) => Some(a),
            _ => None,
        })
        .collect()
}

#[test]
fn a_village_tile_has_zones_and_its_people_once() {
    let p = planet();
    let t = (0..20)
        .flat_map(|b| (0..20).map(move |a| [5 + 10 * a, 10 + 9 * b]))
        .find(|&t| !p.villages_on(t).is_empty())
        .expect("a village");
    let dir = std::env::temp_dir().join(format!("vox-villages-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("v.db");
    let _ = std::fs::remove_file(&db);
    let n = p.villages_on(t).len();
    {
        let s = open(&p, t, &db);
        assert_eq!(s.laws.zones.len(), 2 * n, "a zone and a market for each");
        let people = agents_in(&s);
        assert!(
            people.iter().any(|a| a.def == "mayor")
                && people.iter().any(|a| a.def == "shopkeeper")
                && people.iter().any(|a| a.def == "town_guard")
        );
    }
    // opened again from its saved state: the same people, not twice as many
    let before = agents_in(&open(&p, t, &db)).len();
    let again = agents_in(&open(&p, t, &db)).len();
    assert_eq!(before, again);
    let _ = std::fs::remove_file(&db);
}
