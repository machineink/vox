//! `--authoritative-moves` (M1 A13) over a real socket: the server's walk of a player's `Input` is
//! where they are, a lying `Pose.at` changes nothing, what others are sent says the same, and who
//! the server does not own is told nothing.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::auth::{self, Character, Claims, SigningKey, Ticket};
use vox_core::body::Player;
use vox_core::movement::{MoveCmd, MoveEnv, MoveState, Tuning, step};
use vox_core::moves::Falling;
use vox_core::pose::{Packed, Placed, Pose, Rot};
use vox_core::shape::Box16;
use vox_core::travel::Motion;
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer};
use vox_core::{BLOCK_M, Scale};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A flat grass floor with its top at y = 0, wide enough for every walk here.
const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-100, -1, -100], "to": [100, -1, 100] } ] }"#;
const HALF: i32 = 100;

fn key() -> SigningKey {
    auth::key_from_seed([9; 32])
}

/// A world that signs players in and owns where they are.
fn config() -> Config {
    let mut c = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    c.name = "test".into();
    c.seed = Some(LEVEL.into());
    c.directory = Some(key().verifying_key());
    c.authoritative_moves = true;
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

fn claims(account: u64) -> Claims {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    Claims { account, name: format!("P{account}"), character: Character::default(), issued: t, expires: t + 600 }
}

fn token(account: u64) -> Option<String> {
    Some(auth::sign(&claims(account), &key()))
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// The next message `want` takes, or None after `secs`.
async fn wait_for<T>(ws: &mut Ws, secs: f32, mut want: impl FnMut(ToClient) -> Option<T>) -> Option<T> {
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

/// Joins, and gives the socket, the player's number and the spawn.
async fn join(url: &str, name: &str, token: Option<String>) -> (Ws, u32, [f32; 3]) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token, resume: None }).await;
    let mut who = None;
    wait_for(&mut ws, 5.0, |m| match m {
        ToClient::Welcome { you, spawn, .. } => {
            who = Some((you, spawn));
            None
        }
        ToClient::Ready => Some(()),
        _ => None,
    })
    .await
    .expect("not ready");
    let (you, spawn) = who.expect("no welcome");
    (ws, you, spawn)
}

/// A pose blob as a client sends, at a place (metres), each with a later tick than the last.
fn blob(at_m: [f32; 3]) -> Vec<u8> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TICK: AtomicU64 = AtomicU64::new(1);
    placed(at_m, TICK.fetch_add(1, Ordering::Relaxed)).blob()
}

fn placed(at: [f32; 3], tick: u64) -> Placed {
    let root = Packed { rot: Rot(3, [0; 3]), pos: [0; 3], scale: [1024; 3] };
    Placed { at, yaw: 0.0, pose: Pose { tick, who: 1, root, camera: None, face: 0, nodes: Vec::new() } }
}

fn metres(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt() * BLOCK_M
}

#[derive(Clone, Copy, Debug)]
struct Told {
    seq: u32,
    at: [f32; 3],
    vy: f32,
    move_v: [f32; 2],
}

fn told(m: ToClient) -> Option<Told> {
    match m {
        ToClient::Moved { seq, at, vy, move_v, .. } => Some(Told { seq, at, vy, move_v }),
        _ => None,
    }
}

/// The `Moved` for command `seq`, on a walk the server has no cause to correct.
async fn moved_to(ws: &mut Ws, seq: u32) -> Told {
    wait_for(ws, 6.0, |m| {
        assert!(!matches!(m, ToClient::Correct { .. }), "corrected");
        told(m).filter(|t| t.seq == seq)
    })
    .await
    .unwrap_or_else(|| panic!("no Moved for command {seq}"))
}

/// A pose with a blob others can be shown. What it claims is nowhere the player is: it moves nothing.
async fn pose(ws: &mut Ws) {
    let at = [30.5, 0.0, 30.5];
    send(ws, &ToServer::Pose { at, blob: blob(at.map(|v| v * BLOCK_M)) }).await;
}

/// Sends `cmds` three at a time at the pace they are made, each lot followed by a pose as a client
/// does, numbered from `first`, and gives the number of the last.
async fn walk(ws: &mut Ws, first: u32, cmds: &[MoveCmd]) -> u32 {
    let mut seq = first;
    for chunk in cmds.chunks(3) {
        send(ws, &ToServer::Input { first: seq, cmds: chunk.to_vec() }).await;
        pose(ws).await;
        seq += chunk.len() as u32;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    seq - 1
}

/// The same commands through the shared step on the level's floor, from `at`.
fn predict(at: [f32; 3], cmds: &[MoveCmd]) -> [f32; 3] {
    let mut st = MoveState { body: Player::at(Scale::Quarter).body(at), vy: 0.0, move_v: [0.0; 2], grounded: true };
    let env = MoveEnv { falling: Falling::default(), biome_gravity: 1.0, speed_factor: 1.0, slow: 1.0, in_water: false, push: [0.0; 2], tuning: Tuning::default(), size: BLOCK_M };
    for &c in cmds {
        step(&mut st, c, &env, |cell| (cell[1] == -1 && cell[0].abs() <= HALF && cell[2].abs() <= HALF).then_some(&[Box16::FULL][..]));
    }
    st.body.pos
}

fn forward() -> MoveCmd {
    MoveCmd { dir: [0, 127], flags: 0 }
}

fn still() -> MoveCmd {
    MoveCmd { dir: [0, 0], flags: 0 }
}

/// A walk forward, then running to the side.
fn route() -> Vec<MoveCmd> {
    let mut cmds = vec![forward(); 60];
    cmds.extend(vec![MoveCmd { dir: [127, 0], flags: MoveCmd::RUN }; 30]);
    cmds
}

/// The place in the next pose of player `of` that `ws` is sent, metres.
async fn seen(ws: &mut Ws, of: u32) -> Option<[f32; 3]> {
    wait_for(ws, 3.0, |m| match m {
        ToClient::Pose { player, blob } if player == of => Some(wire::pose_blob_at(&blob).expect("a place in the pose")),
        _ => None,
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_a_far_pose_moves_nothing_and_others_see_the_servers_place() {
    let (_s, url) = serve(config()).await;
    let (mut a, id, spawn) = join(&url, "Ann", token(7)).await;
    let (mut b, _, _) = join(&url, "Ben", token(8)).await;
    let far = [60.5, 0.0, 60.5];
    let lie = || blob(far.map(|v| v * BLOCK_M));
    // a blob too short to hold a place is dropped, so the first one Ben gets is the next
    send(&mut a, &ToServer::Pose { at: far, blob: vec![1; 5] }).await;
    for _ in 0..8 {
        send(&mut a, &ToServer::Pose { at: far, blob: lie() }).await;
        tokio::time::sleep(Duration::from_millis(60)).await;
        // the blob sent on holds the server's place in metres, not the claim
        let at_m = seen(&mut b, id).await.expect("Ben was sent no pose of Ann");
        assert!(metres(at_m.map(|v| v / BLOCK_M), spawn) < 0.01, "Ben sees {at_m:?} (m), the server's place is {spawn:?} (blocks)");
    }
    // and her body still stands where she joined
    send(&mut a, &ToServer::Input { first: 1, cmds: vec![still()] }).await;
    let t = wait_for(&mut a, 3.0, |m| {
        assert!(!matches!(m, ToClient::Correct { .. }), "nothing to correct: the pose moved nothing");
        told(m)
    })
    .await
    .expect("no Moved");
    // (Ben stands on the same spot, so the two are pushed a little apart)
    assert!(metres(t.at, spawn) < 0.1, "the body is at {:?}, the spawn {spawn:?}", t.at);
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_an_honest_input_stream_ends_where_the_shared_step_does() {
    let (_s, url) = serve(config()).await;
    let (mut a, _, spawn) = join(&url, "Ann", token(7)).await;
    let cmds = route();
    let last = walk(&mut a, 1, &cmds).await;
    let t = moved_to(&mut a, last).await;
    let here = predict(spawn, &cmds);
    assert!(metres(spawn, here) > 3.0, "the route goes somewhere: {here:?}");
    assert!(metres(t.at, here) < 0.05, "server {:?}, here {here:?}", t.at);
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_a_portal_arrival_resets_the_state() {
    let (_s, url) = serve(config()).await;
    let (mut a, _, spawn) = join(&url, "Ann", token(7)).await;
    let last = walk(&mut a, 1, &[forward(); 30]).await;
    let before = moved_to(&mut a, last).await;
    assert!(metres(before.at, spawn) > 1.0);
    assert!(before.move_v != [0.0; 2], "still walking");
    // through a doorway to here: a new connection with a ticket
    let arrive = [40.5, 0.0, 40.5];
    let ticket = auth::sign_ticket(&Ticket { claims: Claims { expires: claims(7).issued + auth::TICKET_LIFETIME, ..claims(7) }, world: "test".into(), arrive, nonce: 11, motion: Motion::default() }, &key());
    let (mut a, _, _) = join(&url, "Ann", Some(ticket)).await;
    // a claim of the old place changes nothing, and the body starts still at the arrival
    send(&mut a, &ToServer::Input { first: 500, cmds: vec![still()] }).await;
    send(&mut a, &ToServer::Pose { at: before.at, blob: blob(before.at.map(|v| v * BLOCK_M)) }).await;
    let t = moved_to(&mut a, 500).await;
    assert!(metres(t.at, arrive) < 0.01, "at {:?}, arrived at {arrive:?}", t.at);
    assert_eq!((t.vy, t.move_v), (0.0, [0.0; 2]));
    // and none of the first commands after an arrival is lost waiting for a pose
    let cmds = [forward(); 30];
    let last = walk(&mut a, 501, &cmds).await;
    let t = moved_to(&mut a, last).await;
    assert!(metres(t.at, predict(arrive, &cmds)) < 0.05, "at {:?} from {arrive:?}", t.at);
}

/// A crossing's ticket to `arrive`.
fn ticket_to(arrive: [f32; 3]) -> String {
    auth::sign_ticket(&Ticket { claims: Claims { expires: claims(7).issued + auth::TICKET_LIFETIME, ..claims(7) }, world: "test".into(), arrive, nonce: 12, motion: Motion::default() }, &key())
}

/// Arrives at `arrive` by a ticket, as a crossing does.
async fn arrive_at(url: &str, arrive: [f32; 3]) -> Ws {
    join(url, "Ann", Some(ticket_to(arrive))).await.0
}

/// A client crossing to a slow link holds its walk at `HELD_CMDS` (8, `client::predict_move`) and
/// sends them, with the frame's own, right after its Hello; then it walks on at 60 a second. All of
/// it is walked: nothing is dropped, so the body ends where the client's does.
#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_what_waited_for_a_crossings_link_is_all_walked() {
    let (_s, url) = serve(config()).await;
    let arrive = [40.5, 0.0, 40.5];
    let (mut a, _) = connect_async(&url).await.unwrap();
    send(&mut a, &ToServer::Hello { protocol: PROTOCOL, name: "Ann".into(), avatar: vec![], token: Some(ticket_to(arrive)), resume: None }).await;
    let cmds = [forward(); 70];
    let waited = 10;
    send(&mut a, &ToServer::Input { first: 1, cmds: cmds[..waited].to_vec() }).await;
    pose(&mut a).await;
    let last = walk(&mut a, 1 + waited as u32, &cmds[waited..]).await;
    let t = moved_to(&mut a, last).await;
    assert!(metres(t.at, predict(arrive, &cmds)) < 0.05, "at {:?} from {arrive:?}", t.at);
}

/// The step out of a doorway on arrival, walked as the client's controls walk to a point: from
/// half a metre behind the plane to half a metre past it. The server's body ends there too. (That the
/// client asks for a walk and does not move its body is tested in vox-world's `client/tests.rs`.)
#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_a_step_out_walked_as_commands_is_followed() {
    let (_s, url) = serve(config()).await;
    let plane = 40.5;
    let (arrive, out) = ([40.5, 0.0, plane - 2.0], plane + 2.0);
    let mut a = arrive_at(&url, arrive).await;
    let mut cmds: Vec<MoveCmd> = Vec::new();
    for _ in 0..120 {
        let left = out - predict(arrive, &cmds)[2];
        if left < 0.4 {
            break;
        }
        cmds.push(MoveCmd { dir: MoveCmd::quantise([0.0, (left / 2.0).clamp(0.35, 1.0)]), flags: 0 });
    }
    // and to a stop
    cmds.extend([still(); 15]);
    let here = predict(arrive, &cmds);
    assert!((here[2] - out).abs() < 0.6, "the walk ends at the step's place: {here:?}");
    let last = walk(&mut a, 1, &cmds).await;
    let t = moved_to(&mut a, last).await;
    assert!(t.at[2] > plane + 1.0, "left in the doorway: {:?}", t.at);
    assert!(metres(t.at, here) < 0.05, "server {:?}, here {here:?}", t.at);
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_a_correct_after_a_respawn_resets_the_walk() {
    let (_s, url) = serve(config()).await;
    let (mut a, _, spawn) = join(&url, "Ann", token(7)).await;
    let last = walk(&mut a, 1, &[forward(); 30]).await;
    moved_to(&mut a, last).await;
    send(&mut a, &ToServer::Respawn).await;
    let at = wait_for(&mut a, 3.0, |m| match m {
        ToClient::Correct { at } => Some(at),
        _ => None,
    })
    .await
    .expect("not respawned");
    assert!(metres(at, spawn) < 0.01);
    // as a client does after a Correct: a number skipped, then on from there
    send(&mut a, &ToServer::Input { first: last + 2, cmds: vec![still()] }).await;
    pose(&mut a).await;
    let t = moved_to(&mut a, last + 2).await;
    assert!(metres(t.at, spawn) < 0.01, "at {:?}", t.at);
    assert_eq!(t.move_v, [0.0; 2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_back_to_the_start_needs_a_break_and_the_spawn() {
    let (_s, url) = serve(config()).await;
    let (mut a, _, spawn) = join(&url, "Ann", token(7)).await;
    let last = walk(&mut a, 1, &[forward(); 60]).await;
    let away = moved_to(&mut a, last).await;
    assert!(metres(away.at, spawn) > 2.0);
    // a claim at the spawn while the stream runs on moves nothing
    let claim = || blob(spawn.map(|v| v * BLOCK_M));
    send(&mut a, &ToServer::Pose { at: spawn, blob: claim() }).await;
    let last = walk(&mut a, last + 1, &[still(); 30]).await;
    let t = moved_to(&mut a, last).await;
    assert!(metres(t.at, spawn) > 2.0, "moved to {:?} with no break", t.at);
    // the client's order when it falls out of the world: it skips a number, then poses at the spawn
    send(&mut a, &ToServer::Input { first: last + 2, cmds: vec![still()] }).await;
    send(&mut a, &ToServer::Pose { at: spawn, blob: claim() }).await;
    send(&mut a, &ToServer::Input { first: last + 3, cmds: vec![still()] }).await;
    let t = moved_to(&mut a, last + 3).await;
    assert!(metres(t.at, spawn) < 0.01, "at {:?}, not the spawn", t.at);
}

/// Sends a walk and a pose, and fails if any `Moved` comes back.
async fn told_nothing(ws: &mut Ws, at: [f32; 3], who: &str) {
    send(ws, &ToServer::Input { first: 1, cmds: vec![forward(); 8] }).await;
    send(ws, &ToServer::Pose { at, blob: blob(at.map(|v| v * BLOCK_M)) }).await;
    assert!(wait_for(ws, 0.8, told).await.is_none(), "{who} was sent a Moved");
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_no_moved_when_trusted() {
    // trusted moves: `world:goto` is never undone, and the claim is what others see
    let mut c = config();
    c.trust_moves = true;
    let (_s, url) = serve(c).await;
    let (mut a, id, _) = join(&url, "Ann", token(7)).await;
    let (mut b, _, _) = join(&url, "Ben", token(8)).await;
    let far = [60.5, 0.0, 60.5];
    told_nothing(&mut a, far, "a trusted player").await;
    let at_m = seen(&mut b, id).await.expect("no pose");
    assert!(metres(at_m.map(|v| v / BLOCK_M), far) < 0.01, "the claim is honoured: {at_m:?}");
    // a witness in a world that owns its players
    let (_s, url) = serve(config()).await;
    let (mut w, _, _) = join(&url, "W", Some(auth::sign_witness(&claims(9), &key()))).await;
    told_nothing(&mut w, far, "a witness").await;
    // a guest in a world without sign-in
    let mut c = config();
    c.directory = None;
    let (_s, url) = serve(c).await;
    let (mut g, _, spawn) = join(&url, "Guest", None).await;
    told_nothing(&mut g, spawn, "a guest without sign-in").await;
    // and with the flag off
    let mut c = config();
    c.authoritative_moves = false;
    let (_s, url) = serve(c).await;
    let (mut a, _, spawn) = join(&url, "Ann", token(7)).await;
    told_nothing(&mut a, spawn, "a player with the flag off").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_a_guest_of_a_signed_in_world_starts_at_the_spawn() {
    let mut c = config();
    c.guests = true;
    let (_s, url) = serve(c).await;
    let (mut g, _, spawn) = join(&url, "Guest", None).await;
    // their first pose is not where they start
    send(&mut g, &ToServer::Input { first: 1, cmds: vec![still()] }).await;
    send(&mut g, &ToServer::Pose { at: [60.5, 0.0, 60.5], blob: blob([15.0, 0.0, 15.0]) }).await;
    let t = moved_to(&mut g, 1).await;
    assert!(metres(t.at, spawn) < 0.01, "at {:?}, the spawn {spawn:?}", t.at);
}

/// Sends a second of commands and no pose, and gives the last `Moved`.
async fn unposed(ws: &mut Ws, first: u32) -> (u32, Told) {
    let mut seq = first;
    for _ in 0..20 {
        send(ws, &ToServer::Input { first: seq, cmds: vec![forward(); 3] }).await;
        seq += 3;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // (the last of them are let go like the rest)
    let t = moved_to(ws, seq - 1).await;
    (seq, t)
}

/// The place in the newest pose of player `of` that `ws` is sent before nothing of theirs comes
/// for half a second, metres.
async fn newest_seen(ws: &mut Ws, of: u32) -> Option<[f32; 3]> {
    let mut at = None;
    while let Some(p) = wait_for(ws, 0.5, |m| match m {
        ToClient::Pose { player, blob } if player == of => wire::pose_blob_at(&blob),
        _ => None,
    })
    .await
    {
        at = Some(p);
    }
    at
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_nobody_moves_unseen() {
    let (_s, url) = serve(config()).await;
    let (mut a, id, spawn) = join(&url, "Ann", token(7)).await;
    let (mut b, _, _) = join(&url, "Ben", token(8)).await;
    // commands and never a pose: the body stays, and Ben is sent nothing of her
    let (next, t) = unposed(&mut a, 1).await;
    assert!(metres(t.at, spawn) < 0.01, "moved unseen to {:?} from {spawn:?}", t.at);
    assert_eq!(newest_seen(&mut b, id).await, None);
    // with poses she moves, and Ben sees where
    let last = walk(&mut a, next, &[forward(); 30]).await;
    let walked = moved_to(&mut a, last).await;
    assert!(metres(walked.at, spawn) > 1.0, "at {:?}", walked.at);
    let seen_m = newest_seen(&mut b, id).await.expect("Ben was sent no pose");
    assert!(metres(seen_m.map(|v| v / BLOCK_M), walked.at) < 0.5, "Ben sees {seen_m:?} (m), she is at {:?}", walked.at);
    // the poses stop: she goes on no longer than one is good for, then stands
    let (next, first) = unposed(&mut a, last + 1).await;
    let (_, second) = unposed(&mut a, next).await;
    assert_eq!(first.at, second.at, "still moving with no pose");
    assert!(metres(first.at, walked.at) < 0.25 * 7.5 + 0.5, "went {} m unseen", metres(first.at, walked.at));
}

/// Sends a second of commands, each lot followed by the pose blob `pose` gives, and gives where the
/// body is said to stand at the end.
async fn walked_with(ws: &mut Ws, pose: impl Fn() -> Vec<u8>) -> [f32; 3] {
    for k in 0..20 {
        send(ws, &ToServer::Input { first: 1 + k * 3, cmds: vec![forward(); 3] }).await;
        send(ws, &ToServer::Pose { at: [30.5, 0.0, 30.5], blob: pose() }).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    moved_to(ws, 60).await.at
}

/// A blob no client can draw, or one the others would take for an old pose, does not show the player:
/// the body stands, and nobody is sent it (vox-1eg.17).
#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_junk_and_repeated_tick_poses_move_nobody_unseen() {
    let (_s, url) = serve(config()).await;
    let (mut b, _, _) = join(&url, "Ben", token(8)).await;
    let junk = vec![7u8; 233];
    let short = placed([1.0; 3], 5).blob();
    let short = short[..short.len() - 1].to_vec();
    for (account, name, blob) in [(7, "junk", junk), (9, "cut short", short)] {
        let (mut a, id, spawn) = join(&url, "Ann", token(account)).await;
        let at = walked_with(&mut a, || blob.clone()).await;
        assert!(metres(at, spawn) < 0.1, "{name}: moved unseen to {at:?} from {spawn:?}");
        assert_eq!(newest_seen(&mut b, id).await, None, "{name}: sent on");
    }
    // one old tick over and over: the first pose shows her for a quarter of a second, and no more do
    let (mut a, id, spawn) = join(&url, "Ann", token(10)).await;
    let same = placed([1.0; 3], 77).blob();
    let at = walked_with(&mut a, || same.clone()).await;
    assert!(metres(at, spawn) < 0.25 * 7.5 + 0.5, "went {} m on one pose", metres(at, spawn));
    let seen_m = newest_seen(&mut b, id).await.expect("the first pose is sent on");
    assert!(metres(seen_m.map(|v| v / BLOCK_M), at) < 0.25 * 7.5 + 0.5);
    // and a client whose ticks rise walks all the way
    let (mut a, _, spawn) = join(&url, "Ann", token(11)).await;
    let at = walked_with(&mut a, || blob([1.0; 3])).await;
    assert!(metres(at, spawn) > 3.0, "at {at:?}");
}

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
const SHAPES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/shapes.json"));

/// The real palette, and a wall across the way at z = 8 with a doorway 4 wide: a door, `open` or
/// `shut`, up each side of it.
fn doorway(open: &str) -> Config {
    let mut boxes = vec![r#"{ "block": "grass", "from": [-100, -1, -100], "to": [100, -1, 100] }"#.to_string()];
    let mut add = |block: &str, x: [i32; 2], y: [i32; 2]| boxes.push(format!(r#"{{ "block": "{block}", "from": [{}, {}, 8], "to": [{}, {}, 8] }}"#, x[0], y[0], x[1], y[1]));
    add("stone", [-12, -3], [0, 11]);
    add("stone", [2, 12], [0, 11]);
    add("stone", [-2, 1], [9, 11]);
    add(&format!("planks_door_n_{open}_low"), [-2, -2], [0, 8]);
    add(&format!("planks_door_n_{open}_high"), [1, 1], [0, 8]);
    let mut c = config();
    c.palette = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
    c.blocks_json = Some(BLOCKS.into());
    c.seed = Some(format!(r#"{{ "world": {{ "sky": "void" }}, "boxes": [ {} ] }}"#, boxes.join(",")));
    c
}

#[tokio::test(flavor = "multi_thread")]
async fn authoritative_move_an_open_door_is_walked_through_and_a_shut_one_is_not() {
    for (open, through) in [("open", true), ("shut", false)] {
        let (_s, url) = serve(doorway(open)).await;
        let (mut a, _, spawn) = join(&url, "Ann", token(7)).await;
        assert!(spawn[0].abs() < 1.0 && spawn[2].abs() < 1.0, "the doorway is built for a spawn at the middle, not {spawn:?}");
        pose(&mut a).await;
        let last = walk(&mut a, 1, &[forward(); 60]).await;
        let at = moved_to(&mut a, last).await.at;
        assert_eq!(at[2] > 12.0, through, "{open} doors at z 8, the walk ended at {at:?}");
        assert!(at[1].abs() < 0.01, "left the floor: {at:?}");
    }
}
