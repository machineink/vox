//! Waypoints on a planet (docs/design/waypoints.md, "On the planet"): a place's waypoint reaches its
//! tile, what an account found is kept for every tile of the planet, and a trip to another tile's
//! waypoint goes as a crossing does. No socket: messages go through `message`.

use std::sync::Arc;

use crate::world::*;
use vox_core::entity::FarWaypoint;
use vox_core::planet::{Params, PlaceShape, Planet};
use vox_core::terrain::{TILE, Tile, tile_id};
use vox_format::level::Level;

const SIZE: [i32; 2] = [4, 3];
/// The two tiles: A, and B east of it.
const A: [i32; 2] = [1, 1];
const B: [i32; 2] = [2, 1];
/// Where each place stands on its tile (blocks), and its waypoint in the place's own frame.
const PLACE_AT: [i32; 3] = [40, 30, -20];
const WAY_AT: [f32; 3] = [0.5, 0.0, 4.5];

/// A shrine's level: a slab, and a waypoint called `name` (none when `name` is None).
fn shrine(name: Option<&str>) -> Arc<Level> {
    let ways = name.map_or(String::new(), |n| format!(r#""waypoints": [{{ "name": "{n}", "at": [0.5, 0, 4.5], "yaw": 90 }}]"#));
    let json = format!(r#"{{ "world": {{ {ways} }}, "boxes": [ {{ "block": "stone", "from": [-8, -1, -8], "to": [7, -1, 7] }} ] }}"#);
    Arc::new(Level::from_json(&json, &["grass".to_string(), "stone".to_string()]).unwrap())
}

fn shape(name: &str, tile: [i32; 2]) -> PlaceShape {
    PlaceShape { name: name.into(), tile, at: PLACE_AT, lo: [-8, -8], hi: [8, 8], floor: -1, blend: 16, biome: "meadow".into() }
}

/// A fresh folder for this test's tiles, `<dir>/atlas-earth/`, as vox-host keeps a planet's.
fn tiles_dir(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vox-planet-waypoints-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let tiles = dir.join("atlas-earth");
    std::fs::create_dir_all(&tiles).unwrap();
    tiles
}

fn open_tile(planet: &Arc<Planet>, tiles: &std::path::Path, at: [i32; 2], places: Vec<(PlaceShape, Arc<Level>)>) -> WorldState {
    let db = tiles.join(format!("{}-{}.db", at[0], at[1]));
    let mut c = Config::new(db.to_str().unwrap(), vec!["grass".into(), "stone".into()]);
    c.name = tile_id("earth", at);
    c.tile = Some(Tile::of_planet(&c.name, "earth", planet.clone()).unwrap());
    c.tile_dir = Some(tiles.to_path_buf());
    c.places = places;
    c.trust_moves = true;
    WorldState::open(c).unwrap()
}

/// Where a place's waypoint is on its tile.
fn way_on_tile() -> [f32; 3] {
    std::array::from_fn(|i| WAY_AT[i] + PLACE_AT[i] as f32)
}

fn join(s: &mut WorldState, conn: u64, account: Option<u64>, at: [f32; 3]) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel(16_384);
    s.join(conn, tx, PROTOCOL, format!("P{conn}"), vec![], account, Some(at), None);
    rx
}

fn received(rx: &mut mpsc::Receiver<Message>) -> Vec<ToClient> {
    let mut out = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

fn far_list(got: &[ToClient]) -> Option<Vec<FarWaypoint>> {
    got.iter().rev().find_map(|m| match m {
        ToClient::FarWaypoints(v) => Some(v.clone()),
        _ => None,
    })
}

fn pose(s: &mut WorldState, conn: u64, at: [f32; 3]) {
    s.players.get_mut(&conn).unwrap().found.checked = f64::NEG_INFINITY;
    s.message(conn, ToServer::Pose { at, blob: vec![] });
}

fn waypoint_named<'a>(s: &'a WorldState, name: &str) -> Option<(EntityId, &'a vox_core::entity::Waypoint)> {
    s.entities.map.iter().find_map(|(id, (_, c))| match c {
        Component::Waypoint(w) if w.name == name => Some((*id, w)),
        _ => None,
    })
}

#[test]
fn a_waypoint_found_on_one_tile_is_a_trip_from_another() {
    let planet = Arc::new(Planet::new(7, SIZE, Params::default()).unwrap());
    let tiles = tiles_dir("trip");
    let places = vec![(shape("way-a", A), shrine(Some("Alpha"))), (shape("way-b", B), shrine(Some("Beta")))];

    // tile A holds Alpha where its place puts it, and not Beta
    let mut a = open_tile(&planet, &tiles, A, places.clone());
    let (_, alpha) = waypoint_named(&a, "Alpha").expect("the place's waypoint is on its tile");
    assert_eq!(alpha.at, way_on_tile());
    assert!(waypoint_named(&a, "Beta").is_none(), "another tile's waypoint is not here");
    let mut rx = join(&mut a, 1, Some(7), [0.5, 30.0, 0.5]);
    assert_eq!(far_list(&received(&mut rx)), Some(vec![]), "a planet's tile tells the far list, empty at first");
    pose(&mut a, 1, way_on_tile());
    received(&mut rx);
    drop(a);

    // on tile B, Alpha is a destination, placed a tile west of here
    let mut b = open_tile(&planet, &tiles, B, places.clone());
    let mut rx = join(&mut b, 1, Some(7), [0.5, 30.0, 0.5]);
    let at = way_on_tile();
    let want = FarWaypoint { name: "Alpha".into(), at: [at[0] - TILE as f32, at[1], at[2]] };
    assert_eq!(far_list(&received(&mut rx)), Some(vec![want]));
    let travel = |got: &[ToClient]| {
        got.iter().find_map(|m| match m {
            ToClient::Travel { url, arrive, motion, .. } => Some((url.clone(), *arrive, motion.yaw)),
            _ => None,
        })
    };

    // away from a waypoint, the spawn jump long past: no trip
    b.players.get_mut(&1).unwrap().joined_at -= vox_core::travel::SPAWN_JUMP_S + 1.0;
    b.message(1, ToServer::GoToFar { name: "Alpha".into() });
    assert_eq!(travel(&received(&mut rx)), None, "not at a waypoint");
    // at Beta (found by standing there): to Alpha, by way of tile A's address
    pose(&mut b, 1, way_on_tile());
    received(&mut rx);
    b.message(1, ToServer::GoToFar { name: "Alpha".into() });
    let (url, arrive, yaw) = travel(&received(&mut rx)).expect("a trip to the other tile");
    assert_eq!(url, format!("/w/{}/ws", tile_id("earth", A)));
    assert_eq!(arrive, way_on_tile());
    // yaw 90 (the camera looks -x) is the body facing -x: forward (sin, cos) = (-1, 0)
    assert!((yaw.sin() + 1.0).abs() < 1e-5 && yaw.cos().abs() < 1e-5, "{yaw}");

    // Beta is here, so it is no far trip; a name no place has is none; another account found nothing
    b.message(1, ToServer::GoToFar { name: "Beta".into() });
    b.message(1, ToServer::GoToFar { name: "Gamma".into() });
    assert_eq!(travel(&received(&mut rx)), None);
    let mut other = join(&mut b, 2, Some(8), way_on_tile());
    assert_eq!(far_list(&received(&mut other)), Some(vec![]));
    pose(&mut b, 2, way_on_tile());
    b.message(2, ToServer::GoToFar { name: "Alpha".into() });
    assert_eq!(travel(&received(&mut other)), None, "account 8 never found Alpha");
}

#[test]
fn a_place_given_a_waypoint_later_puts_it_on_a_tile_made_before() {
    let planet = Arc::new(Planet::new(7, SIZE, Params::default()).unwrap());
    let tiles = tiles_dir("later");
    drop(open_tile(&planet, &tiles, A, vec![(shape("way-a", A), shrine(None))]));
    let s = open_tile(&planet, &tiles, A, vec![(shape("way-a", A), shrine(Some("Alpha")))]);
    let (id, _) = waypoint_named(&s, "Alpha").expect("put at the next open");
    drop(s);
    // and opened again, the same entity: who found it keeps it
    let s = open_tile(&planet, &tiles, A, vec![(shape("way-a", A), shrine(Some("Alpha")))]);
    assert_eq!(waypoint_named(&s, "Alpha").map(|(i, _)| i), Some(id));
    assert_eq!(s.entities.map.values().filter(|(_, c)| matches!(c, Component::Waypoint(_))).count(), 1);
}
