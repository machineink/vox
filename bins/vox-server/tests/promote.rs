//! A watcher's socket becomes a player's on `ToServer::Promote` (docs/design/crossings-and-shards.md
//! section 4): the world is not sent again, the socket then plays, and anything else a watcher sends
//! still ends its socket.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::auth::{self, Character, Claims, Ticket};
use vox_core::travel::Motion;
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer, View};
use vox_core::world::ChunkKey;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [
    { "block": "grass", "from": [-40, -1, -40], "to": [40, -1, 40] }
  ] }"#;

async fn serve() -> (Server, String) {
    serve_with(|_| {}).await
}

async fn serve_with(setup: impl FnOnce(&mut Config)) -> (Server, String) {
    let mut c = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    c.name = "void".into();
    c.seed = Some(LEVEL.into());
    c.trust_moves = true;
    c.view_radius_m = 32.0;
    setup(&mut c);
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

/// Messages until `done` says so; the ones read are returned.
async fn read_until(ws: &mut Ws, done: impl Fn(&ToClient) -> bool) -> Vec<ToClient> {
    let mut got = Vec::new();
    loop {
        let m = tokio::time::timeout(Duration::from_secs(20), ws.next()).await.expect("timed out").expect("closed").expect("socket error");
        if let Message::Binary(b) = m {
            let m: ToClient = wire::decode(&b).unwrap();
            let end = done(&m);
            got.push(m);
            if end {
                return got;
            }
        }
    }
}

async fn watcher(url: &str) -> (Ws, Vec<ToClient>) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    let view = View { centre: ChunkKey([0, 0, 0]), radius: 2, rings: 0, budget_kbps: 0 };
    send(&mut ws, &ToServer::View(view)).await;
    send(&mut ws, &ToServer::Watch { protocol: PROTOCOL }).await;
    let got = read_until(&mut ws, |m| matches!(m, ToClient::Ready)).await;
    (ws, got)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_watcher_promoted_plays_on_the_same_socket_without_the_chunks_again() {
    let (_server, url) = serve().await;
    let (mut ws, first) = watcher(&url).await;
    assert!(first.iter().any(|m| matches!(m, ToClient::Welcome { you: u32::MAX, .. })), "a watcher is welcomed as no one");
    let held: Vec<ChunkKey> = first.iter().filter_map(|m| if let ToClient::Chunk { key, .. } = m { Some(*key) } else { None }).collect();
    assert!(!held.is_empty(), "the watcher was sent chunks");

    send(&mut ws, &ToServer::Promote { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![], token: None }).await;
    let got = read_until(&mut ws, |m| matches!(m, ToClient::Ready)).await;
    match got.iter().find(|m| matches!(m, ToClient::Welcome { .. })) {
        Some(ToClient::Welcome { you, name, .. }) => {
            assert_ne!(*you, u32::MAX);
            assert!(name.starts_with("Sam"), "{name}");
        }
        other => panic!("no Welcome: {other:?}"),
    }
    assert!(!got.iter().any(|m| matches!(m, ToClient::Chunk { key, .. } if held.contains(key))), "no chunk it held is sent again");

    // it is a player now: a second player is told of it by name
    send(&mut ws, &ToServer::Pose { at: [1.5, 1.0, 1.5], blob: vec![] }).await;
    let (mut other, _) = connect_async(&url).await.unwrap();
    send(&mut other, &ToServer::Hello { protocol: PROTOCOL, name: "Pat".into(), avatar: vec![], token: None, resume: None }).await;
    let told = read_until(&mut other, |m| matches!(m, ToClient::Joined { name, .. } if name.starts_with("Sam"))).await;
    assert!(told.iter().any(|m| matches!(m, ToClient::Welcome { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn anything_else_a_watcher_sends_still_ends_its_socket() {
    let (_server, url) = serve().await;
    let (mut ws, _) = watcher(&url).await;
    send(&mut ws, &ToServer::Respawn).await;
    let ended = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "the socket was not closed");
}

/// Reads until the socket ends (a close, an error or the end of the stream); the messages read are returned.
async fn until_closed(ws: &mut Ws) -> Vec<ToClient> {
    let mut got = Vec::new();
    let ended = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(Message::Binary(b))) => got.push(wire::decode(&b).unwrap()),
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "the socket was not closed");
    got
}

fn ticket_for(key: &auth::SigningKey, nonce: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let claims = Claims { account: 7, name: "Sam".into(), character: Character::default(), issued: now, expires: now + auth::TICKET_LIFETIME };
    auth::sign_ticket(&Ticket { claims, world: "void".into(), arrive: [0.5, 0.0, 0.5], nonce, motion: Motion::default() }, key)
}

/// In a world that checks sign-in, a promote is admitted as a Hello is: no token is refused with a
/// Bye and the socket ends, a ticket is good once, and a second promote with it is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_promote_in_a_keyed_world_is_admitted_as_a_hello_is() {
    let key = auth::key_from_seed([9; 32]);
    let (_server, url) = serve_with(|c| c.directory = Some(key.verifying_key())).await;

    let (mut ws, _) = watcher(&url).await;
    send(&mut ws, &ToServer::Promote { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![], token: None }).await;
    let got = until_closed(&mut ws).await;
    assert!(got.iter().any(|m| matches!(m, ToClient::Bye { .. })), "no token: refused with a Bye: {got:?}");
    assert!(!got.iter().any(|m| matches!(m, ToClient::Welcome { .. })));

    let ticket = ticket_for(&key, 5);
    let (mut ws, _) = watcher(&url).await;
    send(&mut ws, &ToServer::Promote { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![], token: Some(ticket.clone()) }).await;
    let got = read_until(&mut ws, |m| matches!(m, ToClient::Ready)).await;
    assert!(matches!(got.iter().find(|m| matches!(m, ToClient::Welcome { .. })), Some(ToClient::Welcome { you, .. }) if *you != u32::MAX), "a good ticket promotes");

    let (mut again, _) = watcher(&url).await;
    send(&mut again, &ToServer::Promote { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![], token: Some(ticket) }).await;
    let got = until_closed(&mut again).await;
    assert!(got.iter().any(|m| matches!(m, ToClient::Bye { why } if why.contains("used"))), "a ticket is good once: {got:?}");
}
