//! A place wider than its planet tile (ADR 0008 decision 5, amended for Lanternford, the city on
//! home, which is four tiles across): every tile its footprint reaches lays its part of it, the same
//! blocks on both sides of a seam, and each of its entities is held once, by the tile it stands on.

use std::{sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    Chunk, World,
    entity::Component,
    planet::{Params, PlaceShape, Planet},
    terrain::{Tile, tile_id},
    wire::{self, EntityChange, PROTOCOL, ToClient, ToServer, View},
    world::{CHUNK, ChunkKey},
};
use vox_format::level::Level;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A slab of stone 201 blocks long under the place's origin, a block of planks at each end, and a
/// doorway at each end: `west` at the origin, `east` 200 blocks east of it.
const LEVEL: &str = r#"{ "world": { "portals": [
        { "name": "west", "at": [0, 0, 1], "level": "limbo", "url": ":7781", "arrive": [0, 0, 0] },
        { "name": "east", "at": [200, 0, 1], "level": "limbo", "url": ":7781", "arrive": [0, 0, 0] } ] },
    "boxes": [ { "block": "stone", "from": [0, -1, -2], "to": [200, -1, 2] },
               { "block": "planks", "from": [0, 0, 0], "to": [0, 0, 0] },
               { "block": "planks", "from": [200, 0, 0], "to": [200, 0, 0] } ] }"#;

/// The place's origin, 400 blocks east of tile [1, 1]'s middle: its east end (x 600 in that tile's
/// frame) lies past the tile's edge at 512, at x -424 in tile [2, 1]'s frame.
const AT_X: i32 = 400;

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

fn id(name: &str) -> u16 {
    palette().iter().position(|n| n == name).map(|i| i as u16 + 1).unwrap()
}

/// The place on tile [1, 1], at height `y`, its footprint the level's chunks (as `Level::planet`
/// makes it: whole chunks from the origin), and the planet with it laid.
fn planet_with_place() -> (Arc<Planet>, PlaceShape, Arc<Level>) {
    let plain = Planet::new(7, [4, 3], Params::default()).unwrap();
    let tile = Tile::of_planet(&tile_id("earth", [1, 1]), "earth", Arc::new(plain.clone())).unwrap();
    let y = tile.height(AT_X, 0);
    let shape = PlaceShape {
        name: "long".into(),
        tile: [1, 1],
        at: [AT_X, y, 0],
        lo: [0, -CHUNK],
        hi: [7 * CHUNK, CHUNK],
        floor: -1,
        blend: 16,
        biome: "meadow".into(),
    };
    let mut laid = plain;
    laid.set_places(vec![shape.clone()]).unwrap();
    let level = Arc::new(Level::from_json(LEVEL, &palette()).unwrap());
    (Arc::new(laid), shape, level)
}

async fn serve(planet: Arc<Planet>, at: [i32; 2], places: Vec<(PlaceShape, Arc<Level>)>) -> (Server, String) {
    let tile = Tile::of_planet(&tile_id("earth", at), "earth", planet).unwrap();
    let mut cfg = Config::new(":memory:", palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.places = places;
    cfg.view_radius_m = 32.0;
    cfg.trust_moves = true;
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    let server = Server::start(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url)
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

struct Seen {
    world: World,
    spawn: [f32; 3],
    entities: Vec<EntityChange>,
}

/// Joins, then looks round chunk `centre` (a join's own view is the spawn's) for a few seconds:
/// the chunks it is sent, its spawn, and the entities.
async fn look(url: &str, centre: ChunkKey) -> Seen {
    let (mut ws, _) = connect_async(url).await.unwrap();
    let view = View { centre: ChunkKey([0, 0, 0]), radius: 2, rings: 0, budget_kbps: 0 };
    send(&mut ws, &ToServer::View(view)).await;
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: None, resume: None }).await;
    let mut seen: Option<Seen> = None;
    let mut ready = false;
    let mut until = tokio::time::Instant::now() + Duration::from_secs(20);
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
        let Message::Binary(b) = m else { continue };
        match wire::decode(&b).unwrap() {
            ToClient::Welcome { bounds, palette, spawn, .. } => {
                seen = Some(Seen { world: World::new(bounds, palette.len() as u16), spawn, entities: Vec::new() });
            }
            ToClient::Chunk { key, version, data } => {
                if let Some(s) = seen.as_mut() {
                    s.world.put_chunk(key, Chunk::decode(&data, version).unwrap());
                }
            }
            ToClient::Entities(batch) => {
                if let Some(s) = seen.as_mut() {
                    s.entities.extend(batch);
                }
            }
            ToClient::Ready if !ready => {
                ready = true;
                // stand there and look round it: the server streams by the view
                let c = centre.0.map(|v| (v * CHUNK + CHUNK / 2) as f32);
                send(&mut ws, &ToServer::Pose { at: c, blob: vec![] }).await;
                send(&mut ws, &ToServer::View(View { centre, ..view })).await;
                until = tokio::time::Instant::now() + Duration::from_secs(4);
            }
            _ => {}
        }
    }
    seen.expect("no welcome")
}

fn portals(entities: &[EntityChange]) -> Vec<(String, [f32; 3])> {
    let mut out: Vec<_> = entities
        .iter()
        .filter_map(|e| match &e.component {
            Some(Component::Portal(p)) => Some((p.name.clone(), p.at)),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_wider_than_its_tile_is_laid_by_each_tile_it_reaches() {
    let (planet, shape, level) = planet_with_place();
    let y = shape.at[1];
    let places = vec![(shape.clone(), level.clone())];
    let (a, a_url) = serve(planet.clone(), [1, 1], places.clone()).await;
    let (b, b_url) = serve(planet.clone(), [2, 1], places).await;
    let (stone, planks) = (id("stone"), id("planks"));

    // tile [1, 1] holds the origin: the west end, and its slab as far as its own edge
    let here = look(&a_url, ChunkKey([AT_X.div_euclid(CHUNK), y.div_euclid(CHUNK), 0])).await;
    assert_eq!(here.world.get([AT_X, y, 0]), planks, "the west planks on the place's own tile");
    assert_eq!(here.world.get([AT_X + 50, y - 1, 0]), stone, "the slab on the place's own tile");
    assert_eq!(here.spawn, [AT_X as f32 + 0.5, y as f32, 0.5], "the spawn is on the place's floor");
    assert_eq!(portals(&here.entities), vec![("west".to_string(), [AT_X as f32, y as f32, 1.0])], "only the west doorway stands on [1, 1]");

    // tile [2, 1] lays the part past the seam, in its own frame (1024 blocks west of [1, 1]'s), and
    // holds the east doorway, which stands on it
    let east_x = AT_X + 200 - 1024;
    let there = look(&b_url, ChunkKey([east_x.div_euclid(CHUNK), y.div_euclid(CHUNK), 0])).await;
    assert_eq!(there.world.get([east_x, y, 0]), planks, "the east planks on the next tile");
    assert_eq!(there.world.get([east_x - 20, y - 1, 0]), stone, "the slab goes on past the seam");
    assert_eq!(there.world.get([-512, y - 1, 0]), stone, "the slab at the next tile's west edge");
    assert_eq!(portals(&there.entities), vec![("east".to_string(), [east_x as f32, y as f32, 1.0])], "only the east doorway stands on [2, 1]");
    assert_ne!(there.spawn[0], AT_X as f32 + 0.5, "the next tile does not spawn on a place it does not hold");

    // the same blocks either side of the seam: [1, 1]'s last column (511) and [2, 1]'s first (-512)
    // are both the slab, and [1, 1] lays nothing of the place past its own bounds into its world
    let edge = look(&a_url, ChunkKey([15, y.div_euclid(CHUNK), 0])).await;
    assert_eq!(edge.world.get([511, y - 1, 0]), stone, "the slab at [1, 1]'s east edge");
    a.shutdown().await;
    b.shutdown().await;
}

/// A database file for this test, removed first (and its write-ahead log).
fn db_path(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-wide-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", p.display()));
    }
    p.to_str().unwrap().to_string()
}

async fn serve_db(planet: Arc<Planet>, db: &str, places: Vec<(PlaceShape, Arc<Level>)>) -> (Server, String) {
    let tile = Tile::of_planet(&tile_id("earth", [1, 1]), "earth", planet).unwrap();
    let mut cfg = Config::new(db, palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.places = places;
    cfg.view_radius_m = 32.0;
    cfg.trust_moves = true;
    cfg.editors_all = true;
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    let server = Server::start(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url)
}

/// Joins, stands beside each of `cells` and sets `block` there, waiting for each edit to be taken.
async fn edit(url: &str, cells: &[[i32; 3]], block: u16) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Bea".into(), avatar: vec![], token: None, resume: None }).await;
    for (i, cell) in cells.iter().enumerate() {
        send(&mut ws, &ToServer::Pose { at: [cell[0] as f32 + 2.5, cell[1] as f32, cell[2] as f32 + 0.5], blob: vec![] }).await;
        send(&mut ws, &ToServer::Edit { id: i as u32 + 1, cell: *cell, block }).await;
        loop {
            let m = tokio::time::timeout(Duration::from_secs(20), ws.next()).await.expect("no answer").unwrap().unwrap();
            let Message::Binary(b) = m else { continue };
            match wire::decode(&b).unwrap() {
                ToClient::Edits(v) if v.iter().any(|a| a.cell == *cell) => break,
                ToClient::Refused { why, .. } => panic!("the edit at {cell:?} was refused: {why:?}"),
                _ => {}
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tile_whose_places_change_lays_them_afresh_and_keeps_edits_elsewhere() {
    let (planet, shape, level) = planet_with_place();
    let y = shape.at[1];
    let gold = id("gold_block");
    let db = db_path("changed.db");
    // an edit on the place (on its slab) and one well away from it
    let (on, off) = ([AT_X + 40, y, 0], [-300, y + 40, 0]);
    let (server, url) = serve_db(planet.clone(), &db, vec![(shape.clone(), level.clone())]).await;
    edit(&url, &[on, off], gold).await;
    server.shutdown().await;

    // the same place again: nothing changes, the edits stay
    let (server, url) = serve_db(planet.clone(), &db, vec![(shape.clone(), level.clone())]).await;
    let j = look(&url, ChunkKey([on[0].div_euclid(CHUNK), y.div_euclid(CHUNK), 0])).await;
    assert_eq!(j.world.get(on), gold, "the edit on the place is kept while the place is the same");
    assert_eq!(portals(&j.entities).len(), 1);
    server.shutdown().await;

    // the place is renamed and moves a block (its mark changes): the edit on it goes, the one away
    // from it stays, and its doorway is there once, at its new place
    let mut moved = shape.clone();
    moved.name = "longer".into();
    moved.at[2] = 1;
    let mut laid = Planet::new(7, [4, 3], Params::default()).unwrap();
    laid.set_places(vec![moved.clone()]).unwrap();
    let planet = Arc::new(laid);
    let (server, url) = serve_db(planet.clone(), &db, vec![(moved, level.clone())]).await;
    let j = look(&url, ChunkKey([on[0].div_euclid(CHUNK), y.div_euclid(CHUNK), 0])).await;
    assert_ne!(j.world.get(on), gold, "the edit under the changed place is gone");
    assert_eq!(portals(&j.entities), vec![("west".to_string(), [AT_X as f32, y as f32, 2.0])], "the doorway, once, moved");
    server.shutdown().await;
    let (server, url) = serve_db(planet, &db, vec![]).await;
    let j = look(&url, ChunkKey([off[0].div_euclid(CHUNK), off[1].div_euclid(CHUNK), 0])).await;
    assert_eq!(j.world.get(off), gold, "the edit away from the place is kept");
    server.shutdown().await;
}
