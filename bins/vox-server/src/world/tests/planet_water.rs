//! A planet's `water` setting reaches the tiles saved before it was set, and nothing else of theirs
//! changes: not the owner's own water, their other settings, or what is built. Each test keeps its
//! tile in a scratch folder.

use std::sync::Arc;

use crate::world::*;
use serde_json::{Value, json};
use vox_core::planet::{Params, Planet};
use vox_core::terrain::{Tile, tile_id};

const AT: [i32; 2] = [1, 1];

fn scratch(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vox-planet-water-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The tile, opened as a server that has `look` as the planet's settings opens it.
fn open(dir: &std::path::Path, look: Value) -> WorldState {
    let mut planet = Planet::new(7, [4, 3], Params::default()).unwrap();
    planet.set_look(look.as_object().unwrap().clone());
    let mut c = Config::new(dir.join("tile.db").to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = tile_id("earth", AT);
    c.tile = Some(Tile::of_planet(&c.name, "earth", Arc::new(planet)).unwrap());
    WorldState::open(c).unwrap()
}

fn settings(s: &WorldState) -> Value {
    serde_json::from_str(&s.settings_now()).unwrap()
}

/// Sets a key of the tile's settings as an owner's edit does, and saves.
fn owner_sets(s: &mut WorldState, key: &str, v: Value) {
    let (id, mut held) = s
        .entities
        .map
        .iter()
        .find_map(|(id, (_, c))| match c {
            Component::Settings(x) => Some((*id, serde_json::from_str::<Value>(&x.json).unwrap())),
            _ => None,
        })
        .unwrap();
    held[key] = v;
    let next = s.seq + 1;
    s.entities.put(next, 0, "owner".into(), None, Some(id), Component::Settings(Settings { json: held.to_string() })).unwrap();
    s.seq = next;
    s.refresh_from_entities();
    s.flush().unwrap();
}

#[test]
fn a_saved_tile_takes_the_planets_new_water_and_nothing_else() {
    let dir = scratch("takes");
    let mut s = open(&dir, json!({}));
    assert!(settings(&s).get("water").is_none());
    // the owner's own setting, and a block a player put
    owner_sets(&mut s, "clouds", json!(0.9));
    let at = [3, 90, 5];
    s.world.edit(at, 2).unwrap();
    s.dirty.insert(ChunkKey::of(at));
    s.flush().unwrap();
    let mut before = settings(&s);
    let blocks = |s: &WorldState| -> Vec<u16> { (-8..8).flat_map(|x| (60..100).flat_map(move |y| (-8..8).map(move |z| [x, y, z]))).map(|p| s.world.get(p)).collect() };
    let built = blocks(&s);
    drop(s);

    let water = json!({"swell": 1.5, "colour": [0.4, 0.55, 0.65]});
    // the planet's sky changes too: that one is not taken
    let s = open(&dir, json!({"water": water, "sky": "limbo"}));
    before["water"] = water.clone();
    assert_eq!(settings(&s), before);
    assert_eq!(blocks(&s), built);
    assert_eq!(s.world.get(at), 2);
    let seq = s.seq;
    drop(s);
    // it is taken once: the next open writes nothing
    let s = open(&dir, json!({"water": water}));
    assert_eq!((settings(&s), s.seq), (before.clone(), seq));
    drop(s);
    // a planet that drops it again takes it back
    let s = open(&dir, json!({}));
    before.as_object_mut().unwrap().remove("water");
    assert_eq!(settings(&s), before);
}

#[test]
fn a_new_tile_follows_a_later_change_too() {
    let dir = scratch("new");
    drop(open(&dir, json!({"water": {"swell": 1.5}})));
    let s = open(&dir, json!({"water": {"swell": 0.5}}));
    assert_eq!(settings(&s)["water"], json!({"swell": 0.5}));
}

#[test]
fn an_owners_own_water_stands() {
    let dir = scratch("owner");
    let mut s = open(&dir, json!({}));
    let own = json!({"swell": 0.2});
    owner_sets(&mut s, "water", own.clone());
    drop(s);
    for look in [json!({"water": {"swell": 1.5}}), json!({"water": {"swell": 1.0}}), json!({})] {
        assert_eq!(settings(&open(&dir, look))["water"], own);
    }
}
