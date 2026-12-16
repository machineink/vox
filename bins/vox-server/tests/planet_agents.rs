//! A planet's places bring their agents to its tile, once: on the tile's first open, or on the first
//! open after a place gains agents. An agent an editor removes is not put back. Over real
//! WebSockets, with the harness of tests/planet.rs.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    agent::Agent,
    entity::{Component, EntityId},
    planet::{Params, PlaceShape, Planet},
    terrain::{Tile, tile_id},
    wire::{self, EntityChange, PROTOCOL, ToClient, ToServer},
};
use vox_format::level::{AgentFiles, Level};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SIZE: [i32; 2] = [4, 3];

/// A doorway and a slab, as in tests/planet.rs.
const LEVEL: &str = r#"{ "world": { "portals": [
        { "name": "door", "at": [1, 0, 1], "level": "limbo", "url": ":7781", "arrive": [0, 0, 0] } ] },
    "boxes": [ { "block": "stone", "from": [-2, -1, -2], "to": [2, -1, 2] },
               { "block": "planks", "from": [0, 0, 0], "to": [0, 1, 0] } ] }"#;

/// The walker profile and the wander brain, as `agents/mod.rs`'s tests have them.
const WALKER: &str = r#"{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": { "burnable": 1.2 },
  "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }"#;
const WANDER: &str = r#"{"brain":"wander","version":1,"root":{"wander":4}}"#;
/// The villager def alone (`agents/mod.rs`'s DEFS without its other two agents).
const DEFS: &str = r#"{"version":1,"agents":[{"id":"villager","name":"Villager","look":"none",
  "profile":"walker","brain":"wander","speed":1.5}]}"#;

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

fn tile_of(planet: &Arc<Planet>, at: [i32; 2]) -> Tile {
    Tile::of_planet(&tile_id("earth", at), "earth", planet.clone()).unwrap()
}

/// A place on tile `[1, 1]` named `name`, its origin at `at`.
fn place_shape(name: &str, at: [i32; 3]) -> PlaceShape {
    PlaceShape {
        name: name.into(),
        tile: [1, 1],
        at,
        lo: [-8, -8],
        hi: [8, 8],
        floor: -1,
        blend: 16,
        biome: "meadow".into(),
    }
}

/// The villager's agent files, its def named `name` (a different name is a different text).
fn villager_files(name: &str) -> AgentFiles {
    let mut s = BTreeMap::new();
    s.insert("agents/defs.json".to_string(), DEFS.replace("Villager", name));
    s.insert("agents/brains/wander.json".to_string(), WANDER.to_string());
    s.insert("agents/profiles/walker.json".to_string(), WALKER.to_string());
    AgentFiles::from_sources(s).expect("the agent files parse")
}

/// A place's level: the doorway and slab, and, when given agent files, one villager placed at
/// (2, 0, 3) in its own folder with those files.
fn place_level(files: Option<AgentFiles>) -> Level {
    let mut level = Level::from_json(LEVEL, &palette()).unwrap();
    if let Some(files) = files {
        level.file.entities.push(Component::Agent(Agent { def: "villager".into(), home: [2.0, 0.0, 3.0], leash_m: 8.0, params: "{}".into() }));
        level.agents = files;
    }
    level
}

/// A database file for this test, removed first (and its write-ahead log).
fn db_path(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("vox-planet-agents-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", p.display()));
    }
    p.to_str().unwrap().to_string()
}

/// The marks (meta rows `place_agents:...`) saved in `db`.
fn marks(db: &str) -> Vec<String> {
    let conn = rusqlite::Connection::open(db).unwrap();
    let mut q = conn.prepare("SELECT key FROM meta WHERE key LIKE 'place_agents:%' ORDER BY key").unwrap();
    q.query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
}

fn config(db: &str, tile: Tile, places: Vec<(PlaceShape, Arc<Level>)>) -> Config {
    let mut cfg = Config::new(db, palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.places = places;
    // guests may edit, as in local play; no snow, wet ground or fire changes a chunk on its own
    cfg.editors_all = true;
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    cfg
}

/// A server for `tile` with `places`, saved to the file `db`.
async fn start(db: &str, tile: Tile, places: Vec<(PlaceShape, Arc<Level>)>) -> (Server, String) {
    let server = Server::start(config(db, tile, places)).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url)
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

async fn recv(ws: &mut Ws) -> ToClient {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(20), ws.next()).await.expect("timed out").unwrap().unwrap();
        if let Message::Binary(b) = m {
            return wire::decode(&b).unwrap();
        }
    }
}

struct Joined {
    ws: Ws,
    /// the entities the welcome streams, in order
    entities: Vec<EntityChange>,
}

/// Joins as a guest and reads the entities up to the end of the stream.
async fn join(url: &str) -> Joined {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Gus".into(), avatar: vec![], token: None, resume: None }).await;
    let ToClient::Welcome { .. } = recv(&mut ws).await else { panic!("no welcome") };
    let mut entities = Vec::new();
    loop {
        match recv(&mut ws).await {
            ToClient::Entities(batch) => entities.extend(batch),
            ToClient::Ready => break,
            _ => {}
        }
    }
    Joined { ws, entities }
}

/// How many `Agents` messages with a change come in `within`.
async fn agent_messages_within(ws: &mut Ws, within: Duration) -> usize {
    let mut n = 0;
    let until = tokio::time::Instant::now() + within;
    loop {
        match tokio::time::timeout_at(until, ws.next()).await {
            Err(_) | Ok(None) => return n,
            Ok(Some(Ok(Message::Binary(b)))) => {
                if let ToClient::Agents(list) = wire::decode(&b).unwrap()
                    && !list.is_empty()
                {
                    n += 1;
                }
            }
            Ok(Some(_)) => {}
        }
    }
}

/// The placed agents in the entities a player was streamed: each entity's id and agent.
fn placed_agents(j: &Joined) -> Vec<(EntityId, Agent)> {
    j.entities
        .iter()
        .filter_map(|e| match &e.component {
            Some(Component::Agent(a)) => Some((e.entity, a.clone())),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_that_gains_agents_puts_them_on_its_tile_once() {
    let plain = Arc::new(Planet::new(7, SIZE, Params::default()).unwrap());
    let h = tile_of(&plain, [1, 1]).height(0, 0);
    let shape = place_shape("hall", [0, h, 0]);
    let mut laid = (*plain).clone();
    laid.set_places(vec![shape.clone()]).unwrap();
    let tile = tile_of(&Arc::new(laid), [1, 1]);
    let db = db_path("once.db");

    // (a) the tile opens while its place has no agents: nothing is put, and no mark is written
    let (server, _) = start(&db, tile.clone(), vec![(shape.clone(), Arc::new(place_level(None)))]).await;
    server.shutdown().await;
    assert!(marks(&db).is_empty(), "a place with no agents has no mark");

    // the place gains a villager and its files; the tile made before that gets the villager once
    let with_agent = Arc::new(place_level(Some(villager_files("Villager"))));
    let (server, url) = start(&db, tile.clone(), vec![(shape.clone(), with_agent.clone())]).await;
    let mut j = join(&url).await;
    let agents = placed_agents(&j);
    assert_eq!(agents.len(), 1, "the place's villager is on the tile, once");
    assert_eq!(agents[0].1.home, [2.0, h as f32, 3.0], "its home is moved by the place's origin");
    // the tile has the place's agent files: the villager runs and is sent to the player
    assert!(agent_messages_within(&mut j.ws, Duration::from_secs(5)).await > 0, "the villager is sent");
    server.shutdown().await;
    assert_eq!(marks(&db), vec!["place_agents:hall".to_string()], "the place is marked");

    // (a, again) a later open puts no second villager
    let (server, url) = start(&db, tile.clone(), vec![(shape.clone(), with_agent.clone())]).await;
    j = join(&url).await;
    assert_eq!(placed_agents(&j).len(), 1, "still one villager after another open");
    server.shutdown().await;

    // (b) an editor removes the villager: a reopened tile does not put it back
    let (server, url) = start(&db, tile.clone(), vec![(shape.clone(), with_agent.clone())]).await;
    let mut j = join(&url).await;
    let (id, agent) = placed_agents(&j).remove(0);
    // an edit is reached from where the player stands: stand by the villager first
    send(&mut j.ws, &ToServer::Pose { at: agent.home, blob: vec![] }).await;
    // `expect` is the seq of the last change the editor saw (the streamed one)
    let expect = j.entities.iter().rev().find(|c| c.entity == id).map(|c| c.seq);
    send(&mut j.ws, &ToServer::Remove { id: 1, entity: id, expect }).await;
    loop {
        match recv(&mut j.ws).await {
            ToClient::Entities(batch) if batch.iter().any(|c| c.entity == id && c.component.is_none()) => break,
            ToClient::EntityRefused { why, .. } => panic!("the removal was refused: {why:?}"),
            _ => {}
        }
    }
    server.shutdown().await;
    let (server, url) = start(&db, tile, vec![(shape, with_agent)]).await;
    let j = join(&url).await;
    assert!(placed_agents(&j).is_empty(), "the removed villager is not put back");
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn places_whose_agent_files_clash_give_the_tile_no_agent_files() {
    let plain = Arc::new(Planet::new(7, SIZE, Params::default()).unwrap());
    let h = tile_of(&plain, [1, 1]).height(0, 0);
    let hall = place_shape("hall", [0, h, 0]);
    let annex = place_shape("annex", [40, h, 0]);
    let mut laid = (*plain).clone();
    laid.set_places(vec![hall.clone(), annex.clone()]).unwrap();
    let tile = tile_of(&Arc::new(laid), [1, 1]);
    let db = db_path("clash.db");

    // the two places name their villager's def differently under one path (agents/defs.json)
    let places = vec![
        (hall, Arc::new(place_level(Some(villager_files("Villager"))))),
        (annex, Arc::new(place_level(Some(villager_files("Crier"))))),
    ];
    let (server, url) = start(&db, tile, places).await;
    let mut j = join(&url).await;
    // the tile opens, and both villagers are on it as entities
    assert_eq!(placed_agents(&j).len(), 2, "both places' villagers are on the tile");
    // with no agent files the tile runs no agents: no Agents message with a change comes in 2 s
    // (the positive control, the same wait seeing the villager, is in the test above)
    let agent_messages = agent_messages_within(&mut j.ws, Duration::from_secs(2)).await;
    assert_eq!(agent_messages, 0, "no agent is sent: the tile has no agent files");
    server.shutdown().await;
}
