use super::{apply_state_changes, arrival_marks, burns_in, set_burning_light};
use vox_core::predict::View;
use vox_core::state::{ChunkStates, Kind, StateChange};
use vox_core::world::{Bounds, ChunkKey, World};

fn change(cell: [i32; 3], value: u16) -> StateChange {
    StateChange { cell, kind: Kind::Char as u8, value }
}

#[test]
fn a_state_past_the_bounds_is_kept_when_its_chunk_is_held() {
    let mut view = View::new(World::new(Bounds::default(), 4));
    // a block in a held chunk, a cell in a chunk this client doesn't hold, and a held chunk's
    // cell past the world's bounds (borrowed ground on a planet tile: its states are kept)
    let held = [1, 1, 1];
    let unheld = [100, 1, 1];
    let outside = [600, 1, 1];
    view.confirmed.set(held, 2);
    view.confirmed.set(outside, 2);
    assert!(Bounds::default().contains(held) && !Bounds::default().contains(outside));
    apply_state_changes(&mut view, &[change(held, 5), change(unheld, 5), change(outside, 5)]);
    assert_eq!(view.confirmed.state(held, Kind::Char), 5);
    assert!(view.confirmed.states(ChunkKey::of(unheld)).is_none(), "nothing kept for an unheld chunk");
    assert_eq!(view.confirmed.state(outside, Kind::Char), 5, "a held chunk's state past the bounds is kept");
}

#[test]
fn a_burning_cell_is_a_fire_light_until_it_is_put_out() {
    use crate::client::LightKind;
    use std::collections::HashMap;
    let c = [2, 3, 4];
    let mut lights = HashMap::new();
    set_burning_light(&mut lights, c, true, None);
    assert_eq!(lights.get(&c), Some(&LightKind::Fire));
    // put out over a lamp: the lamp is its light again
    set_burning_light(&mut lights, c, false, Some(LightKind::Lamp));
    assert_eq!(lights.get(&c), Some(&LightKind::Lamp));
    // put out over a plain block: no light
    set_burning_light(&mut lights, c, true, None);
    set_burning_light(&mut lights, c, false, None);
    assert!(!lights.contains_key(&c));
}

#[test]
fn a_chunk_with_fire_is_lit_and_one_with_char_or_snow_is_remeshed() {
    let key = ChunkKey([1, 0, 0]);
    // cell 40 of this chunk is (40, 0, 1): fire is the overlay's, so no remesh
    let mut fire = ChunkStates::new();
    fire.set(40, Kind::Burning, 500).unwrap();
    assert_eq!(arrival_marks(&fire, key), (vec![[40, 0, 1]], false));
    let mut char = ChunkStates::new();
    char.set(7, Kind::Char, 200).unwrap();
    assert_eq!(arrival_marks(&char, key), (Vec::new(), true));
    let mut snow = ChunkStates::new();
    snow.set(7, Kind::Snow, 3).unwrap();
    assert_eq!(arrival_marks(&snow, key), (Vec::new(), true));
    let mut wet = ChunkStates::new();
    wet.set(7, Kind::Wet, 2).unwrap();
    assert_eq!(arrival_marks(&wet, key), (Vec::new(), true), "a wet top is drawn by the mesh");
    let mut charged = ChunkStates::new();
    charged.set(7, Kind::Charged, 1).unwrap();
    assert_eq!(arrival_marks(&charged, key), (Vec::new(), true), "a charged face is lit by the mesh");
    // a burnt plant is drawn by the plant: neither a fire nor a remesh
    let mut plant = ChunkStates::new();
    plant.set(7, Kind::PlantChar, 200).unwrap();
    assert_eq!(arrival_marks(&plant, key), (Vec::new(), false));
}

#[test]
fn only_a_burning_change_is_reported_to_the_fire() {
    let c = [1, 1, 1];
    assert!(burns_in(&[(c, Kind::Burning, 0, 500)]));
    assert!(!burns_in(&[(c, Kind::Char, 0, 200)]));
    assert!(!burns_in(&[]));
}

#[test]
fn a_zero_clears_a_held_state() {
    let mut view = View::new(World::new(Bounds::default(), 4));
    let c = [1, 1, 1];
    view.confirmed.set(c, 2);
    apply_state_changes(&mut view, &[change(c, 5)]);
    apply_state_changes(&mut view, &[change(c, 0)]);
    assert_eq!(view.confirmed.state(c, Kind::Char), 0);
}
