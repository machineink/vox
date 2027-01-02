//! Lanternford on the real planet home (data/worlds/home): the landing tile under the station holds
//! the city's middle, where the station's Planet Gate and the Crypt's way out arrive, and the tiles
//! round it lay their parts of the city (its wall stands on tile [37, 154], a tile it does not name).

use std::{path::PathBuf, sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    Chunk, World,
    entity::Component,
    planet::{PlaceShape, Planet},
    terrain::{Tile, tile_id},
    wire::{self, EntityChange, PROTOCOL, ToClient, ToServer, View},
    world::{CHUNK, ChunkKey},
};
use vox_format::level::Level;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn data() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"))
}

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(data().join("blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

fn id(name: &str) -> u16 {
    palette().iter().position(|n| n == name).map(|i| i as u16 + 1).unwrap()
}

/// Home's planet and its places, read from the repository's world folders as the host reads them.
fn home() -> (Arc<Planet>, Vec<(PlaceShape, Arc<Level>)>) {
    let worlds = data().join("worlds");
    let home = Level::read_dir(&worlds.join("home")).unwrap();
    let (planet, places) = home.planet(&worlds).unwrap();
    let places = places.into_iter().map(|(p, l)| (planet.places().iter().find(|s| s.name == p.name).unwrap().clone(), Arc::new(l))).collect();
    (Arc::new(planet), places)
}

async fn serve(planet: Arc<Planet>, at: [i32; 2], places: Vec<(PlaceShape, Arc<Level>)>) -> (Server, String) {
    let tile = Tile::of_planet(&tile_id("home", at), "home", planet).unwrap();
    let mut cfg = Config::new(":memory:", palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.places = places;
    cfg.view_radius_m = 64.0;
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

/// Joins, then stands at `at` and looks round it for a few seconds.
async fn look(url: &str, at: [f32; 3]) -> Seen {
    let (mut ws, _) = connect_async(url).await.unwrap();
    let view = View { centre: ChunkKey([0, 0, 0]), radius: 3, rings: 0, budget_kbps: 0 };
    send(&mut ws, &ToServer::View(view)).await;
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: None, resume: None }).await;
    let mut seen: Option<Seen> = None;
    let mut until = tokio::time::Instant::now() + Duration::from_secs(60);
    let mut ready = false;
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
                let centre = ChunkKey(at.map(|v| (v as i32).div_euclid(CHUNK)));
                send(&mut ws, &ToServer::Pose { at, blob: vec![] }).await;
                send(&mut ws, &ToServer::View(View { centre, ..view })).await;
                until = tokio::time::Instant::now() + Duration::from_secs(6);
            }
            _ => {}
        }
    }
    seen.expect("no welcome")
}

fn portal(entities: &[EntityChange], name: &str) -> Option<[f32; 3]> {
    entities.iter().find_map(|e| match &e.component {
        Some(Component::Portal(p)) if p.name == name => Some(p.at),
        _ => None,
    })
}

/// A point a player can stand at: air at the feet and the head, something solid under them.
fn standable(w: &World, p: [f32; 3]) -> bool {
    let c = p.map(|v| v.floor() as i32);
    w.get([c[0], c[1] - 1, c[2]]) != 0 && w.get(c) == 0 && w.get([c[0], c[1] + 1, c[2]]) == 0
}

/// An arrival point a level's doorway gives in the landing tile's blocks.
fn arrive(level: &str, portal: &str) -> [f32; 3] {
    let text = std::fs::read_to_string(data().join("levels").join(level)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let p = v["world"]["portals"].as_array().unwrap().iter().find(|p| p["name"] == portal).unwrap();
    std::array::from_fn(|i| p["arrive"][i].as_f64().unwrap() as f32)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_landing_tile_holds_lanternfords_square_and_its_arrivals() {
    let (planet, places) = home();
    assert_eq!(places[0].0.name, "lanternford");
    let (server, url) = serve(planet.clone(), [39, 154], places.clone()).await;

    // the station's Planet Gate: you come down into Lantern Square, on its paving
    let down = arrive("orbit.json", "home");
    let j = look(&url, down).await;
    assert_eq!(j.spawn, [0.5, 21.0, 0.5], "a fresh landing tile spawns on the city's streets");
    assert!(standable(&j.world, down), "the Planet Gate's arrival {down:?} is not a place to stand");
    assert_eq!(j.world.get([0, 20, 0]), id("stone_bricks"), "Lantern Square's paving");
    assert_eq!(portal(&j.entities, "station"), Some([0.0, 21.0, 23.0]), "the Station Gate up to orbit");
    // the Crypt's gate stands at the Barrow Stone, and the Crypt's way out lands in front of it
    assert_eq!(portal(&j.entities, "crypt"), Some([-176.0, 21.0, -175.5]), "the Crypt's gate");
    let out = arrive("dungeons/crypt.json", "out");
    let j = look(&url, out).await;
    assert!(standable(&j.world, out), "the Crypt's way out {out:?} is not a place to stand");
    server.shutdown().await;

    // tile [37, 154] is two tiles west: it names no place, but the city's west wall and its
    // Greenwood Gate stand on it (city x -2040..-2032 is its x 8..16)
    let (server, url) = serve(planet, [37, 154], places).await;
    let j = look(&url, [12.0, 21.0, 96.0]).await;
    assert_eq!(j.world.get([10, 30, 96]), id("stone_bricks"), "the city wall on the next tile but one");
    assert_eq!(j.world.get([10, 30, 0]), 0, "the Greenwood Gate's opening");
    assert!(portal(&j.entities, "station").is_none() && portal(&j.entities, "crypt").is_none(), "the landing tile's doorways are not here");
    server.shutdown().await;
}


/// Messages from `ws` for up to `secs` seconds, until `done` holds over them.
async fn until(ws: &mut Ws, secs: f32, done: impl Fn(&[ToClient]) -> bool) -> Vec<ToClient> {
    let mut got = Vec::new();
    let end = tokio::time::Instant::now() + Duration::from_secs_f32(secs);
    while !done(&got) {
        let Ok(Some(Ok(m))) = tokio::time::timeout_at(end, ws.next()).await else { break };
        if let Message::Binary(b) = m {
            got.push(wire::decode(&b).unwrap());
        }
    }
    got
}

/// The agents shown so far in `got`, by name: their ids and where they were last seen (blocks).
fn shown(got: &[ToClient]) -> std::collections::HashMap<String, (u32, [f32; 3])> {
    use vox_core::wire::AgentChange;
    let mut names = std::collections::HashMap::new();
    let mut at = std::collections::HashMap::new();
    for m in got {
        if let ToClient::Agents(v) = m {
            for c in v {
                match c {
                    AgentChange::Appear { id, name, at: a, .. } => {
                        names.insert(*id, name.clone());
                        at.insert(*id, *a);
                    }
                    AgentChange::Move { id, at: a, .. } => {
                        at.insert(*id, *a);
                    }
                    AgentChange::Gone { .. } => {}
                }
            }
        }
    }
    let unit = vox_core::wire::AGENT_UNITS as f32;
    names.into_iter().filter_map(|(id, n)| at.get(&id).map(|a| (n, (id, a.map(|v| v as f32 / unit))))).collect()
}

/// Lanternford's people are agents: a guest by Copper Street may talk to the baker, whose shop asks a
/// guest to sign in; the headmistress, by the Academy's desk, talks too. Every one of them stands on
/// the landing tile's ground where they were placed.
#[tokio::test(flavor = "multi_thread")]
async fn lanternfords_people_talk_and_keep_shop() {
    let (planet, places) = home();
    let (server, url) = serve(planet, [39, 154], places).await;
    let (mut ws, _) = connect_async(&url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Newt".into(), avatar: vec![], token: None, resume: None }).await;
    let mut all = until(&mut ws, 60.0, |g| g.iter().any(|m| matches!(m, ToClient::Ready))).await;
    let placed = all
        .iter()
        .filter_map(|m| match m {
            ToClient::Entities(v) => Some(v.iter().filter(|e| matches!(e.component, Some(Component::Agent(_)))).count()),
            _ => None,
        })
        .sum::<usize>();
    assert!(placed >= 25, "{placed} people on the landing tile");
    // the welcome box where you come down
    send(&mut ws, &ToServer::Pose { at: [0.5, 21.0, 0.5], blob: vec![] }).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    send(&mut ws, &ToServer::Pose { at: [0.5, 21.0, 19.5], blob: vec![] }).await;
    let got = until(&mut ws, 10.0, |g| g.iter().any(|m| matches!(m, ToClient::Notice { text } if text.contains("Welcome to Lanternford")))).await;
    assert!(got.iter().any(|m| matches!(m, ToClient::Notice { text } if text.contains("Welcome to Lanternford"))), "no welcome in the square");
    all.extend(got);

    for (name, near) in [("Bryn the baker", [440.5, 21.0, 310.5]), ("Headmistress Orla", [384.5, 21.0, 60.5])] {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        send(&mut ws, &ToServer::Pose { at: near, blob: vec![] }).await;
        all.extend(until(&mut ws, 4.0, |_| false).await);
        let (id, feet) = *shown(&all).get(name).unwrap_or_else(|| panic!("{name} was never shown"));
        assert!((feet[1] - 21.0).abs() < 0.2, "{name} stands at {feet:?}, not on the floor at 21");
        // a talk starts within 3 m
        send(&mut ws, &ToServer::Pose { at: [feet[0] + 1.5, feet[1], feet[2] + 1.5], blob: vec![] }).await;
        tokio::time::sleep(Duration::from_millis(600)).await;
        send(&mut ws, &ToServer::Talk { agent: id }).await;
        let got = until(&mut ws, 5.0, |g| g.iter().any(|m| matches!(m, ToClient::Dialogue { .. }))).await;
        let (line, choices) = got
            .iter()
            .find_map(|m| match m {
                ToClient::Dialogue { line, choices, .. } => Some((line.clone(), choices.clone())),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name} said nothing"));
        if name == "Bryn the baker" {
            assert!(line.contains("loaves"), "{line}");
            assert_eq!(choices[0], "Let's trade.");
            tokio::time::sleep(Duration::from_millis(600)).await;
            send(&mut ws, &ToServer::Choose { agent: id, choice: 0 }).await;
            let got = until(&mut ws, 5.0, |g| g.iter().any(|m| matches!(m, ToClient::Dialogue { .. }))).await;
            assert!(
                got.iter().any(|m| matches!(m, ToClient::Dialogue { line, .. } if line.contains("Sign in to buy"))),
                "the baker's shop did not open for a guest"
            );
        } else {
            assert!(line.contains("Academy of First Steps"), "{line}");
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
        send(&mut ws, &ToServer::TalkEnd { agent: id }).await;
    }
    server.shutdown().await;
}
