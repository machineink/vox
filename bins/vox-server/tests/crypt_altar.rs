//! The Crypt's altar, end to end (scripting.md, "The Crypt's altar"): the world is started from the
//! Crypt's world folder, as a dungeon instance is. A player who walks into the altar's box
//! completes the objective (everyone hears it), the players inside hear the altar's words, and the
//! front of the altar is crystal. A second entry changes nothing.

use std::{path::Path, sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer};
use vox_format::level::Level;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// The Crypt, read from its world folder in the repository.
fn crypt() -> Arc<Level> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let level = Level::read_dir(&root.join("data/worlds/dungeons/crypt")).unwrap_or_else(|e| panic!("{e}"));
    Arc::new(level)
}

/// Starts a world seeded from `level`, with positions taken on trust (the test walks by `Pose`).
async fn start(level: Arc<Level>) -> (Server, String) {
    let mut cfg = Config::new(":memory:", level.file.palette.clone());
    cfg.name = "crypt-altar".into();
    cfg.seed_world = Some(level);
    cfg.trust_moves = true;
    cfg.rules_every = Duration::from_secs(3600);
    cfg.report_every = Duration::from_secs(3600);
    let server = Server::start(cfg).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", l.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (server, url)
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// A guest who has joined and is ready.
async fn join(url: &str, name: &str) -> Ws {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    until(&mut ws, 5.0, |got| got.iter().any(|m| matches!(m, ToClient::Ready))).await;
    ws
}

/// Reads what the world sends until `done` says enough has come, or `secs` pass. Returns what came.
async fn until(ws: &mut Ws, secs: f32, done: impl Fn(&[ToClient]) -> bool) -> Vec<ToClient> {
    let mut got = Vec::new();
    let end = tokio::time::Instant::now() + Duration::from_secs_f32(secs);
    while !done(&got) {
        let m = match tokio::time::timeout_at(end, ws.next()).await {
            Ok(Some(Ok(m))) => m,
            _ => break,
        };
        if let Message::Binary(b) = m {
            got.push(wire::decode(&b).unwrap());
        }
    }
    got
}

/// Whether the notice `text` came.
fn notice_of(got: &[ToClient], text: &str) -> bool {
    got.iter().any(|m| matches!(m, ToClient::Notice { text: t } if t.as_str() == text))
}

/// The distinct cells the world set to `block`, in order.
fn cells_set_to(got: &[ToClient], block: u16) -> Vec<[i32; 3]> {
    let mut cells: Vec<[i32; 3]> = got
        .iter()
        .filter_map(|m| match m {
            ToClient::Edits(v) => Some(v),
            _ => None,
        })
        .flatten()
        .filter(|a| a.block == block)
        .map(|a| a.cell)
        .collect();
    cells.sort();
    cells.dedup();
    cells
}

/// The 16 cells of the altar's front top layer (crypt.scripts/altar.luau: x -4..3, y 3, z -18..-17).
fn altar_front() -> Vec<[i32; 3]> {
    (-4..=3).flat_map(|x| (-18..=-17).map(move |z| [x, 3, z])).collect()
}

/// The walk that the trigger watches: a player near the altar is inside its box, one far back is not.
const INSIDE: [f32; 3] = [0.5, 0.0, -14.0];
const OUTSIDE: [f32; 3] = [0.5, 0.0, -4.5];

#[tokio::test(flavor = "multi_thread")]
async fn walking_into_the_altar_reaches_it_and_lights_the_front() {
    let level = crypt();
    let crystal = level
        .file
        .palette
        .iter()
        .position(|n| n == "crystal")
        .map(|i| i as u16 + 1)
        .expect("crystal is a block in the Crypt's palette");
    let (_server, url) = start(level).await;
    let mut ann = join(&url, "Ann").await;
    let mut bob = join(&url, "Bob").await;

    // outside the box: nothing is reached and nothing is lit
    send(&mut ann, &ToServer::Pose { at: OUTSIDE, blob: vec![] }).await;
    let got = until(&mut ann, 0.8, |g| notice_of(g, "The altar: reached")).await;
    assert!(!notice_of(&got, "The altar: reached"), "the altar was reached from outside its box");
    assert!(cells_set_to(&got, crystal).is_empty());

    // Bob stays outside; he must still hear that the altar was reached, but not the altar's words
    send(&mut bob, &ToServer::Pose { at: [0.5, 0.0, 6.5], blob: vec![] }).await;

    // Ann walks in: the objective, the words to those inside, and the 16 crystal cells
    send(&mut ann, &ToServer::Pose { at: INSIDE, blob: vec![] }).await;
    let want = altar_front();
    let got = until(&mut ann, 5.0, |g| {
        notice_of(g, "The altar: reached") && notice_of(g, "The altar hums.") && cells_set_to(g, crystal) == want
    })
    .await;
    assert!(notice_of(&got, "The altar: reached"), "the objective was not announced to Ann");
    assert!(notice_of(&got, "The altar hums."), "the altar's words did not reach Ann");
    assert_eq!(cells_set_to(&got, crystal), want, "the altar's front is not all crystal");

    let got = until(&mut bob, 2.0, |g| notice_of(g, "The altar: reached")).await;
    assert!(notice_of(&got, "The altar: reached"), "the objective was not announced to Bob");
    assert!(!notice_of(&got, "The altar hums."), "the altar's words went to a player outside its box");

    // out and in again: the script has done its work, so nothing more is sent
    send(&mut ann, &ToServer::Pose { at: OUTSIDE, blob: vec![] }).await;
    until(&mut ann, 0.5, |_| false).await;
    send(&mut ann, &ToServer::Pose { at: INSIDE, blob: vec![] }).await;
    let got = until(&mut ann, 1.5, |_| false).await;
    assert!(!notice_of(&got, "The altar: reached"), "the objective was announced twice");
    assert!(!notice_of(&got, "The altar hums."), "the altar's words were said twice");
    assert!(cells_set_to(&got, crystal).is_empty(), "the altar was lit twice");
}
