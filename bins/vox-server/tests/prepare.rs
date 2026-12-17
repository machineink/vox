//! Preparing a crossing (ADR 0004 decision 1), over a real socket: a `Prepare` reaches the client
//! as the world sends it, and a watcher is sent the chunks round its view.
//!
//! When a player is told (about three seconds out, once per 15 s, not while standing still, not
//! from two poses a millisecond apart) is checked in `src/world/tests/prepare.rs`, on a clock the
//! test steps. Nothing here may depend on how fast this machine runs: these tests wait for a
//! message, with a limit that only says when to give up.

use std::{
    f32::consts::PI,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    travel::Frame,
    wire::{self, PROTOCOL, ToClient, ToServer, View},
    world::ChunkKey,
};
use vox_server::{
    Config, Server,
    doors::{Way, Ways},
};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A walker's pace: 3.2 m/s, a pose every 0.1 s, so 0.32 m (1.28 blocks) a pose.
const POSE_STEP: f32 = vox_core::in_blocks(0.32);

/// One doorway, two blocks from the spawn's line: "sea", to a world on this host.
const PORTAL_LEVEL: &str = r#"{ "world": { "sky": "void", "portals": [
    {"name": "sea", "at": [0.5, 0, 2.0], "axis": "z", "size": [4, 6], "level": "sea", "url": "/w/sea/ws", "arrive": [0, 0, 11.5], "yaw": 0}
  ] }, "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

/// The spawn's grass, and a stone patch 200 blocks east (chunks 5 to 7), for a view that is not at the spawn.
const FAR_LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [
  { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] },
  { "block": "stone", "from": [190, -1, -16], "to": [230, -1, 16] } ] }"#;

/// A host for the test: worlds by name, and which were woken.
#[derive(Default)]
struct Host {
    worlds: Mutex<std::collections::HashMap<String, Way>>,
    woken: Mutex<Vec<String>>,
}

impl Ways for Host {
    fn way(&self, name: &str) -> Way {
        *self.worlds.lock().unwrap_or_else(|e| e.into_inner()).get(name).unwrap_or(&Way::Absent)
    }
    fn wake(&self, name: &str) {
        self.woken.lock().unwrap_or_else(|e| e.into_inner()).push(name.to_string());
        self.worlds.lock().unwrap_or_else(|e| e.into_inner()).insert(name.to_string(), Way::Starting);
    }
}

fn config(name: &str, level: &str) -> Config {
    let mut c = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    c.name = name.into();
    c.seed = Some(level.into());
    c.trust_moves = true;
    c
}

async fn serve(c: Config) -> (Server, String) {
    let server = Server::start(c).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", l.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (server, url)
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// Say hello as a guest and wait until the world is all here.
async fn join(url: &str) -> Ws {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: None, resume: None }).await;
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("no ready").unwrap().unwrap();
        if let Message::Binary(b) = m && matches!(wire::decode(&b).unwrap(), ToClient::Ready) {
            return ws;
        }
    }
}

/// The poses of a walk from `a` to `b` at a walker's pace, `a` left out.
fn walk(poses: &mut Vec<[f32; 3]>, a: [f32; 3], b: [f32; 3]) {
    let len = (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f32>().sqrt();
    let n = (len / POSE_STEP).round().max(1.0) as usize;
    for k in 1..=n {
        let t = k as f32 / n as f32;
        poses.push(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
    }
}

/// A `Prepare`'s url, ticket and frame.
type Prepare = (String, Option<String>, Frame);

/// Walks `poses` round and round, one every 100 ms, until a `Prepare` comes; None if none has
/// come by `limit`. The pace only has to look like a walk to the world: a slow machine makes the
/// wait longer, not the answer different.
async fn walk_until_prepared(ws: &mut Ws, poses: &[[f32; 3]], limit: Duration) -> Option<Prepare> {
    let give_up = tokio::time::Instant::now() + limit;
    for at in poses.iter().cycle() {
        if tokio::time::Instant::now() >= give_up {
            return None;
        }
        send(ws, &ToServer::Pose { at: *at, blob: vec![] }).await;
        let until = tokio::time::Instant::now() + Duration::from_millis(100);
        while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
            if let Message::Binary(b) = m
                && let ToClient::Prepare { url, ticket, frame, .. } = wire::decode(&b).unwrap()
            {
                return Some((url, ticket, frame));
            }
        }
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
async fn a_walker_by_a_doorway_is_sent_its_prepare_and_the_destination_is_woken() {
    let host = Arc::new(Host::default());
    host.worlds.lock().unwrap().insert("sea".into(), Way::Stopped);
    let mut c = config("void", PORTAL_LEVEL);
    c.ways = Some(host.clone());
    let (_s, url) = serve(c).await;
    let mut ws = join(&url).await;
    // to and fro between 30 and 10 blocks from the doorway's plane: under 3 s out at a walk all the
    // way, so any check that finds them walking towards it tells them, whenever it runs
    let (a, b) = ([0.5, 0.0, -28.0], [0.5, 0.0, -8.0]);
    let mut poses = vec![a];
    walk(&mut poses, a, b);
    walk(&mut poses, b, a);
    let (to, ticket, frame) = walk_until_prepared(&mut ws, &poses, Duration::from_secs(60)).await.expect("no prepare in a minute of walking at the doorway");
    assert_eq!(to, "/w/sea/ws");
    assert_eq!(ticket, None, "a prepare has no ticket");
    // the frame the doorway's carry makes from the south side: turned half round, and the
    // arrival point 11.5 blocks past the sill, from the sill's own point
    assert!((frame.turn + PI).abs() < 1e-3, "turn {}", frame.turn);
    assert!((frame.offset[0] - 0.5).abs() < 1e-2 && frame.offset[1].abs() < 1e-2 && (frame.offset[2] - 13.5).abs() < 1e-2, "offset {:?}", frame.offset);
    // the stopped destination is woken (here by the doorway check, which looks from 24 m, or by the prepare)
    assert_eq!(host.woken.lock().unwrap().as_slice(), ["sea".to_string()]);
}

/// The chunk keys a watcher is sent before its `Ready`.
async fn watched_chunks(ws: &mut Ws) -> Vec<ChunkKey> {
    let mut keys = Vec::new();
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("no ready").unwrap().unwrap();
        if let Message::Binary(b) = m {
            match wire::decode(&b).unwrap() {
                ToClient::Chunk { key, .. } => keys.push(key),
                ToClient::Ready => return keys,
                _ => {}
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watcher_gets_the_chunks_round_its_view_not_round_the_spawn() {
    let (_s, url) = serve(config("void", FAR_LEVEL)).await;
    // a view 200 blocks east of the spawn (chunk 6), one chunk out
    let centre = ChunkKey::of([200, -1, 0]);
    let (mut ws, _) = connect_async(&url).await.unwrap();
    send(&mut ws, &ToServer::View(View { centre, radius: 1, rings: 0, budget_kbps: 0 })).await;
    send(&mut ws, &ToServer::Watch { protocol: PROTOCOL }).await;
    let keys = watched_chunks(&mut ws).await;
    assert!(keys.contains(&centre), "no chunk at the view's centre: {keys:?}");
    assert!(keys.iter().all(|k| k.0[0] >= 5), "a chunk from the spawn's side: {keys:?}");
}
