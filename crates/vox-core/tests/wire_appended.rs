//! Wire checks for messages appended to protocol 18 that do not fit beside the others in
//! `wire.rs` (its file budget, docs/design/modularization.md): copy-paste's sizes, moved here
//! verbatim, the reserved players' numbers, moved here verbatim, and waypoints
//! (docs/design/waypoints.md).

use vox_core::entity::{EntityId, FarWaypoint};
use vox_core::wire::{CIRCUIT_PLAYER, FIRE_PLAYER, REACTION_PLAYER, SCRIPT_PLAYER, ToClient, ToServer, WATER_PLAYER, decode, encode};

#[test]
fn copy_and_paste_are_small() {
    // a copy or a paste is a few dozen bytes at most, and the answer under 20: no message
    // comes near `MAX_MESSAGE` (docs/design/copy-paste.md section 2)
    let paste = ToServer::Paste { id: u32::MAX, at: [i32::MIN, i32::MIN, i32::MIN], turn: 3, mirror: true, air: true };
    let copy = ToServer::Copy { id: u32::MAX, min: [i32::MIN; 3], max: [i32::MAX; 3] };
    let done = ToClient::CopyDone { id: u32::MAX, size: [64, 64, 64], solid: u32::MAX };
    assert!(encode(&paste).len() < 64, "a Paste is {} bytes", encode(&paste).len());
    assert!(encode(&copy).len() < 64, "a Copy is {} bytes", encode(&copy).len());
    assert!(encode(&done).len() < 20, "a CopyDone is {} bytes", encode(&done).len());
}

#[test]
fn waypoint_messages_round_trip() {
    let m = ToServer::GoTo { to: EntityId(42) };
    assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    for m in [ToClient::Waypoints(vec![EntityId(3), EntityId(9)]), ToClient::Arrived { at: [12.5, 4.0, -300.0], yaw: 90.0 }] {
        assert_eq!(decode::<ToClient>(&encode(&m)).unwrap(), m);
    }
}

#[test]
fn waypoint_messages_come_after_the_light() {
    // appended to 18 after `ToServer::Paste` (18) and `ToClient::Light` (32): nothing before them moves
    assert_eq!(encode(&ToServer::GoTo { to: EntityId(0) })[0], 19);
    assert_eq!(encode(&ToClient::Waypoints(vec![]))[0], 33);
    assert_eq!(encode(&ToClient::Arrived { at: [0.0; 3], yaw: 0.0 })[0], 34);
}

#[test]
fn a_full_waypoint_list_fits_one_message() {
    let all: Vec<EntityId> = (0..vox_core::wire::MAX_WAYPOINTS as u32).map(|i| EntityId(u32::MAX - i)).collect();
    assert!(encode(&ToClient::Waypoints(all)).len() < 2048);
}

#[test]
fn reserved_players_are_distinct_and_not_the_watchers() {
    assert_eq!(CIRCUIT_PLAYER, u32::MAX - 2);
    assert_eq!(REACTION_PLAYER, u32::MAX - 3);
    assert_eq!(SCRIPT_PLAYER, u32::MAX - 4);
    assert_eq!(WATER_PLAYER, u32::MAX - 5);
    let reserved = [FIRE_PLAYER, CIRCUIT_PLAYER, REACTION_PLAYER, SCRIPT_PLAYER, WATER_PLAYER];
    for (i, a) in reserved.iter().enumerate() {
        assert_ne!(*a, u32::MAX, "u32::MAX is the watchers' number");
        for b in &reserved[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

#[test]
fn far_waypoints_round_trip_come_last_and_fit_one_message() {
    let m = ToServer::GoToFar { name: "Desert".into() };
    assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    assert_eq!(encode(&m)[0], 23);
    let far = ToClient::FarWaypoints(vec![FarWaypoint { name: "Ice Cap".into(), at: [512.5, 40.0, -44_032.5] }]);
    assert_eq!(decode::<ToClient>(&encode(&far)).unwrap(), far);
    assert_eq!(encode(&far)[0], 39);
    // the most a list holds, each with the longest name an entity may have
    let name = "w".repeat(vox_core::entity::MAX_NAME);
    let all = vec![FarWaypoint { name, at: [f32::MAX; 3] }; vox_core::wire::MAX_WAYPOINTS];
    assert!(encode(&ToClient::FarWaypoints(all)).len() < vox_core::wire::MAX_MESSAGE);
}

#[test]
fn a_trip_to_a_planet_comes_last() {
    let m = ToServer::GoWorld { name: "Tempest".into() };
    assert_eq!(decode::<ToServer>(&encode(&m)).unwrap(), m);
    assert_eq!(encode(&m)[0], 25);
}
