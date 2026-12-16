//! The far field over the wire: players and watchers who stream by view are sent far tiles after
//! `Ready`, nearest first and coarser with distance; a player without a view gets none; an edit
//! sends its tile again, paced by `REBUILD_EVERY`.

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::octree::{Classes, Tile, TileKey};
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer, View};
use vox_core::world::ChunkKey;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// The real palette, so the far tiles' classes are the game's.
const BLOCKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json");

/// A floor at y 0 round the spawn (the spawn tile, [0, 0, 0], holds it), and a stone tower 600 m
/// east (x 2400 blocks: tile [2, 0, 0]). The world is wide enough to hold the tower.
const LEVEL: &str = r#"{ "world": { "sky": "void" },
  "bounds": { "lo": [-4096, -64, -4096], "hi": [4096, 192, 4096] },
  "boxes": [
    { "block": "grass", "from": [-40, 0, -40], "to": [40, 0, 40] },
    { "block": "stone", "from": [2400, 0, 0], "to": [2404, 20, 4] }
  ] }"#;

/// A view from the spawn. The radius is 16 chunks (128 m): the world's default, since three rings
/// past a 32 m view reach only 256 m, short of the tower at 600 m.
const HERE: View = View { centre: ChunkKey([0, 0, 0]), radius: 16, rings: 3, budget_kbps: 0 };

fn palette() -> Vec<String> {
    vox_core::palette_names(&std::fs::read_to_string(BLOCKS).unwrap()).unwrap()
}

/// The block id of `name` (ids are the palette's index plus one; 0 is air).
fn id_of(palette: &[String], name: &str) -> u16 {
    palette.iter().position(|n| n == name).unwrap() as u16 + 1
}

async fn serve() -> (Server, String) {
    let text = std::fs::read_to_string(BLOCKS).unwrap();
    let mut c = Config::new(":memory:", palette());
    c.name = "void".into();
    c.seed = Some(LEVEL.into());
    c.trust_moves = true;
    // guests may edit here (a test world; a world with a directory refuses this)
    c.editors_all = true;
    c.far_classes = Classes::from_blocks_json(&text).unwrap();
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

/// Every message until `Ready` (the world as joining sends it).
async fn until_ready(ws: &mut Ws) -> Vec<ToClient> {
    let mut out = Vec::new();
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("no Ready").unwrap().unwrap();
        if let Message::Binary(b) = m {
            let m: ToClient = wire::decode(&b).unwrap();
            let ready = matches!(m, ToClient::Ready);
            out.push(m);
            if ready {
                return out;
            }
        }
    }
}

/// Messages for `secs` seconds.
async fn gather(ws: &mut Ws, secs: f32) -> Vec<ToClient> {
    let until = tokio::time::Instant::now() + Duration::from_secs_f32(secs);
    let mut out = Vec::new();
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
        if let Message::Binary(b) = m {
            out.push(wire::decode(&b).unwrap());
        }
    }
    out
}

/// The far tiles among `ms`, in order: key, depth, bytes.
fn far_tiles(ms: &[ToClient]) -> Vec<(TileKey, u8, Vec<u8>)> {
    ms.iter()
        .filter_map(|m| match m {
            ToClient::FarTile { key, depth, bytes } => Some((*key, *depth, bytes.clone())),
            _ => None,
        })
        .collect()
}

async fn join(url: &str, view: Option<View>) -> (Ws, Vec<ToClient>) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    if let Some(v) = view {
        send(&mut ws, &ToServer::View(v)).await;
    }
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: None, resume: None }).await;
    let got = until_ready(&mut ws).await;
    (ws, got)
}

/// A watcher, with a view when given (sent before `Watch`, as a player's is before `Hello`).
async fn watch(url: &str, view: Option<View>) -> (Ws, Vec<ToClient>) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    if let Some(v) = view {
        send(&mut ws, &ToServer::View(v)).await;
    }
    send(&mut ws, &ToServer::Watch { protocol: PROTOCOL }).await;
    let got = until_ready(&mut ws).await;
    (ws, got)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_view_gets_far_tiles_after_ready_nearest_first() {
    let (_s, url) = serve().await;
    let palette = palette();
    let (mut ann, ready) = join(&url, Some(HERE)).await;
    // nothing far before Ready: the joining world is complete first
    assert!(far_tiles(&ready).is_empty(), "far tiles before Ready");
    let got = gather(&mut ann, 8.0).await;
    let far = far_tiles(&got);
    assert!(!far.is_empty(), "no far tiles after Ready");
    // the spawn's tile first, at the finest depth
    assert_eq!((far[0].0, far[0].1), ([0, 0, 0], 9), "the spawn tile comes first");
    // each one decodes, and the depth never gets finer as the tiles get farther
    for (key, depth, bytes) in &far {
        assert!(wire::far_tile_ok(*depth, bytes), "tile {key:?} is not a valid far tile");
        Tile::decode(*key, bytes, palette.len() as u16).unwrap_or_else(|e| panic!("tile {key:?}: {e}"));
    }
    assert!(far.windows(2).all(|w| w[0].1 >= w[1].1), "depths get finer with distance: {:?}", far.iter().map(|f| (f.0, f.1)).collect::<Vec<_>>());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_far_tower_comes_at_a_coarser_depth_than_the_spawn() {
    let (_s, url) = serve().await;
    let palette = palette();
    let stone = id_of(&palette, "stone");
    let (mut ann, _) = join(&url, Some(HERE)).await;
    let far = far_tiles(&gather(&mut ann, 8.0).await);
    let spawn = far.iter().find(|f| f.0 == [0, 0, 0]).expect("the spawn tile");
    let tower = far.iter().find(|f| f.0 == [2, 0, 0]).expect("the tower's tile");
    assert_eq!(spawn.1, 9);
    assert!(tower.1 < spawn.1, "the tower's tile is at depth {}, the spawn's at {}", tower.1, spawn.1);
    // the tower is there at the coarse depth: a cell inside it
    let t = Tile::decode(tower.0, &tower.2, palette.len() as u16).unwrap();
    assert_eq!(t.lookup([2401, 5, 1]), stone);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_without_a_view_gets_no_far_tiles() {
    let (_s, url) = serve().await;
    // the first client has a view, so the world is building and sending tiles while the other joins
    let (mut ann, _) = join(&url, Some(HERE)).await;
    let (mut plain, _) = join(&url, None).await;
    let (a, p) = tokio::join!(gather(&mut ann, 6.0), gather(&mut plain, 6.0));
    assert!(!far_tiles(&a).is_empty(), "the client with a view got no far tiles");
    assert!(far_tiles(&p).is_empty(), "a client without a view got far tiles");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_sends_its_tile_again_after_the_rebuild_delay() {
    let (_s, url) = serve().await;
    let palette = palette();
    let stone = id_of(&palette, "stone");
    let (mut ann, _) = join(&url, Some(HERE)).await;
    let (mut bo, _) = join(&url, None).await;
    // the spawn's tile has been sent before the edit
    let first = far_tiles(&gather(&mut ann, 3.0).await);
    assert!(first.iter().any(|f| f.0 == [0, 0, 0]), "the spawn tile was not sent first");
    // an edit needs a checked position in reach: bo stands at the spawn
    send(&mut bo, &ToServer::Pose { at: [0.5, 1.0, 0.5], blob: vec![] }).await;
    // a far tile is at half-metre resolution: a leaf of 2 blocks shows a block only when at least
    // 4 of its 8 blocks are solid. Four stone blocks fill the leaf at 2..3 in each axis.
    for (i, cell) in [[2, 2, 2], [3, 2, 2], [2, 2, 3], [3, 2, 3]].into_iter().enumerate() {
        send(&mut bo, &ToServer::Edit { id: i as u32 + 1, cell, block: stone }).await;
    }
    let edited = Instant::now();
    // the new blocks arrive in the spawn tile, sent again at the finest depth
    let mut resent = None;
    while resent.is_none() && edited.elapsed() < Duration::from_secs(8) {
        for (key, depth, bytes) in far_tiles(&gather(&mut ann, 0.5).await) {
            if key != [0, 0, 0] {
                continue;
            }
            let t = Tile::decode(key, &bytes, palette.len() as u16).unwrap();
            if t.lookup([2, 2, 2]) == stone {
                resent = Some((edited.elapsed(), depth));
                break;
            }
        }
    }
    let (after, depth) = resent.expect("the edited tile was not sent again within 8 s");
    assert_eq!(depth, 9);
    // paced: a burst of edits is sent once, after the delay, not at once
    assert!(after >= Duration::from_secs(2), "the tile came back after {after:?}, before the rebuild delay");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watcher_gets_far_tiles_only_with_a_view() {
    let (_s, url) = serve().await;
    let (mut quiet, _) = watch(&url, None).await;
    let (mut seeing, _) = watch(&url, Some(HERE)).await;
    let (q, s) = tokio::join!(gather(&mut quiet, 6.0), gather(&mut seeing, 6.0));
    assert!(far_tiles(&q).is_empty(), "a watcher without a view got far tiles");
    assert!(!far_tiles(&s).is_empty(), "a watcher with a view got no far tiles");
}
