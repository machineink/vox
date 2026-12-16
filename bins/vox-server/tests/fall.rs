//! Falling off the bottom of a world (ADR 0004 decision 8, ADR 0008 decision 18): a world whose
//! settings name a way down (`"down": {"url", "y"}`, as orbit does) sends a player who is near its
//! bottom on to that world, still falling, at the height the settings give. Higher up, or in a
//! world with no way down, nothing happens.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::travel::{Frame, Motion};
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Orbit's shape: a floor, a bottom 8 km down (32000 blocks, the bounds' lo y -32064), and a way
/// down to the yard at 8000 blocks (2 km up). Falling is at 120 m/s terminal.
const ORBIT: &str = r#"{ "bounds": {"lo": [-512, -32064, -512], "hi": [512, 192, 512]},
  "world": { "sky": "void", "falling": {"gravity": 9.81, "terminal": 120},
    "down": {"url": ":7781", "level": "yard", "y": 8000} },
  "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

/// The same, with no way down.
const NO_DOWN: &str = r#"{ "bounds": {"lo": [-512, -32064, -512], "hi": [512, 192, 512]},
  "world": { "sky": "void" },
  "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

fn config(name: &str, level: &str, trust_moves: bool) -> Config {
    let mut c = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    c.name = name.into();
    c.seed = Some(level.into());
    c.trust_moves = trust_moves;
    c
}

async fn serve(cfg: Config) -> (Server, String) {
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

/// The next message `want` picks out, within `secs`; None if none came.
async fn wait_for<T>(ws: &mut Ws, secs: f32, want: impl Fn(ToClient) -> Option<T>) -> Option<T> {
    let until = tokio::time::Instant::now() + Duration::from_secs_f32(secs);
    loop {
        let m = tokio::time::timeout_at(until, ws.next()).await.ok()??.ok()?;
        if let Message::Binary(b) = m
            && let Some(t) = want(wire::decode(&b).unwrap())
        {
            return Some(t);
        }
    }
}

/// Say hello as a guest and wait until the world is all here.
async fn join(url: &str) -> Ws {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: None, resume: None }).await;
    let first = wait_for(&mut ws, 5.0, |m| match m {
        ToClient::Welcome { .. } => Some(()),
        _ => None,
    })
    .await;
    assert!(first.is_some(), "no welcome");
    wait_for(&mut ws, 5.0, |m| matches!(m, ToClient::Ready).then_some(())).await.expect("not ready");
    ws
}

/// Falling at `m_s` metres a second, at `at` (blocks), go through the world's bottom.
async fn fall_through(ws: &mut Ws, at: [f32; 3], m_s: f32) {
    send(ws, &ToServer::Pose { at, blob: vec![] }).await;
    // blocks a second: a quarter metre a block
    let motion = Motion { velocity: [0.0, m_s * 4.0, 0.0], yaw: 0.0 };
    send(ws, &ToServer::Through { portal: "edge:down".into(), side: 1, motion }).await;
}

/// Where a `Travel` sends you: the url, the ticket, the arrival point, the motion and the frame.
type Trip = (String, Option<String>, [f32; 3], Motion, Frame);

fn travel(m: ToClient) -> Option<Trip> {
    match m {
        ToClient::Travel { url, ticket, arrive, motion, frame, .. } => Some((url, ticket, arrive, motion, frame)),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn near_the_bottom_you_fall_on_to_the_way_down() {
    let (_s, url) = serve(config("orbit", ORBIT, true)).await;
    let mut ws = join(&url).await;
    // a little above the bottom (lo y -32064 blocks), still falling at 120 m/s
    fall_through(&mut ws, [3.0, -32060.0, -4.0], -120.0).await;
    let (to, ticket, arrive, motion, frame) = wait_for(&mut ws, 2.0, travel).await.expect("no way down");
    assert_eq!(to, ":7781");
    assert_eq!(ticket, None, "a guest has no ticket");
    // 2 km up, over the same place
    assert_eq!(arrive, [3.0, 8000.0, -4.0]);
    // the frame moves you straight down to that height, and turns nothing
    assert_eq!(frame.turn, 0.0);
    assert!((frame.offset[0]).abs() < 1e-3 && (frame.offset[2]).abs() < 1e-3);
    assert!((frame.offset[1] - 40060.0).abs() < 1e-2, "offset {:?}", frame.offset);
    // still falling: the velocity is kept, held to what a player can fall here (70 m/s = 280
    // blocks a second, the server's check; 120 m/s is more than that check allows)
    assert_eq!(motion.velocity[0], 0.0);
    assert!((motion.velocity[1] + 280.0).abs() < 1e-3, "velocity {:?}", motion.velocity);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_fall_keeps_its_speed() {
    let (_s, url) = serve(config("orbit", ORBIT, true)).await;
    let mut ws = join(&url).await;
    fall_through(&mut ws, [3.0, -32060.0, -4.0], -60.0).await;
    let (_, _, _, motion, _) = wait_for(&mut ws, 2.0, travel).await.expect("no way down");
    assert!((motion.velocity[1] + 240.0).abs() < 1e-3, "velocity {:?}", motion.velocity);
}

#[tokio::test(flavor = "multi_thread")]
async fn high_above_the_bottom_nothing_happens() {
    // no trust here: the bottom is checked by position, so a player high up is not sent on
    let (_s, url) = serve(config("orbit", ORBIT, false)).await;
    let mut ws = join(&url).await;
    fall_through(&mut ws, [3.0, -20000.0, -4.0], -120.0).await;
    assert!(wait_for(&mut ws, 0.5, travel).await.is_none(), "sent on from high up");
}

/// A real fall, checked by position (no trust): poses 16 blocks apart, one every 40 ms (120 m/s is
/// 480 blocks a second, and the check refills at the world's max fall), from 522 blocks above the
/// bottom down to 10 above it. The way down is taken from there.
#[tokio::test(flavor = "multi_thread")]
async fn a_real_fall_is_let_down_from_its_last_pose() {
    let (_s, url) = serve(config("orbit", ORBIT, false)).await;
    let mut ws = join(&url).await;
    let lo = -32064.0_f32;
    for k in (0..=32).rev() {
        let y = lo + 10.0 + 16.0 * k as f32;
        send(&mut ws, &ToServer::Pose { at: [3.0, y, -4.0], blob: vec![] }).await;
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    fall_through(&mut ws, [3.0, lo + 10.0, -4.0], -120.0).await;
    let (to, ticket, arrive, motion, _) = wait_for(&mut ws, 2.0, travel).await.expect("no way down from a real fall");
    assert_eq!(to, ":7781");
    assert_eq!(ticket, None, "a guest has no ticket");
    assert_eq!(arrive, [3.0, 8000.0, -4.0]);
    assert!((motion.velocity[1] + 280.0).abs() < 1e-3, "velocity {:?}", motion.velocity);
}

/// The way down is taken from within 40 metres of the bottom (the last pose of a fast fall lags
/// the body), not from 50 metres up.
#[tokio::test(flavor = "multi_thread")]
async fn a_way_down_is_not_taken_from_200_blocks_up() {
    let (_s, url) = serve(config("orbit", ORBIT, false)).await;
    let mut ws = join(&url).await;
    fall_through(&mut ws, [3.0, -32064.0 + 200.0, -4.0], -120.0).await;
    assert!(wait_for(&mut ws, 0.5, travel).await.is_none(), "sent on from 200 blocks up");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_world_with_no_way_down_sends_nobody_on() {
    let (_s, url) = serve(config("void", NO_DOWN, true)).await;
    let mut ws = join(&url).await;
    fall_through(&mut ws, [3.0, -32060.0, -4.0], -120.0).await;
    assert!(wait_for(&mut ws, 0.5, travel).await.is_none(), "sent on with no way down");
}
