//! A planet tile that was closed catches up its snow on its next open (`catch_up_planet`): a
//! day closed under a snowy sky leaves snow cover on every column. The sky is the test's own
//! (`TEST_SKY`), one sky everywhere.

use crate::world::*;
use std::sync::Arc;
use vox_core::planet::{Params, Planet, PlanetWeather, Sky};
use vox_core::terrain::{Tile, tile_id};

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// A sky the same everywhere: `temperature` °C, `rain` mm/h, as snow when `snow`.
struct Uniform {
    temperature: f32,
    rain: f32,
    snow: bool,
}

impl PlanetWeather for Uniform {
    fn sky(&self, _x: i32, _z: i32, _t: f64) -> Sky {
        let climate = Climate { temperature: self.temperature, ..Default::default() };
        Sky { climate, cloud: 0.0, rain: self.rain, snow: self.snow, storm: 0.0, blizzard: 0.0, lightning: 0.0, sun: 0.0 }
    }
}

/// A database file of its own for one test.
fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-catch-up-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// The planet tile at the origin, opened from `path` with the sky `sky` (`None`: the planet's own).
fn open_tile(path: &str, sky: Option<Arc<dyn PlanetWeather>>) -> WorldState {
    TEST_SKY.with(|s| *s.borrow_mut() = sky);
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(path, palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    c.tile = Tile::of_planet(&tile_id("earth", [0, 0]), "earth", planet);
    let s = WorldState::open(c).unwrap();
    TEST_SKY.with(|s| *s.borrow_mut() = None);
    s
}

#[test]
fn catch_up_brings_a_reopened_planet_tile_its_snow() {
    let path = db("catch-up");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    {
        let mut s = open_tile(&path, Some(Arc::new(Uniform { temperature: 10.0, rain: 0.0, snow: false })));
        s.flush().unwrap();
    }
    // the save's wall time, a day back: the tile was closed a day ago
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        let saved = now - 86_400;
        conn.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('saved_at', ?1)", [saved.to_string()]).unwrap();
    }
    let s = open_tile(&path, Some(Arc::new(Uniform { temperature: -5.0, rain: 1.0, snow: true })));
    let w = s.weather.as_ref().expect("a planet's tile has air");
    assert!(w.snow.iter().all(|&v| v > 0.0), "no snow cover after a snowy day: {:?}", w.snow);
}

#[test]
fn the_forcing_clock_is_the_wall_clock_after_open() {
    // the prestep runs after the forcing is made: its zero must be put back by the prestep's length
    let path = db("clock");
    let s = open_tile(&path, Some(Arc::new(Uniform { temperature: 10.0, rain: 0.0, snow: false })));
    let w = s.weather.as_ref().expect("a planet's tile has air");
    let f = w.forcing.as_ref().expect("a planet's tile has forcing");
    let planet = Planet::new(7, [4, 3], Params::default()).unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    let want = vox_core::planet::planet_time(&planet.params, now);
    assert!((f.t0 + w.time - want).abs() < 2.0, "the sky reads {} against the clock's {want}", f.t0 + w.time);
}
