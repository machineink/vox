//! Edits past a planet tile's edge that a neighbour asks for (docs/design/planet-edges.md, E4d): an
//! edit 100 m beyond the shared edge reaches the other tile only once that tile's view covers it,
//! later edits follow, and when the view leaves the neighbour stops being sent them. Two real tiles
//! over a real link, as tests/edge.rs does.

use std::{sync::Arc, time::{Duration, Instant}};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    Chunk,
    planet::{Params, Planet},
    terrain::tile_id,
    wire::{self, PROTOCOL, ToClient, ToServer, View},
    world::{CHUNK, ChunkKey},
};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

/// A block's id in `palette()`.
fn id(name: &str) -> u16 {
    palette().iter().position(|n| n == name).map(|i| i as u16 + 1).unwrap()
}

/// Tile `at` of `planet` as a world on its own, its database at `db`. With `secret` (and the base
/// its neighbours dial), it links with them. Guests may edit, and positions are trusted, so a test
/// can stand where it edits.
async fn tile_at(planet: Arc<Planet>, at: [i32; 2], listener: tokio::net::TcpListener, secret: Option<(&str, String)>) -> (Server, String) {
    let tile = vox_core::terrain::Tile::of_planet(&tile_id("earth", at), "earth", planet).unwrap();
    let mut cfg = Config::new(":memory:", palette());
    cfg.name = tile.id();
    cfg.tile = Some(tile);
    cfg.view_radius_m = 64.0;
    cfg.editors_all = true;
    cfg.trust_moves = true;
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    if let Some((secret, base)) = secret {
        cfg.world_secret = Some(secret.into());
        cfg.link_base = Some(base);
    }
    let server = Server::start(cfg).unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url)
}

/// Is `server` linked with the world `other`?
fn linked_with(server: &Server, other: &str) -> bool {
    server.neighbours().iter().any(|n| n.world == other && n.linked)
}

/// Borders heard from the world `other` over its link.
fn borders_from(server: &Server, other: &str) -> u64 {
    server.neighbours().iter().find(|n| n.world == other).map_or(0, |n| n.borders_in)
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// Every message until `Ready` (the world as joining sends it).
async fn until_ready(ws: &mut Ws) -> Vec<ToClient> {
    let mut out = Vec::new();
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("no Ready").unwrap().unwrap();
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

/// Joins with `view` sent before the hello, as a client that streams does.
async fn join(url: &str, view: View) -> (Ws, Vec<ToClient>) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::View(view)).await;
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: None, resume: None }).await;
    let got = until_ready(&mut ws).await;
    (ws, got)
}

/// Whether `msgs` has the block `block` in chunk `key`.
fn holds(msgs: &[ToClient], key: ChunkKey, block: u16) -> bool {
    msgs.iter().any(|m| match m {
        ToClient::Chunk { key: k, version, data } if *k == key => {
            Chunk::decode(data, *version).is_ok_and(|c| (0..CHUNK).any(|x| (0..CHUNK).any(|y| (0..CHUNK).any(|z| c.get([x, y, z]) == block))))
        }
        _ => false,
    })
}

/// Whether `msgs` echoes an applied edit at `cell`.
fn edited(msgs: &[ToClient], cell: [i32; 3]) -> bool {
    msgs.iter().any(|m| matches!(m, ToClient::Edits(v) if v.iter().any(|a| a.cell == cell)))
}

/// Messages from `ws` until `done` holds over them, or 10 s.
async fn until_msgs(ws: &mut Ws, done: impl Fn(&[ToClient]) -> bool) -> Vec<ToClient> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut msgs = Vec::new();
    while !done(&msgs) && Instant::now() < deadline {
        msgs.extend(gather(ws, 0.5).await);
    }
    msgs
}

#[tokio::test(flavor = "multi_thread")]
async fn a_want_pulls_edits_beyond_the_margin() {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let (a_id, b_id) = (tile_id("earth", [1, 1]), tile_id("earth", [2, 1]));
    let la = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (a_addr, b_addr) = (la.local_addr().unwrap(), lb.local_addr().unwrap());
    // [1, 1] dials [2, 1] (the lower id dials); each listens for the other on its own listener
    let (a, a_url) = tile_at(planet.clone(), [1, 1], la, Some(("s3cret", format!("ws://{b_addr}")))).await;
    let (b, b_url) = tile_at(planet.clone(), [2, 1], lb, Some(("s3cret", format!("ws://{a_addr}")))).await;
    let t = Instant::now() + Duration::from_secs(10);
    while !(linked_with(&a, &b_id) && linked_with(&b, &a_id)) && Instant::now() < t {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(linked_with(&a, &b_id) && linked_with(&b, &a_id), "the two tiles never linked");

    // an edit 100 m (400 blocks) in from [2, 1]'s west edge (x -512): x -112, chunk -4. On [1, 1]
    // that chunk is its key 28: 12 chunks past its own east edge, outside its margin
    let planks = id("planks");
    let gold = id("gold_block");
    let far_key = ChunkKey([28, 1, 0]);
    let spawn = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
    let (mut ws_a, _) = join(&a_url, spawn).await;
    let (mut ws_b, _) = join(&b_url, spawn).await;
    send(&mut ws_b, &ToServer::Pose { at: [-112.5, 41.0, 0.5], blob: vec![] }).await;
    send(&mut ws_b, &ToServer::Edit { id: 1, cell: [-112, 40, 0], block: planks }).await;
    let own = until_msgs(&mut ws_b, |m| edited(m, [-112, 40, 0])).await;
    assert!(edited(&own, [-112, 40, 0]), "the edit 100 m from the edge was not applied");

    // [1, 1]'s view is at its spawn: nothing is asked, so the edit does not cross
    let quiet = gather(&mut ws_a, 2.0).await;
    assert!(!holds(&quiet, far_key, planks), "an edit outside the margin and every want was sent");
    assert_eq!(borders_from(&a, &b_id), 0, "a border came for an edit no want covers");

    // [1, 1]'s view looks east: its chunks x 14..=30 are wanted, so its rectangle (16..=31 after
    // rounding) is asked of [2, 1], which sends the edit in it
    let east = View { centre: ChunkKey([22, 1, 0]), radius: 8, rings: 0, budget_kbps: 0 };
    send(&mut ws_a, &ToServer::View(east)).await;
    let got = until_msgs(&mut ws_a, |m| holds(m, far_key, planks)).await;
    assert!(holds(&got, far_key, planks), "the edit the view asked for did not reach [1, 1]'s ground");

    // a later edit in the same chunk follows while the view stays
    send(&mut ws_b, &ToServer::Pose { at: [-108.5, 41.0, 0.5], blob: vec![] }).await;
    send(&mut ws_b, &ToServer::Edit { id: 2, cell: [-108, 40, 0], block: gold }).await;
    let own = until_msgs(&mut ws_b, |m| edited(m, [-108, 40, 0])).await;
    assert!(edited(&own, [-108, 40, 0]), "the later edit was not applied");
    let got = until_msgs(&mut ws_a, |m| holds(m, far_key, gold)).await;
    assert!(holds(&got, far_key, gold), "a later edit the view asked for did not follow");

    // the view leaves: [1, 1] asks for nothing, and [2, 1] stops sending it edits past its edge
    send(&mut ws_a, &ToServer::View(spawn)).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let heard = borders_from(&a, &b_id);
    send(&mut ws_b, &ToServer::Pose { at: [-104.5, 41.0, 0.5], blob: vec![] }).await;
    send(&mut ws_b, &ToServer::Edit { id: 3, cell: [-104, 40, 0], block: planks }).await;
    let own = until_msgs(&mut ws_b, |m| edited(m, [-104, 40, 0])).await;
    assert!(edited(&own, [-104, 40, 0]), "the edit after the view left was not applied");
    let _ = gather(&mut ws_a, 2.0).await;
    assert_eq!(borders_from(&a, &b_id), heard, "[2, 1] sent an edit after the view that asked for it had left");

    a.shutdown().await;
    b.shutdown().await;
}
