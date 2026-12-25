//! Who is sent whose pose, over real WebSockets: a near player gets it, a far one with a view
//! does not, a player with no view gets all of them, a raid party member gets some from any
//! distance, ten poses inside one flush make one, and a far player's `Joined` still arrives.
//! The rules are `world::replicate`; the flush runs on the fast tick.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    auth::{self, Character, Claims},
    wire::{self, PROTOCOL, ToClient, ToServer, View},
    world::{Bounds, ChunkKey},
};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-8, -1, -8], "to": [8, -1, 8] } ] }"#;
/// Long enough for a few flushes (the fast tick is 10 Hz here) on a busy machine.
const WAIT: Duration = Duration::from_millis(600);
/// A 64 m view: 8 chunks of 32 blocks of a quarter metre.
const VIEW_CHUNKS: u16 = 8;

struct Player {
    ws: Ws,
    id: u32,
}

fn config() -> Config {
    let mut c = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    c.name = "test".into();
    c.seed = Some(LEVEL.into());
    c.trust_moves = true;
    // room for a player 400 m (1,600 blocks) from another
    c.bounds = Bounds { lo: [-2048, -64, -2048], hi: [2048, 192, 2048] };
    c.view_radius_m = 64.0;
    c.fast_hz = 10;
    c
}

async fn serve(cfg: Config) -> String {
    let server = Server::start(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = server.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    // keep the server alive for the whole test
    std::mem::forget(server);
    format!("ws://{addr}/ws")
}

async fn recv(ws: &mut Ws) -> ToClient {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("timed out").unwrap().unwrap();
        if let Message::Binary(b) = m {
            return wire::decode(&b).unwrap();
        }
    }
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// Joins with a view of `VIEW_CHUNKS` (sent before the hello, as a client that streams does), or with
/// none: an old client.
async fn join(url: &str, name: &str, view: bool, token: Option<String>) -> Player {
    let (mut ws, _) = connect_async(url).await.unwrap();
    if view {
        send(&mut ws, &ToServer::View(View { centre: ChunkKey([0, 0, 0]), radius: VIEW_CHUNKS, rings: 0, budget_kbps: 0 })).await;
    }
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token, resume: None }).await;
    let ToClient::Welcome { you, .. } = recv(&mut ws).await else { panic!("no welcome") };
    loop {
        if matches!(recv(&mut ws).await, ToClient::Ready) {
            break;
        }
    }
    Player { ws, id: you }
}

/// Everything that arrives in the next `WAIT`.
async fn drain(ws: &mut Ws) -> Vec<ToClient> {
    let mut got = Vec::new();
    let end = tokio::time::Instant::now() + WAIT;
    while let Ok(Some(Ok(Message::Binary(b)))) = tokio::time::timeout_at(end, ws.next()).await {
        if let Ok(m) = wire::decode::<ToClient>(&b) {
            got.push(m);
        }
    }
    got
}

/// The blobs of the poses `from` is shown in `msgs`, in order.
fn poses(msgs: &[ToClient], from: u32) -> Vec<Vec<u8>> {
    msgs.iter()
        .filter_map(|m| match m {
            ToClient::Pose { player, blob } if *player == from => Some(blob.clone()),
            _ => None,
        })
        .collect()
}

/// Each player sends a pose at its place, then everyone's queue is emptied of what that sent, so
/// the server knows where all of them stand before the case under test.
async fn place(players: &mut [(&mut Player, [f32; 3])]) {
    for (p, at) in players.iter_mut() {
        send(&mut p.ws, &ToServer::Pose { at: *at, blob: vec![0] }).await;
    }
    for (p, _) in players.iter_mut() {
        let _ = drain(&mut p.ws).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pose_interest_near_gets_far_with_a_view_does_not_no_view_gets_all() {
    let url = serve(config()).await;
    let mut ann = join(&url, "Ann", true, None).await;
    let mut ben = join(&url, "Ben", true, None).await;
    // Ann and Ben 10 m (40 blocks) apart are placed first; Cal and Dee join after, and are placed 400 m
    // (1,600 blocks) and 250 m away. Dee sends no view.
    place(&mut [(&mut ann, [0.0, 0.0, 0.0]), (&mut ben, [40.0, 0.0, 0.0])]).await;
    let mut cal = join(&url, "Cal", true, None).await;
    let mut dee = join(&url, "Dee", false, None).await;
    // (f) a far player's join still reaches Ann, whatever the distance
    let told = drain(&mut ann.ws).await;
    for (who, name) in [(cal.id, "Cal"), (dee.id, "Dee")] {
        assert!(told.iter().any(|m| matches!(m, ToClient::Joined { player, .. } if *player == who)), "Ann was told {name} joined");
    }
    // Cal's view moves with his body (chunk 50 is 1,600 blocks out), as a walking client's does
    send(&mut cal.ws, &ToServer::View(View { centre: ChunkKey([50, 0, 0]), radius: VIEW_CHUNKS, rings: 0, budget_kbps: 0 })).await;
    place(&mut [(&mut cal, [1600.0, 0.0, 0.0]), (&mut dee, [0.0, 0.0, 1000.0])]).await;

    // (a) each of the two near ones gets the other's pose
    send(&mut ann.ws, &ToServer::Pose { at: [0.0, 0.0, 0.0], blob: vec![1] }).await;
    let (b, c, d) = (drain(&mut ben.ws).await, drain(&mut cal.ws).await, drain(&mut dee.ws).await);
    assert_eq!(poses(&b, ann.id), vec![vec![1u8]], "Ben, 10 m off, gets Ann's pose");
    // (b) Cal's view is 64 m: 400 m away is out of it
    assert!(poses(&c, ann.id).is_empty(), "Cal, 400 m off, gets none");
    // (d) Dee sent no view, so as before she gets all
    assert_eq!(poses(&d, ann.id), vec![vec![1u8]], "a player with no view gets every pose");
    send(&mut ben.ws, &ToServer::Pose { at: [40.0, 0.0, 0.0], blob: vec![2] }).await;
    let a = drain(&mut ann.ws).await;
    assert_eq!(poses(&a, ben.id), vec![vec![2u8]], "Ann gets Ben's pose too");
    // nobody is shown their own pose
    assert!(poses(&a, ann.id).is_empty());
    // Cal's own pose is not shown to the two near ones: it is out of their view
    let _ = drain(&mut cal.ws).await;
    send(&mut cal.ws, &ToServer::Pose { at: [1600.0, 0.0, 0.0], blob: vec![3] }).await;
    let (a, b, d) = (drain(&mut ann.ws).await, drain(&mut ben.ws).await, drain(&mut dee.ws).await);
    assert!(poses(&a, cal.id).is_empty() && poses(&b, cal.id).is_empty(), "the near ones are shown nothing of Cal");
    assert_eq!(poses(&d, cal.id), vec![vec![3u8]], "Dee still gets it");
}

#[tokio::test(flavor = "multi_thread")]
async fn pose_interest_a_view_centred_beside_the_sender_gets_its_poses_whatever_the_body() {
    let url = serve(config()).await;
    let mut ann = join(&url, "Ann", true, None).await;
    // Cal's body is 400 m (1,600 blocks) from Ann, but his view is still centred at chunk 0, as an
    // editor's camera is when it orbits away from the body: Ann stands on ground he has loaded
    let mut cal = join(&url, "Cal", true, None).await;
    place(&mut [(&mut ann, [10.0, 0.0, 0.0]), (&mut cal, [1600.0, 0.0, 0.0])]).await;
    send(&mut ann.ws, &ToServer::Pose { at: [10.0, 0.0, 0.0], blob: vec![7] }).await;
    let got = poses(&drain(&mut cal.ws).await, ann.id);
    assert_eq!(got, vec![vec![7u8]], "Cal's view is beside Ann, so he gets her pose");
}

#[tokio::test(flavor = "multi_thread")]
async fn pose_interest_ten_poses_in_one_flush_make_one() {
    let url = serve(config()).await;
    let mut ann = join(&url, "Ann", true, None).await;
    let mut ben = join(&url, "Ben", true, None).await;
    place(&mut [(&mut ann, [0.0, 0.0, 0.0]), (&mut ben, [40.0, 0.0, 0.0])]).await;
    // The ten go out back to back, well inside one 100 ms flush; a flush that happens to fall among
    // them would split a round, so a round that was split is tried again.
    let mut whole = false;
    for round in 0..6u8 {
        for i in 0..10u8 {
            send(&mut ann.ws, &ToServer::Pose { at: [0.0, 0.0, 0.0], blob: vec![round, i] }).await;
        }
        let got = poses(&drain(&mut ben.ws).await, ann.id);
        assert!(!got.is_empty() && got.len() < 10, "the flush thinned the poses: {got:?}");
        assert_eq!(got.last(), Some(&vec![round, 9]), "the newest is the one that arrives");
        if got.len() == 1 {
            whole = true;
            break;
        }
    }
    assert!(whole, "ten poses in one flush gave exactly one");
}

#[tokio::test(flavor = "multi_thread")]
async fn pose_interest_party_members_far_apart_still_receive() {
    // a stand-in directory: accounts 1 and 2 are in one raid party; 3 is in none
    let dir = axum::Router::new().route(
        "/api/world/test/rules",
        axum::routing::get(|h: axum::http::HeaderMap| async move {
            if h.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bearer s3cret") {
                return axum::Json(serde_json::json!({}));
            }
            axum::Json(serde_json::json!({ "plots": [], "portals": [], "parties": [[1, 2]] }))
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dir_url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, dir).await.unwrap() });
    let key = auth::key_from_seed([9; 32]);
    let mut cfg = config();
    cfg.directory = Some(key.verifying_key());
    cfg.directory_url = Some(dir_url);
    cfg.world_secret = Some("s3cret".into());
    cfg.rules_every = Duration::from_millis(100);
    cfg.report_every = Duration::from_secs(600);
    let url = serve(cfg).await;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let token = |account: u64, name: &str| auth::sign(&Claims { account, name: name.into(), character: Character::default(), issued: now, expires: now + 60 }, &key);

    let mut eve = join(&url, "Eve", true, Some(token(1, "Eve"))).await;
    let mut fay = join(&url, "Fay", true, Some(token(2, "Fay"))).await;
    let mut gus = join(&url, "Gus", true, Some(token(3, "Gus"))).await;
    // Eve and Fay 375 m (1,500 blocks) apart, Gus beside Fay; all three have a 64 m view
    place(&mut [(&mut eve, [-750.0, 0.0, 0.0]), (&mut fay, [750.0, 0.0, 0.0]), (&mut gus, [760.0, 0.0, 0.0])]).await;
    // the party's rules reach the server on a timer, so poses go until one reaches Fay; a party member
    // is sent about one pose in six, so enough of them are sent in each try
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let (mut fay_got, mut gus_got) = (0, 0);
    while fay_got == 0 {
        assert!(tokio::time::Instant::now() < deadline, "no pose reached the party member");
        for i in 0..24u8 {
            send(&mut eve.ws, &ToServer::Pose { at: [-750.0, 0.0, 0.0], blob: vec![i] }).await;
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        fay_got += poses(&drain(&mut fay.ws).await, eve.id).len();
        gus_got += poses(&drain(&mut gus.ws).await, eve.id).len();
    }
    assert_eq!(gus_got, 0, "Gus is in no party and far off: he gets none");
}
