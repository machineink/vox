//! An agent's block (`world/laws.rs` `land_places`): it lands within reach, once, where the laws
//! let that agent build; out of reach, an unknown block, or a no-build zone leaves the world alone.

use crate::agents::laws::Placing;
use crate::world::*;
use vox_core::rules::{Actor, Area, Rules, Zone};

fn open(name: &str) -> WorldState {
    let dir = std::env::temp_dir().join(format!("vox-agentplace-unit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{name}.db"));
    let _ = std::fs::remove_file(&p);
    let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = "agentplace".into();
    WorldState::open(c).unwrap()
}

fn put(cell: [i32; 3], block: &str) -> Vec<Placing> {
    vec![Placing { at: [1.5, 3.0, 1.5], actor: Actor { roles: vec!["gardener".into()], ..Default::default() }, cell, block: block.into() }]
}

#[test]
fn an_agent_places_a_block_in_reach_and_not_out_of_it() {
    let mut s = open("reach");
    let near = [3, 3, 1];
    assert_eq!(s.world.get(near), 0);
    s.land_places(put(near, "stone"));
    assert_eq!(s.world.get(near), 2, "stone is palette slot 2");
    let far = [40, 3, 1];
    s.land_places(put(far, "stone"));
    assert_eq!(s.world.get(far), 0, "out of reach");
    s.land_places(put([2, 3, 1], "no_such_block"));
    assert_eq!(s.world.get([2, 3, 1]), 0, "a block the palette lacks");
    s.land_places(put([2, 12, 1], "stone"));
    assert_eq!(s.world.get([2, 12, 1]), 0, "too far above");
}

#[test]
fn a_no_build_zone_stops_an_agent_too() {
    let mut s = open("law");
    s.laws = Rules {
        preset: None,
        zones: vec![Zone { name: "keep".into(), area: Area::World, owners: vec![], preset: Some("city".into()), laws: vec![] }],
    };
    // the city preset refuses building to anyone with no exception
    s.land_places(put([3, 3, 1], "stone"));
    assert_eq!(s.world.get([3, 3, 1]), 0, "the city refuses a builder with no exception");
}
