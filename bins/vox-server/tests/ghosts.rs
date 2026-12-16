//! Two planet tiles that share an edge, with real clients (docs/design/planet-edges.md, E2f): a
//! player near the edge of one tile is drawn on the other, as a ghost. Tiles [3,1] and [0,1] meet
//! across the wrap of a 4 × 3 planet, and [1,1] and [2,1] across the middle; each check runs on
//! both pairs. A ghost is not a player: a world's status, its `max_players`, its witnesses and its
//! watchers never count it, and a witness is never shown.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    neighbour::GHOST_ID_BASE,
    planet::{Params, Planet},
    terrain::{Tile, tile_id},
    wire::{self, PROTOCOL, ToClient, ToServer, View, VoicePacket},
    world::ChunkKey,
};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Blocks from a tile's centre to its edge: a tile runs from -512 to 512 on x and z.
const EDGE: f32 = 512.0;
/// 20 m in blocks (a block is a quarter metre): where the players stand, from the shared edge.
const NEAR: f32 = 80.0;
/// Where a tile's own frame puts the neighbour one tile west: a tile is 1024 blocks across.
const ONE_TILE: [i32; 3] = [-1024, 0, 0];
/// 712 blocks (178 m) from the shared east edge of the sender's tile, past REACH (512 blocks): there
/// the exporter sends `gone`.
const FAR_WEST: f32 = -200.0;

fn palette() -> Vec<String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
    vox_core::palette_names(&text).unwrap()
}

fn planet() -> Arc<Planet> {
    Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap())
}

/// A world for tile `at` of `planet`, served on `listener` and linked with the tile whose listener
/// is at `peer` (the same secret on both). Positions are trusted, so a test can stand where it
/// needs; `edit` may change the config before the world starts.
fn tile(planet: Arc<Planet>, at: [i32; 2], listener: TcpListener, peer: SocketAddr, edit: impl FnOnce(&mut Config)) -> (Server, String, JoinHandle<()>) {
    let t = Tile::of_planet(&tile_id("earth", at), "earth", planet).unwrap();
    let mut cfg = Config::new(":memory:", palette());
    cfg.name = t.id();
    cfg.tile = Some(t);
    cfg.trust_moves = true;
    cfg.world_secret = Some("s3cret".into());
    cfg.link_base = Some(format!("ws://{peer}"));
    // nothing changes a block on its own: these tests are about ghosts, not the weather
    cfg.snow = false;
    cfg.wet = false;
    cfg.fire = false;
    edit(&mut cfg);
    let server = Server::start(cfg).unwrap();
    let url = format!("ws://{}/ws", listener.local_addr().unwrap());
    let router = server.router();
    let serving = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (server, url, serving)
}

/// Two linked tiles: `a` on `first`, `b` on `second`. `a` runs on its own runtime, so that dropping
/// it closes its connections: the link goes down as a real one does, not by a flag in a test.
struct Pair {
    a: Server,
    a_url: String,
    a_id: String,
    a_rt: Option<tokio::runtime::Runtime>,
    b: Server,
    b_url: String,
    b_id: String,
    b_serve: JoinHandle<()>,
}

async fn pair(first: [i32; 2], second: [i32; 2], edit_a: impl FnOnce(&mut Config), edit_b: impl FnOnce(&mut Config)) -> Pair {
    let planet = planet();
    let a_rt = tokio::runtime::Runtime::new().unwrap();
    let la = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    la.set_nonblocking(true).unwrap();
    let lb = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (la_addr, lb_addr) = (la.local_addr().unwrap(), lb.local_addr().unwrap());
    let (a, a_url, _) = {
        // entered, not blocked on: the test's own runtime is running this
        let _in = a_rt.enter();
        tile(planet.clone(), first, TcpListener::from_std(la).unwrap(), lb_addr, edit_a)
    };
    let (b, b_url, b_serve) = tile(planet, second, lb, la_addr, edit_b);
    Pair { a, a_url, a_id: tile_id("earth", first), a_rt: Some(a_rt), b, b_url, b_id: tile_id("earth", second), b_serve }
}

impl Pair {
    /// Takes `a` off the air: its runtime goes, and with it its listener and every connection.
    fn cut_a(&mut self) {
        if let Some(rt) = self.a_rt.take() {
            rt.shutdown_background();
        }
    }

    /// Stops both worlds and every listener.
    async fn shutdown(&mut self) {
        self.a.shutdown().await;
        self.b.shutdown().await;
        self.b_serve.abort();
        self.cut_a();
    }
}

impl Drop for Pair {
    fn drop(&mut self) {
        // a runtime cannot be dropped from inside another runtime's task, so a failing test ends its
        // tile this way instead
        self.cut_a();
    }
}

/// Is `server` linked with the world `other`?
fn linked_with(server: &Server, other: &str) -> bool {
    server.neighbours().iter().any(|n| n.world == other && n.linked)
}

/// Wait up to `secs` for `want`.
async fn until(secs: u64, mut want: impl FnMut() -> bool) -> bool {
    let end = tokio::time::Instant::now() + Duration::from_secs(secs);
    while tokio::time::Instant::now() < end {
        if want() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    want()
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

/// Messages from `ws` until `done` holds over them, or 10 s.
async fn until_msgs(ws: &mut Ws, done: impl Fn(&[ToClient]) -> bool) -> Vec<ToClient> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut msgs = Vec::new();
    while !done(&msgs) && tokio::time::Instant::now() < deadline {
        msgs.extend(gather(ws, 0.5).await);
    }
    msgs
}

/// Joins as `name`, with `view` sent before the hello, as a client that streams does.
async fn join(url: &str, name: &str) -> (Ws, Vec<ToClient>) {
    let view = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::View(view)).await;
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    let got = until_ready(&mut ws).await;
    (ws, got)
}

/// Whether `msgs` shows a ghost: a pose of a player on the ghost range.
fn shows_ghost(msgs: &[ToClient]) -> bool {
    msgs.iter().any(|m| matches!(m, ToClient::Pose { player, .. } if *player >= GHOST_ID_BASE))
}

/// The first ghost `msgs` introduces: its local id and name, from its `Joined`.
fn first_ghost(msgs: &[ToClient]) -> Option<(u32, String)> {
    msgs.iter().find_map(|m| match m {
        ToClient::Joined { player, name, .. } if *player >= GHOST_ID_BASE => Some((*player, name.clone())),
        _ => None,
    })
}

/// Two real players, `ann` on `first` and `bob` on `second`, linked; `bob` stands 20 m in from its
/// west edge (the edge `first` shares), and `ann` is the sender of the test's poses.
async fn ann_and_bob(p: &Pair) -> (Ws, Ws) {
    let (ann, _) = join(&p.a_url, "Ann").await;
    let (mut bob, _) = join(&p.b_url, "Bob").await;
    send(&mut bob, &ToServer::Pose { at: [-EDGE + NEAR, 0.0, 0.0], blob: vec![9] }).await;
    assert!(until(10, || linked_with(&p.a, &p.b_id) && linked_with(&p.b, &p.a_id)).await, "the tiles never linked");
    (ann, bob)
}

/// Both pairs: the sender's tile first, then the receiver's, each shares its east edge with the next.
const PAIRS: [([i32; 2], [i32; 2]); 2] = [([3, 1], [0, 1]), ([1, 1], [2, 1])];

#[tokio::test(flavor = "multi_thread")]
async fn a_player_sees_a_player_across_the_edge() {
    for (first, second) in PAIRS {
        let mut p = pair(first, second, |_| {}, |_| {}).await;
        let (mut ann, mut bob) = ann_and_bob(&p).await;
        // 20 m from the shared edge, on the sender's side
        send(&mut ann, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 0.0], blob: vec![1, 2, 3] }).await;
        let msgs = until_msgs(&mut bob, shows_ghost).await;
        let (local, name) = first_ghost(&msgs).unwrap_or_else(|| panic!("{first:?} -> {second:?}: no ghost Joined in {msgs:?}"));
        assert_eq!(name, "Ann", "{first:?} -> {second:?}");
        let joined = msgs.iter().position(|m| matches!(m, ToClient::Joined { player, .. } if *player == local));
        let elsewhere = msgs.iter().position(|m| matches!(m, ToClient::Elsewhere { player, offset } if *player == local && *offset == ONE_TILE));
        let pose = msgs.iter().position(|m| matches!(m, ToClient::Pose { player, blob } if *player == local && blob == &[1, 2, 3]));
        let (j, e, q) = (joined.unwrap(), elsewhere.unwrap_or_else(|| panic!("no Elsewhere {ONE_TILE:?}: {msgs:?}")), pose.unwrap_or_else(|| panic!("no Pose: {msgs:?}")));
        assert!(j < e && e < q, "Joined, Elsewhere, Pose in that order: {j} {e} {q}");
        p.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ghost_is_not_a_player() {
    for (first, second) in PAIRS {
        // the receiver has one seat, and Cy takes it first: the ghost is applied while Cy is in,
        // and it must not be counted in status or against the seat
        let mut p = pair(first, second, |_| {}, |c| c.max_players = 1).await;
        let (mut ann, _) = join(&p.a_url, "Ann").await;
        let (mut cy, _) = join(&p.b_url, "Cy").await;
        send(&mut cy, &ToServer::Pose { at: [-EDGE + NEAR, 0.0, 0.0], blob: vec![9] }).await;
        assert!(until(10, || linked_with(&p.a, &p.b_id) && linked_with(&p.b, &p.a_id)).await, "the tiles never linked");
        send(&mut ann, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 0.0], blob: vec![1, 2, 3] }).await;
        let msgs = until_msgs(&mut cy, shows_ghost).await;
        let (_, name) = first_ghost(&msgs).unwrap_or_else(|| panic!("{first:?} -> {second:?}: no ghost reached Cy: {msgs:?}"));
        assert_eq!(name, "Ann", "{first:?} -> {second:?}");
        let st = p.b.status().await.unwrap();
        assert_eq!(st.players, vec!["Cy".to_string()], "{first:?} -> {second:?}: a ghost is counted as a player");
        assert!(st.watchers == 0 && st.witnesses == 0, "{first:?} -> {second:?}: a ghost is counted as a watcher or witness");
        p.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_witness_is_not_a_ghost() {
    for (first, second) in PAIRS {
        let mut p = pair(first, second, |c| c.witnesses = vec!["ghost".into()], |_| {}).await;
        let (mut ann, mut bob) = ann_and_bob(&p).await;
        // the witness is named "ghost", and stands in the same reach; Ann is the control
        let (mut witness, _) = join(&p.a_url, "ghost").await;
        send(&mut witness, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 100.0], blob: vec![7] }).await;
        send(&mut ann, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 0.0], blob: vec![1, 2, 3] }).await;
        let mut msgs = until_msgs(&mut bob, shows_ghost).await;
        msgs.extend(gather(&mut bob, 1.5).await);
        let introduced: Vec<String> = msgs
            .iter()
            .filter_map(|m| match m {
                ToClient::Joined { player, name, .. } if *player >= GHOST_ID_BASE => Some(name.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(introduced, vec!["Ann".to_string()], "{first:?} -> {second:?}: only the control is a ghost");
        assert!(msgs.iter().all(|m| !matches!(m, ToClient::Pose { player, blob } if *player >= GHOST_ID_BASE && blob == &[7])), "{first:?} -> {second:?}: the witness's pose arrived");
        p.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ghost_is_dropped_on_link_down_and_on_leaving_reach() {
    for (first, second) in PAIRS {
        let mut p = pair(first, second, |_| {}, |_| {}).await;
        let (mut ann, mut bob) = ann_and_bob(&p).await;
        send(&mut ann, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 0.0], blob: vec![1, 2, 3] }).await;
        let msgs = until_msgs(&mut bob, shows_ghost).await;
        let (first_local, _) = first_ghost(&msgs).unwrap_or_else(|| panic!("{first:?} -> {second:?}: no ghost: {msgs:?}"));

        // Ann walks out of reach: the ghost is told to leave
        send(&mut ann, &ToServer::Pose { at: [FAR_WEST, 0.0, 0.0], blob: vec![1, 2, 3] }).await;
        let msgs = until_msgs(&mut bob, |m| m.iter().any(|x| matches!(x, ToClient::Left { player } if *player == first_local))).await;
        assert!(msgs.iter().any(|m| matches!(m, ToClient::Left { player } if *player == first_local)), "{first:?} -> {second:?}: no Left: {msgs:?}");

        // back in reach: the next ghost is a new one, introduced again
        send(&mut ann, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 0.0], blob: vec![4, 5] }).await;
        let mut msgs = until_msgs(&mut bob, shows_ghost).await;
        let (second_local, name) = first_ghost(&msgs).unwrap_or_else(|| panic!("{first:?} -> {second:?}: no ghost back in reach: {msgs:?}"));
        assert_eq!(name, "Ann", "{first:?} -> {second:?}");

        // Ann keeps posting a changed pose every 250 ms, so the 2 s silence cannot be what drops her ghost
        for i in 0..4u8 {
            send(&mut ann, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 0.0], blob: vec![6, i] }).await;
            msgs.extend(gather(&mut bob, 0.25).await);
        }
        assert!(msgs.iter().all(|m| !matches!(m, ToClient::Left { player } if *player == second_local)), "{first:?} -> {second:?}: the ghost left while Ann was in reach");

        // Ann's tile goes off the air with its connections. Her last pose is just before, so a silence
        // of 2 s would drop the ghost no sooner than 1.75 s after the cut: a Left within 1.2 s is the link.
        send(&mut ann, &ToServer::Pose { at: [EDGE - NEAR, 0.0, 0.0], blob: vec![7] }).await;
        p.cut_a();
        let msgs = gather(&mut bob, 1.2).await;
        assert!(msgs.iter().any(|m| matches!(m, ToClient::Left { player } if *player == second_local)), "{first:?} -> {second:?}: no Left within 1.2 s of the link going down: {msgs:?}");
        assert!(!linked_with(&p.b, &p.a_id), "{first:?} -> {second:?}: the link is still up");
        p.shutdown().await;
    }
}

/// A valid packet of speech on `channel`, numbered `seq`. The codes are silence: only its
/// identity is checked.
fn packet(channel: u8, seq: u32) -> VoicePacket {
    VoicePacket { channel, seq, samples: wire::VOICE_SAMPLES, pred: 0, index: 0, data: vec![0; wire::VOICE_BYTES] }
}

/// The id the server gave a joining player, from its `Welcome`.
fn you(msgs: &[ToClient]) -> u32 {
    msgs.iter()
        .find_map(|m| match m {
            ToClient::Welcome { you, .. } => Some(*you),
            _ => None,
        })
        .expect("no Welcome")
}

/// Whether `msgs` carries `want` from a ghost (a player id on the ghost range).
fn heard_ghost(msgs: &[ToClient], want: &VoicePacket) -> bool {
    msgs.iter().any(|m| matches!(m, ToClient::Voice { player, packet } if *player >= GHOST_ID_BASE && packet == want))
}

#[tokio::test(flavor = "multi_thread")]
async fn voice_crosses_the_edge() {
    for (first, second) in PAIRS {
        let mut p = pair(first, second, |_| {}, |_| {}).await;
        let (mut ann, ann_msgs) = join(&p.a_url, "Ann").await;
        let ann_id = you(&ann_msgs);
        let (mut dee, _) = join(&p.a_url, "Dee").await;
        let (mut bob, _) = join(&p.b_url, "Bob").await;
        let (mut cy, _) = join(&p.b_url, "Cy").await;
        // Ann stands 20 blocks in from the shared edge, so Bob (40 blocks in on the other side) is 60
        // blocks from her, inside the voice radius of 64; Cy (100 blocks in) is 120 away, outside it.
        // Dee is 20 blocks from Ann on Ann's own side.
        send(&mut bob, &ToServer::Pose { at: [-EDGE + 40.0, 0.0, 0.0], blob: vec![9] }).await;
        send(&mut cy, &ToServer::Pose { at: [-EDGE + 100.0, 0.0, 0.0], blob: vec![9] }).await;
        send(&mut dee, &ToServer::Pose { at: [EDGE - 40.0, 0.0, 0.0], blob: vec![9] }).await;
        assert!(until(10, || linked_with(&p.a, &p.b_id) && linked_with(&p.b, &p.a_id)).await, "{first:?} -> {second:?}: the tiles never linked");
        send(&mut ann, &ToServer::Pose { at: [EDGE - 20.0, 0.0, 0.0], blob: vec![1, 2, 3] }).await;
        let msgs = until_msgs(&mut bob, shows_ghost).await;
        assert!(first_ghost(&msgs).is_some(), "{first:?} -> {second:?}: Bob never saw Ann's ghost: {msgs:?}");

        // a nearby packet: Bob hears it as from a ghost, Dee (on Ann's side) hears it as from Ann, Cy not at all
        let near = packet(wire::VOICE_NEARBY, 1);
        send(&mut ann, &ToServer::Voice(near.clone())).await;
        let bob_msgs = until_msgs(&mut bob, |m| heard_ghost(m, &near)).await;
        assert!(heard_ghost(&bob_msgs, &near), "{first:?} -> {second:?}: Bob did not hear Ann across the edge: {bob_msgs:?}");
        let dee_msgs = gather(&mut dee, 0.5).await;
        assert!(dee_msgs.iter().any(|m| matches!(m, ToClient::Voice { player, packet } if *player == ann_id && *packet == near)), "{first:?} -> {second:?}: Dee did not hear Ann");
        let cy_msgs = gather(&mut cy, 1.0).await;
        assert!(cy_msgs.iter().all(|m| !matches!(m, ToClient::Voice { .. })), "{first:?} -> {second:?}: Cy heard a packet from 120 blocks away: {cy_msgs:?}");

        // a party packet: never exported, so Bob hears nothing from Ann (Ann is a guest with no party)
        let party = packet(wire::VOICE_PARTY, 2);
        send(&mut ann, &ToServer::Voice(party.clone())).await;
        let bob_msgs = gather(&mut bob, 1.0).await;
        assert!(!heard_ghost(&bob_msgs, &party) && bob_msgs.iter().all(|m| !matches!(m, ToClient::Voice { packet, .. } if *packet == party)), "{first:?} -> {second:?}: a party packet crossed the edge");
        p.shutdown().await;
    }
}
