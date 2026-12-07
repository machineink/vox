//! Lightning from a planet tile's sky (`lightning_one`): strikes light what burns, no lightning
//! lights nothing, and no plot ever burns from it. The sky is a fake with the same lightning
//! everywhere; the air is pinned to dry, so only the strikes change anything.

use crate::world::*;
use std::sync::Arc;
use vox_core::planet::{Params, Planet, PlanetWeather, Sky};
use vox_core::terrain::{Tile, tile_id};
use vox_core::weather::Forcing;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
/// A storm: 100 000 strikes per km² a minute, so two strikes a second (the most).
const STORM: f32 = 100_000.0;

/// A sky with the same lightning everywhere and no other weather.
struct Sheet(f32);

impl PlanetWeather for Sheet {
    fn sky(&self, _x: i32, _z: i32, _t: f64) -> Sky {
        Sky { climate: Climate::default(), cloud: 0.0, rain: 0.0, snow: false, storm: 0.0, blizzard: 0.0, lightning: self.0, sun: 0.0 }
    }
}

/// A database file of its own for one test.
fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-lightning-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// A world 32 by 8 by 32 blocks (x and z -16..16) that is the planet tile at the origin, with fire
/// on, dry air, and the sky `lightning`.
fn storm(name: &str, lightning: f32) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db(name), palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.fire = true;
    c.bounds = vox_core::Bounds { lo: [-16, 0, -16], hi: [16, 8, 16] };
    let mut s = WorldState::open(c).unwrap();
    s.sim_env_override = Some(sim::Env::dry());
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    s.cfg.tile = Tile::of_planet(&tile_id("earth", [0, 0]), "earth", planet);
    let w = s.weather.as_mut().expect("a world with air");
    w.set_forcing(Some(Forcing { sky: Arc::new(Sheet(lightning)), corner: [-512, -512], t0: 0.0, every: 10.0 }));
    s
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// The whole patch is leaves on the floor at y 0: every strike lands on something that burns.
fn leaves_floor(s: &mut WorldState) -> u16 {
    let leaves = id(s, "leaves");
    for x in -16..16 {
        for z in -16..16 {
            s.world.set([x, 0, z], leaves);
        }
    }
    leaves
}

/// Whether every cell of the patch's floor is still leaves.
fn floor_is(s: &WorldState, leaves: u16) -> bool {
    (-16..16).all(|x| (-16..16).all(|z| s.world.get([x, 0, z]) == leaves))
}

#[test]
fn a_strike_lights_leaves_on_a_planet_tile() {
    let mut s = storm("strike", STORM);
    leaves_floor(&mut s);
    let mut burned = false;
    for _ in 0..200 {
        s.sim_run(1);
        burned |= !s.fire.is_empty();
    }
    assert!(burned, "no strike lit the leaves in 200 ticks");
}

#[test]
fn no_lightning_lights_nothing() {
    let mut s = storm("dark", 0.0);
    let leaves = leaves_floor(&mut s);
    for _ in 0..200 {
        s.sim_run(1);
        assert!(s.fire.is_empty(), "fire with no lightning");
    }
    assert!(floor_is(&s, leaves));
}

#[test]
fn lightning_never_burns_a_plot() {
    let mut s = storm("plot", STORM);
    let leaves = leaves_floor(&mut s);
    // a plot of someone else's covering the whole patch: no one but builders 99 may burn in it
    s.plots = vec![Plot { x0: -16, z0: -16, x1: 16, z1: 16, builders: vec![99] }];
    for _ in 0..200 {
        s.sim_run(1);
        assert!(s.fire.is_empty(), "lightning lit a plot");
    }
    assert!(floor_is(&s, leaves), "a plot's leaves changed");
}

#[test]
fn players_near_a_strike_are_told_once_in_ten_seconds() {
    let mut s = storm("notice", STORM);
    leaves_floor(&mut s);
    let (tx, mut rx) = mpsc::channel(16_384);
    s.join(1, tx, PROTOCOL, "Ann".into(), vec![], Some(7), Some([0.5, 1.5, 0.5]), None);
    for _ in 0..200 {
        s.sim_run(1);
    }
    let mut told = 0;
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            let got: ToClient = wire::decode(&b).unwrap();
            if matches!(&got, ToClient::Notice { text } if text == "Lightning struck nearby") {
                told += 1;
            }
        }
    }
    // 200 ticks is 100 s: at most one line every 10 s, and at least one at all
    assert!((1..=11).contains(&told), "told {told} times");
}
