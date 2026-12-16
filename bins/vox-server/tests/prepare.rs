//! Preparing a crossing by time (ADR 0004 decision 1): a player who would reach a doorway, an open
//! atlas edge or the way down within the time a crossing takes to set up is told to prepare it
//! (`ToClient::Prepare`, with no ticket), and a stopped destination on this host is woken then.
//! Once per crossing per 15 s (`PREPARE_EVERY`); a player standing still is told nothing.

use std::{
    f32::consts::PI,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    terrain::{self, Tile},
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
/// A walker's speed in blocks a second: 3.2 m/s.
const WALK: f32 = vox_core::in_blocks(3.2);

/// One doorway, two blocks from the spawn's line: "sea", to a world on this host.
const PORTAL_LEVEL: &str = r#"{ "world": { "sky": "void", "portals": [
    {"name": "sea", "at": [0.5, 0, 2.0], "axis": "z", "size": [4, 6], "level": "sea", "url": "/w/sea/ws", "arrive": [0, 0, 11.5], "yaw": 0}
  ] }, "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

/// Orbit's shape, as the fall tests have it: a bottom 8 km down and a way down to the yard.
const ORBIT: &str = r#"{ "bounds": {"lo": [-512, -32064, -512], "hi": [512, 192, 512]},
  "world": { "sky": "void", "falling": {"gravity": 9.81, "terminal": 120},
    "down": {"url": ":7781", "level": "yard", "y": 8000} },
  "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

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

/// Sends `poses`, one every `every`, and keeps each `Prepare` that comes meanwhile, with the index
/// of the pose sent last.
async fn drive(ws: &mut Ws, poses: &[[f32; 3]], every: Duration) -> Vec<(usize, Prepare)> {
    let mut got = Vec::new();
    for (i, at) in poses.iter().enumerate() {
        send(ws, &ToServer::Pose { at: *at, blob: vec![] }).await;
        let until = tokio::time::Instant::now() + every;
        while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
            if let Message::Binary(b) = m
                && let ToClient::Prepare { url, ticket, frame, .. } = wire::decode(&b).unwrap()
            {
                got.push((i, (url, ticket, frame)));
            }
        }
    }
    got
}

#[tokio::test(flavor = "multi_thread")]
async fn a_walker_is_told_to_prepare_a_doorway_about_three_seconds_out_once() {
    let host = Arc::new(Host::default());
    host.worlds.lock().unwrap().insert("sea".into(), Way::Stopped);
    let mut c = config("void", PORTAL_LEVEL);
    c.ways = Some(host.clone());
    let (_s, url) = serve(c).await;
    let mut ws = join(&url).await;
    // from 60 blocks out, to 6 out and back, and out to 6 again: about 12 seconds, all within 15
    let (a, b) = ([0.5, 0.0, -58.0], [0.5, 0.0, -8.0]);
    let mut poses = vec![a];
    walk(&mut poses, a, b);
    walk(&mut poses, b, a);
    walk(&mut poses, a, b);
    let got = drive(&mut ws, &poses, Duration::from_millis(100)).await;
    assert_eq!(got.len(), 1, "prepared {} times: {got:?}", got.len());
    let (i, (to, ticket, frame)) = &got[0];
    assert_eq!(to, "/w/sea/ws");
    assert_eq!(*ticket, None, "a prepare has no ticket");
    // 2 blocks is the doorway's plane: told at 3 s out, not 4 s or more (the check runs once a second)
    let eta = (2.0 - poses[*i][2]) / WALK;
    assert!(eta > 1.0 && eta < 3.5, "prepared {eta:.2} s out");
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
async fn a_pair_of_poses_a_millisecond_apart_is_no_velocity_and_no_prepare() {
    let mut c = config("void", PORTAL_LEVEL);
    c.ways = Some(Arc::new(Host::default()));
    let (_s, url) = serve(c).await;
    let mut ws = join(&url).await;
    // 58 blocks from the doorway's plane. Taken over 1 ms, these two poses would read as 100 blocks a
    // second, and be told to prepare; the baseline stays for 50 ms, so they must not.
    let (a, b) = ([0.5, 0.0, -58.0], [0.5, 0.0, -57.9]);
    send(&mut ws, &ToServer::Pose { at: a, blob: vec![] }).await;
    send(&mut ws, &ToServer::Pose { at: b, blob: vec![] }).await;
    // the check runs once a second: listen past one run
    let until = tokio::time::Instant::now() + Duration::from_millis(1500);
    let mut prepared = 0;
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
        if let Message::Binary(bytes) = m
            && matches!(wire::decode(&bytes).unwrap(), ToClient::Prepare { .. })
        {
            prepared += 1;
        }
    }
    assert_eq!(prepared, 0, "prepared from two poses 1 ms apart");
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

#[tokio::test(flavor = "multi_thread")]
async fn a_player_standing_still_near_a_doorway_is_told_nothing() {
    let mut c = config("void", PORTAL_LEVEL);
    c.ways = Some(Arc::new(Host::default()));
    let (_s, url) = serve(c).await;
    let mut ws = join(&url).await;
    // 7 blocks from the sill, not moving
    let poses = vec![[0.5, 0.0, -5.0]; 40];
    let got = drive(&mut ws, &poses, Duration::from_millis(100)).await;
    assert!(got.is_empty(), "prepared while standing still: {got:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_faller_is_told_to_prepare_the_way_down_about_three_seconds_out() {
    let (_s, url) = serve(config("orbit", ORBIT)).await;
    let mut ws = join(&url).await;
    let lo = -32064.0_f32;
    // 120 m/s is 480 blocks a second: a pose every 40 ms, 19.2 blocks down each, from 2,500 blocks up
    let mut poses = Vec::new();
    let mut y = lo + 2500.0;
    while y > lo + 100.0 {
        poses.push([3.0, y, -4.0]);
        y -= 19.2;
    }
    let got = drive(&mut ws, &poses, Duration::from_millis(40)).await;
    assert_eq!(got.len(), 1, "prepared {} times: {got:?}", got.len());
    let (i, (to, ticket, frame)) = &got[0];
    assert_eq!(to, ":7781");
    assert_eq!(*ticket, None, "a prepare has no ticket");
    // about 3 s at 480 blocks a second is 1,440 blocks: checked once a second, so a little either way
    let dist = poses[*i][1] - lo;
    assert!(dist > 800.0 && dist < 1600.0, "prepared {dist} blocks above the bottom");
    // the frame moves straight down to the height the settings give (8000), as the way down does
    assert!(frame.turn.abs() < 1e-6, "turn {}", frame.turn);
    assert!(frame.offset[0].abs() < 1e-3 && frame.offset[2].abs() < 1e-3, "offset {:?}", frame.offset);
    assert!((frame.offset[1] - (8000.0 - poses[*i][1])).abs() < 1e-2, "offset {:?}", frame.offset);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_walker_on_an_atlas_tile_is_told_to_prepare_the_next_tile() {
    let palette: Vec<String> = ["grass", "dirt", "stone", "sand", "water"].map(String::from).to_vec();
    let mut cfg = Config::new(":memory:", palette);
    let tile = Tile { atlas: "earth".into(), seed: 7, size: [2, 1], at: [0, 0], planet: None };
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.trust_moves = true;
    let (_s, url) = serve(cfg).await;
    let mut ws = join(&url).await;
    // east along the middle of the tile, from 72 blocks short of its edge (512) to 6 short of it
    let (a, b) = ([440.5, 0.0, 10.5], [505.5, 0.0, 10.5]);
    let mut poses = vec![a];
    walk(&mut poses, a, b);
    let got = drive(&mut ws, &poses, Duration::from_millis(100)).await;
    assert_eq!(got.len(), 1, "prepared {} times: {got:?}", got.len());
    let (i, (to, ticket, frame)) = &got[0];
    assert_eq!(to, "/w/atlas-earth-1-0/ws");
    assert_eq!(*ticket, None, "a prepare has no ticket");
    let eta = (512.0 - poses[*i][0]) / WALK;
    assert!(eta > 1.0 && eta < 3.5, "prepared {eta:.2} s out");
    // the next tile lies a tile east: its frame moves the coordinates a tile west, no turn
    let t = terrain::TILE as f32;
    assert!((frame.offset[0] + t).abs() < 1e-3 && frame.offset[1].abs() < 1e-3 && frame.offset[2].abs() < 1e-3, "offset {:?}", frame.offset);
    assert!(frame.turn.abs() < 1e-6);
}
