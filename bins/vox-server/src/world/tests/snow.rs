//! Snow on the world thread without a socket: what cold snowfall builds on a leaf, what a
//! reopen keeps, what an edit clears, what a fire takes away, and what `--snow off` does. The
//! air is pinned with `sim_env_override`, so a test does not depend on the weather's floats.

use crate::world::*;
use vox_core::state::Kind;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

/// A database file of its own for one test.
fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-snow-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// A world with the real palette and no weather of its own.
fn open(db: &str, snow: bool) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db, palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.snow = snow;
    WorldState::open(c).unwrap()
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// A block at `cell`, put as an edit would (the chunk is dirty).
fn put(s: &mut WorldState, cell: [i32; 3], block: u16) {
    s.world.set(cell, block);
    s.flora.invalidate_column(cell[0], cell[2]);
    s.dirty.insert(ChunkKey::of(cell));
}

/// Cold snowfall over open ground.
fn snowfall() -> sim::Env {
    sim::Env { temp_dc: -50, humidity: 90, wind_dms: [0, 0], rain_tenths: 30, snowing: true }
}

/// A leaf with nothing above it: its top is open to the snow.
const LEAF: [i32; 3] = [4, 10, 4];

#[test]
fn a_leaf_under_open_sky_gains_snow_in_cold_snowfall_and_keeps_it() {
    let path = db("gain");
    {
        let mut s = open(&path, true);
        let leaves = id(&s, "leaves");
        put(&mut s, LEAF, leaves);
        s.sim_env_override = Some(snowfall());
        s.sim_run(200);
        assert_eq!(s.world.state(LEAF, Kind::Snow), 10, "snow did not reach the leaf's hold of 10");
        s.flush().unwrap();
    }
    let s = open(&path, true);
    assert_eq!(s.world.state(LEAF, Kind::Snow), 10, "the snow did not survive a reopen");
}

#[test]
fn an_edit_clears_the_snow_on_its_block() {
    let path = db("edit");
    let mut s = open(&path, true);
    let (leaves, stone) = (id(&s, "leaves"), id(&s, "stone"));
    put(&mut s, LEAF, leaves);
    s.world.set_state(LEAF, Kind::Snow, 6).unwrap();
    s.world.edit(LEAF, stone).unwrap();
    assert_eq!(s.world.state(LEAF, Kind::Snow), 0, "a new block kept the old block's snow");
}

#[test]
fn snow_needs_the_flag_and_weather() {
    let path = db("off");
    let mut s = open(&path, false);
    let leaves = id(&s, "leaves");
    put(&mut s, LEAF, leaves);
    s.sim_env_override = Some(snowfall());
    s.sim_run(200);
    assert_eq!(s.world.state(LEAF, Kind::Snow), 0, "snow made with --snow off");
    assert!(s.world.states(ChunkKey::of(LEAF)).is_none());

    // on, but no weather at all (orbit): nothing is made either. The world is given no
    // weather here, so the case is not the default one (which has weather)
    let mut s = open(&db("noweather"), true);
    assert!(s.weather.is_some(), "the test world starts with weather");
    s.weather = None;
    put(&mut s, LEAF, leaves);
    s.sim_run(200);
    assert_eq!(s.world.state(LEAF, Kind::Snow), 0, "snow made in a world with no weather");
}

#[test]
fn a_block_that_catches_fire_loses_its_snow() {
    let path = db("kindle");
    let mut s = open(&path, true);
    let (leaves, fire) = (id(&s, "leaves"), id(&s, "fire"));
    put(&mut s, LEAF, leaves);
    s.world.set_state(LEAF, Kind::Snow, 6).unwrap();
    let lit = [4, 10, 5];
    put(&mut s, lit, fire);
    s.ignite_around(lit, None);
    assert_ne!(s.world.state(LEAF, Kind::Burning), 0, "the leaf did not catch");
    assert_eq!(s.world.state(LEAF, Kind::Snow), 0, "a burning block kept its snow");

    // snow keeps falling on the burning leaf. At 0.3 mm/h it does not rain the fire out (that
    // takes 0.5 mm/h), so the leaf burns on, and the sweep must not give it snow back
    s.sim_env_override = Some(sim::Env { temp_dc: -50, humidity: 90, wind_dms: [0, 0], rain_tenths: 3, snowing: true });
    for _ in 0..5 {
        s.sim_run(1);
        assert_ne!(s.world.state(LEAF, Kind::Burning), 0, "the leaf stopped burning in the test");
        assert_eq!(s.world.state(LEAF, Kind::Snow), 0, "a burning block gained snow");
    }
}

/// A forest over x and z -96..96 with a grass floor at y 10, as fire's forest tests build it
/// (theirs is smaller): plants root on the grass. Wide, so the forest's cover (a grass tuft is
/// a small share of it) is in the cells the tests look at.
fn forest(s: &mut WorldState) {
    let grass = id(s, "grass");
    for x in -96..96 {
        for z in -96..96 {
            put(s, [x, 10, z], grass);
        }
    }
    let settings = Component::Settings(Settings { json: r#"{"biome":"forest"}"#.into() });
    let paint = Component::BiomePaint(vox_core::entity::BiomePaint { at: [-96, -96], size: [192, 192], biome: "forest".into() });
    let seq = s.seq + 1;
    s.entities.put(seq, 0, "unit".into(), None, None, settings).expect("a settings entity");
    s.entities.put(seq + 1, 0, "unit".into(), None, None, paint).expect("a biome paint");
    s.seq = seq + 1;
    s.refresh_from_entities();
}

/// The plants the forest grows in the 4 m cells near the origin (the grass floor's cells).
fn plants_near_origin(s: &mut WorldState) -> Vec<flora::Plant> {
    let mut out = Vec::new();
    for cx in -6..6 {
        for cz in -6..6 {
            let skips = s.rules.root_skips();
            out.extend(s.flora.at_cell([cx, cz], &s.world, &s.cfg.palette, &skips).cloned());
        }
    }
    out
}

#[test]
fn a_tree_takes_snow_on_its_ground_and_a_shrub_does_not() {
    use vox_art::grow::Species;
    let path = db("plant-anchors");
    let mut s = open(&path, true);
    forest(&mut s);
    let found = plants_near_origin(&mut s);
    let tree = found.iter().find(|p| snow::snow_plant(p.species)).expect("no tree near the origin").clone();
    // the forest grows shrubs (its ground cover that is not a tree); it grows no grass tuft here
    let shrub = found.iter().find(|p| p.species == Species::Shrub).expect("no shrub near the origin").clone();
    s.sim_env_override = Some(snowfall());
    s.sim_run(200);
    assert_eq!(s.world.state(tree.anchor, Kind::Snow), 10, "a tree's ground took no snow");
    assert_eq!(s.world.state(shrub.anchor, Kind::Snow), 0, "a shrub's ground took snow");
}

#[test]
fn a_plant_whose_ground_is_dug_out_takes_no_snow() {
    let path = db("plant-dug");
    let mut s = open(&path, true);
    forest(&mut s);
    let tree = plants_near_origin(&mut s).into_iter().find(|p| snow::snow_plant(p.species)).expect("no tree near the origin");
    put(&mut s, tree.anchor, 0);
    s.sim_env_override = Some(snowfall());
    s.sim_run(50);
    assert_eq!(s.world.state(tree.anchor, Kind::Snow), 0, "an air anchor took snow");
}
