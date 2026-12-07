//! Wetness on the world thread without a socket: rain wets an open top and not a covered one,
//! `--wet off` makes none, and a chunk at its state cap refuses wetness and counts the refusals.
//! The air is pinned with `sim_env_override`, as the snow tests pin theirs.

use crate::world::*;
use vox_core::state::Kind;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));

fn db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-wet-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    p.to_str().unwrap().to_string()
}

/// A world with the real palette and no weather of its own; `wet` is `--wet on|off`.
fn open(name: &str, wet: bool) -> WorldState {
    let palette = vox_core::palette_names(BLOCKS).unwrap();
    let mut c = Config::new(db(name), palette);
    c.name = "unit".into();
    c.blocks_json = Some(BLOCKS.into());
    c.wet = wet;
    WorldState::open(c).unwrap()
}

fn id(s: &WorldState, name: &str) -> u16 {
    (s.cfg.palette.iter().position(|n| n == name).unwrap() + 1) as u16
}

/// Rain at 3 mm/h over air at 10 C.
fn rain() -> sim::Env {
    sim::Env { temp_dc: 100, humidity: 90, wind_dms: [0, 0], rain_tenths: 30, snowing: false }
}

/// A sand block at `cell` with nothing above it: an open top.
const TOP: [i32; 3] = [4, 10, 4];

#[test]
fn rain_wets_an_open_top_and_no_top_under_a_block() {
    let mut s = open("rain", true);
    let (sand, stone) = (id(&s, "sand"), id(&s, "stone"));
    s.world.set(TOP, sand);
    // the same sand with stone above it: covered, so it stays dry
    let covered = [9, 10, 9];
    s.world.set(covered, sand);
    s.world.set([9, 11, 9], stone);
    s.sim_env_override = Some(rain());
    s.sim_run(200);
    assert!(s.world.state(TOP, Kind::Wet) > 0, "rain did not wet an open top");
    assert_eq!(s.world.state(covered, Kind::Wet), 0, "rain wetted a covered top");
}

#[test]
fn wet_off_makes_no_wetness() {
    let mut s = open("off", false);
    let sand = id(&s, "sand");
    s.world.set(TOP, sand);
    s.sim_env_override = Some(rain());
    s.sim_run(200);
    assert_eq!(s.world.state(TOP, Kind::Wet), 0, "wetness made with --wet off");
    assert!(s.world.states(ChunkKey::of(TOP)).is_none());
}

#[test]
fn a_full_chunk_refuses_wetness_and_counts_the_refusals() {
    let mut s = open("full", true);
    let (stone, sand) = (id(&s, "stone"), id(&s, "sand"));
    // 16 layers of stone fill 16384 cells of chunk 0; 4096 of them get a `Char` state, which is
    // the cap, so no cell of the chunk can take a `Wet` state
    for y in 0..16 {
        for z in 0..32 {
            for x in 0..32 {
                s.world.set([x, y, z], stone);
            }
        }
    }
    let mut n = 0;
    'fill: for y in 0..16 {
        for z in 0..32 {
            for x in 0..32 {
                if s.world.set_state([x, y, z], Kind::Char, 1).is_err() {
                    break 'fill;
                }
                n += 1;
            }
        }
    }
    assert_eq!(n, 4096, "the chunk did not fill to its cap");
    // an open sand top in the same chunk, above the stone
    let top = [1, 20, 1];
    s.world.set(top, sand);
    s.sim_env_override = Some(rain());
    s.sim_run(60);
    assert_eq!(s.world.state(top, Kind::Wet), 0, "a full chunk took new wetness");
    assert!(s.wet_refused > 0, "the refused wetness was not counted");
    assert!(s.world.states(ChunkKey::of(top)).unwrap().len() <= 4096);
}
