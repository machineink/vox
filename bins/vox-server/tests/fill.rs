//! A box fill and its undo over real WebSockets (docs/design/editor-camera-and-volumes.md,
//! section 3): an editor's 4 × 4 × 4 fill near the spawn is applied and answered with
//! `FillDone`, its undo (`Unbuild`) puts the blocks back and is answered the same way, and a box
//! 65 blocks long is refused as too big. Runs on a local `--editors-all` world with no directory,
//! so a guest is an editor, as the browser editor test's world allows.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    ChunkKey,
    edit::FillMode,
    entity::EntityWhy,
    wire::{self, PROTOCOL, ToClient, ToServer, View},
};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A floor of grass at y = -1 (as editor_put.rs's level has), so there is ground to fill above.
const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-8, -1, -8], "to": [8, -1, 8] } ] }"#;

/// A local world with no directory and `--editors-all`: every guest is an editor.
fn config() -> Config {
    let mut c = Config::new(":memory:", ["grass", "stone", "planks"].map(String::from).to_vec());
    c.name = "test".into();
    c.seed = Some(LEVEL.into());
    c.directory = None;
    c.editors_all = true;
    c.trust_moves = true;
    c
}

async fn serve(cfg: Config) -> (Server, String) {
    let server = Server::start(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, format!("ws://{addr}/ws"))
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// The next message `pick` takes, within five seconds. Everything else is skipped.
async fn until<T>(ws: &mut Ws, mut pick: impl FnMut(ToClient) -> Option<T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let m = ws.next().await.expect("closed").expect("socket error");
            if let Message::Binary(b) = m
                && let Some(t) = pick(wire::decode::<ToClient>(&b).unwrap())
            {
                return t;
            }
        }
    })
    .await
    .expect("timed out")
}

async fn next_refusal(ws: &mut Ws) -> (u32, EntityWhy) {
    until(ws, |m| match m {
        ToClient::EntityRefused { id, why } => Some((id, why)),
        _ => None,
    })
    .await
}

/// (id, seq, changed, left) of the next `FillDone`.
async fn next_fill_done(ws: &mut Ws) -> (u32, u64, u32, u32) {
    until(ws, |m| match m {
        ToClient::FillDone { id, seq, changed, left } => Some((id, seq, changed, left)),
        _ => None,
    })
    .await
}

struct Guest {
    ws: Ws,
    spawn: [f32; 3],
}

/// Joins as a guest and reads the welcome, through to `Ready`.
async fn join(url: &str, name: &str) -> Guest {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    let mut spawn = None;
    let mut ready = false;
    while spawn.is_none() || !ready {
        match until(&mut ws, Some).await {
            ToClient::Welcome { spawn: s, .. } => spawn = Some(s),
            ToClient::Ready => ready = true,
            ToClient::Bye { why } => panic!("refused: {why}"),
            _ => {}
        }
    }
    Guest { ws, spawn: spawn.unwrap() }
}

/// The cell a box starts at: three blocks along and across from the spawn, two up, so it is
/// above the ground and inside the view and reach the player is given below.
fn box_min(spawn: [f32; 3]) -> [i32; 3] {
    let f = spawn.map(|v| v.floor() as i32);
    [f[0] + 3, f[1] + 2, f[2] + 3]
}

#[tokio::test(flavor = "multi_thread")]
async fn fill_a_box_and_its_undo_over_a_socket() {
    let (_server, url) = serve(config()).await;
    let mut g = join(&url, "Gus").await;
    send(&mut g.ws, &ToServer::Pose { at: g.spawn, blob: vec![] }).await;
    let spawn_cell = g.spawn.map(|v| v.floor() as i32);
    let centre = ChunkKey::of(spawn_cell);
    send(&mut g.ws, &ToServer::View(View { centre, radius: 4, rings: 1, budget_kbps: 4000 })).await;

    let min = box_min(g.spawn);
    let max = [min[0] + 3, min[1] + 3, min[2] + 3];
    send(&mut g.ws, &ToServer::Fill { id: 1, min, max, block: 1, mode: FillMode::Solid }).await;
    let (id, _, changed, left) = next_fill_done(&mut g.ws).await;
    assert_eq!((id, changed, left), (1, 64, 0), "the fill is applied to all 64 cells");

    // the undo of build 1 puts back the 64 cells it changed; none has changed since
    send(&mut g.ws, &ToServer::Unbuild { id: 2, build: 1 }).await;
    let (id, _, changed, left) = next_fill_done(&mut g.ws).await;
    assert_eq!((id, changed, left), (2, 64, 0), "the undo restores all 64 cells");
}

#[tokio::test(flavor = "multi_thread")]
async fn fill_a_box_65_blocks_long_is_too_big() {
    let (_server, url) = serve(config()).await;
    let mut g = join(&url, "Gus").await;
    send(&mut g.ws, &ToServer::Pose { at: g.spawn, blob: vec![] }).await;

    let min = box_min(g.spawn);
    let max = [min[0] + 64, min[1], min[2]];
    send(&mut g.ws, &ToServer::Fill { id: 3, min, max, block: 1, mode: FillMode::Solid }).await;
    assert_eq!(next_refusal(&mut g.ws).await, (3, EntityWhy::TooBig));
}
