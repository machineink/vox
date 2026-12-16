//! A world's resume token over real sockets (docs/design/crossings-and-shards.md section 5): a
//! signed-in player is sent one after joining; coming back with the newest, with its sign-in token,
//! starts them where it says; a token used before, another account's, another world's, an old one,
//! or one that is not the newest is ignored and they join at the spawn.
//!
//! The place a player starts is read from the token the world sends right after the join: it
//! names where the world put them.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::auth::{self, Character, Claims};
use vox_core::resume::{self, ResumeBody};
use vox_core::travel::Motion;
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "s3cret";
const WORLD: &str = "test";
/// Where a token says the player stood, away from the spawn.
const THERE: [f32; 3] = [20.5, 6.0, -9.5];

const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-8, -1, -8], "to": [8, -1, 8] } ] }"#;

fn key() -> auth::SigningKey {
    auth::key_from_seed([9; 32])
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

async fn serve() -> (Server, String) {
    let mut c = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    c.name = WORLD.into();
    c.seed = Some(LEVEL.into());
    c.directory = Some(key().verifying_key());
    c.world_secret = Some(SECRET.into());
    let server = Server::start(c).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url)
}

fn token(account: u64) -> String {
    let claims = Claims { account, name: "Sam".into(), character: Character::default(), issued: now(), expires: now() + 600 };
    auth::sign(&claims, &key())
}

/// A resume token of the world's own making (the test knows its secret), for `account` at `THERE`.
fn made(world: &str, account: u64, issued: u64, nonce: u64) -> String {
    resume::sign(&ResumeBody { world: world.into(), account, name: "Sam".into(), at: THERE, motion: Motion::default(), issued, nonce }, SECRET)
}

/// A player that joined, with the world's spawn and the first token it was sent.
struct Joined {
    ws: Ws,
    spawn: [f32; 3],
    token: ResumeBody,
}

/// Joins as `account` with `resume`, and waits for the token the world sends after the join.
async fn join(url: &str, account: u64, resume: Option<String>) -> Joined {
    let (mut ws, _) = connect_async(url).await.unwrap();
    let hello = ToServer::Hello { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![], token: Some(token(account)), resume };
    ws.send(Message::Binary(wire::encode(&hello).into())).await.unwrap();
    let mut spawn = None;
    let body = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let Message::Binary(b) = ws.next().await.expect("closed").expect("socket error") else { continue };
            match wire::decode::<ToClient>(&b).unwrap() {
                ToClient::Welcome { spawn: s, .. } => spawn = Some(s),
                ToClient::Bye { why } => panic!("refused: {why}"),
                ToClient::Resume { token } => return resume::verify(&token, SECRET, WORLD, now()).expect("a good token"),
                _ => {}
            }
        }
    })
    .await
    .expect("no resume token");
    Joined { ws, spawn: spawn.expect("no welcome"), token: body }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_newest_token_resumes_once_and_only_the_right_one() {
    let (_server, url) = serve().await;
    let first = join(&url, 7, None).await;
    assert_eq!(first.token.at, first.spawn, "a plain join starts at the spawn");
    assert_eq!((first.token.account, first.token.world.as_str()), (7, WORLD));
    let (spawn, newest) = (first.spawn, first.token.nonce);
    drop(first.ws);

    // not the newest, another world's, another account's, an old one: all join at the spawn
    // (and none uses the newest up: a join issues a new token, so the nonce below is read afresh)
    let mut newest = newest;
    for (what, resume) in [
        ("a nonce that is not the newest", made(WORLD, 7, now(), newest ^ 1)),
        ("another world's token", made("elsewhere", 7, now(), newest)),
        ("another account's token", made(WORLD, 8, now(), newest)),
        ("an old token", made(WORLD, 7, now() - resume::LIFE - 1, newest)),
        ("rubbish", "r1.nope".into()),
    ] {
        let j = join(&url, 7, Some(resume)).await;
        assert_eq!(j.token.at, spawn, "{what} is ignored");
        newest = j.token.nonce;
    }

    // the newest nonce: they start where the token says, moving
    let back = join(&url, 7, Some(made(WORLD, 7, now(), newest))).await;
    assert_eq!(back.token.at, THERE, "the newest token resumes");
    assert_ne!(back.token.nonce, newest, "and a fresh one is sent");
    drop(back.ws);

    // the same token again: used
    let again = join(&url, 7, Some(made(WORLD, 7, now(), newest))).await;
    assert_eq!(again.token.at, spawn, "a token is used once");
}
