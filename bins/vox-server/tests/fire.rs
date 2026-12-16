//! Fire over real WebSockets (docs/design/block-state.md §3 and §4): a placed `fire` block lights
//! the burnable blocks beside it, the fire spreads through leaves and ends as air, a restart goes
//! on with the fire it had, a player who joins mid-fire sees what the others see, and rain puts
//! out an exposed log. The test log burns 10 ticks (`QUICK_LOG`) and leaves 24, so each test is
//! short.
//!
//! Not here: plots (the plot rule needs plots from the directory, which a test cannot set; the
//! unit tests in `world.rs` (`fire_tests`) cover it) and snow on leaves (its weather needs
//! `VOX_WEATHER_PRESTEP`, a variable of the whole process; the snow unit tests cover it).

use std::{collections::BTreeSet, path::Path, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    Chunk, World,
    state::{ChunkStates, Kind},
    weather::{Keyframe, Weather},
    wire::{self, FIRE_PLAYER, PROTOCOL, ToClient, ToServer},
    world::{Cell, ChunkKey},
};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// The palette, in order: block ids are 1-based positions in it.
const PALETTE: [&str; 6] = ["grass", "stone", "leaves", "log", "planks", "fire"];
const LEAVES: u16 = 3;
const LOG_ID: u16 = 4;
const FIRE: u16 = 6;

/// The structure (on a grass floor at y -1): a 3x3x3 blob of leaves at x 2..=4, z 2..=4, y 0..=2;
/// a column of logs at x 5, z 3, y 0..=3 (touching the blob); and a second blob at x 10..=12 for
/// the cap test.
const LEAF: Cell = [4, 0, 2];
/// the fire block placed here touches the leaf `LEAF` and the log `LOG`
const FIRE_BESIDE: Cell = [5, 0, 2];
const LOG: Cell = [5, 0, 3];
/// the top of the log column: nothing is above it, so rain reaches it
const LOG_TOP: Cell = [5, 3, 3];
/// a fire block here touches only `LOG_TOP`
const FIRE_BY_TOP: Cell = [6, 3, 3];
/// a fire block here touches only the second blob
const FAR_FIRE: Cell = [13, 0, 3];

/// The log burns 10 ticks, not 120, so a burnt log is seen in seconds. Only `log` is named: every
/// other block keeps its built-in burn (`sim::default_burn`).
const QUICK_LOG: &str = r#"{ "blocks": [ { "name": "log", "burn": { "ticks": 10, "spread": 60, "leaves": "char" } } ] }"#;

fn leaves(c: Cell) -> bool {
    (0..=2).contains(&c[1]) && (2..=4).contains(&c[2]) && ((2..=4).contains(&c[0]) || (10..=12).contains(&c[0]))
}

/// The level: a grass floor, the two blobs and the log column, in a world with `weather`.
fn level(weather: &str) -> String {
    format!(
        r#"{{ "world": {{ "sky": "void", "weather": "{weather}" }}, "boxes": [
  {{ "block": "grass", "from": [-8, -1, -8], "to": [16, -1, 16] }},
  {{ "block": "leaves", "from": [2, 0, 2], "to": [4, 2, 4] }},
  {{ "block": "log", "from": [5, 0, 3], "to": [5, 3, 3] }},
  {{ "block": "leaves", "from": [10, 0, 2], "to": [12, 2, 4] }}
] }}"#
    )
}

fn config(db: &Path, weather: &str, quick: bool) -> Config {
    let mut c = Config::new(db, PALETTE.map(String::from).to_vec());
    c.name = "test".into();
    c.seed = Some(level(weather));
    c.trust_moves = true;
    c.flush_every = Duration::from_millis(200);
    if quick {
        c.blocks_json = Some(QUICK_LOG.into());
    }
    c
}

/// A directory of its own for one test, empty.
fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vox-fire-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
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

async fn recv(ws: &mut Ws) -> ToClient {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("timed out").unwrap().unwrap();
        if let Message::Binary(b) = m {
            return wire::decode(&b).unwrap();
        }
    }
}

fn deadline(secs: u64) -> std::time::Instant {
    std::time::Instant::now() + Duration::from_secs(secs)
}

/// Reads messages until `f` says yes (true) or the deadline passes (false). Every message is
/// shown to `f`, so a caller can keep its own view of the world up to date in it.
async fn pump(ws: &mut Ws, until: std::time::Instant, mut f: impl FnMut(&ToClient) -> bool) -> bool {
    loop {
        let Some(left) = until.checked_duration_since(std::time::Instant::now()) else { return false };
        let Ok(next) = tokio::time::timeout(left, ws.next()).await else { return false };
        let Some(m) = next else { panic!("the server closed the socket") };
        if let Message::Binary(b) = m.unwrap()
            && f(&wire::decode::<ToClient>(&b).unwrap())
        {
            return true;
        }
    }
}

/// The cell at index `i` of chunk `key` (`world::index`: y, then z, then x, each 0 to 31).
fn cell_of(key: ChunkKey, i: u16) -> Cell {
    let o = key.origin();
    let i = i32::from(i);
    let c = vox_core::world::CHUNK;
    [o[0] + i % c, o[1] + i / (c * c), o[2] + (i / c) % c]
}

/// What one player has seen: the world as its messages have made it, every cell it has seen
/// burning, and every fire edit that turned a cell to air.
struct Watch {
    world: World,
    ever_lit: BTreeSet<Cell>,
    fire_air: BTreeSet<Cell>,
    fire_edits: usize,
}

impl Watch {
    fn see(&mut self, m: &ToClient) {
        match m {
            ToClient::Chunk { key, version, data } => self.world.put_chunk(*key, Chunk::decode(data, *version).unwrap()),
            ToClient::ChunkState { key, data } => {
                let s = ChunkStates::decode(data).unwrap();
                for (i, kind, v) in s.iter() {
                    if matches!(kind, Kind::Burning) && v != 0 {
                        self.ever_lit.insert(cell_of(*key, i));
                    }
                }
                self.world.put_states(*key, s);
            }
            ToClient::Edits(list) => {
                for a in list {
                    if a.player == FIRE_PLAYER {
                        self.fire_edits += 1;
                        if a.block == 0 {
                            self.fire_air.insert(a.cell);
                        }
                    }
                    self.world.set(a.cell, a.block);
                }
            }
            ToClient::State(list) => {
                for ch in list {
                    if ch.kind == Kind::Burning as u8 && ch.value != 0 {
                        self.ever_lit.insert(ch.cell);
                    }
                    self.world.apply_state_change(ch);
                }
            }
            _ => {}
        }
    }

    /// The cells seen burning that still are.
    fn lit_now(&self) -> Vec<Cell> {
        self.ever_lit.iter().copied().filter(|&c| self.world.state(c, Kind::Burning) != 0).collect()
    }

    /// Something burned, and nothing burns now.
    fn settled(&self) -> bool {
        !self.ever_lit.is_empty() && self.lit_now().is_empty()
    }
}

/// Joins as a guest. Returns the socket, the player's view of the world and every message up to
/// `Ready`.
async fn join(url: &str, name: &str) -> (Ws, Watch, Vec<ToClient>) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    let ToClient::Welcome { bounds, palette, .. } = recv(&mut ws).await else { panic!("no welcome") };
    let mut watch = Watch { world: World::new(bounds, palette.len() as u16), ever_lit: BTreeSet::new(), fire_air: BTreeSet::new(), fire_edits: 0 };
    let mut out = Vec::new();
    loop {
        let m = recv(&mut ws).await;
        watch.see(&m);
        let ready = matches!(m, ToClient::Ready);
        out.push(m);
        if ready {
            return (ws, watch, out);
        }
    }
}

/// Stand near the structure, so edits there are in reach.
async fn stand(ws: &mut Ws) {
    send(ws, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
}

/// Places a block as this player and waits for the world to echo it.
async fn place(ws: &mut Ws, watch: &mut Watch, cell: Cell, block: u16) {
    send(ws, &ToServer::Edit { id: 1, cell, block }).await;
    let echoed = pump(ws, deadline(5), |m| {
        watch.see(m);
        if let ToClient::Refused { why, .. } = m {
            panic!("edit at {cell:?} refused: {why:?}");
        }
        matches!(m, ToClient::Edits(list) if list.iter().any(|a| a.cell == cell && a.block == block))
    })
    .await;
    assert!(echoed, "the edit at {cell:?} was not echoed");
}

/// The rain at the middle of chunk 0 (its centre, in metres), for a keyframe.
fn rain_at(k: &Keyframe) -> Option<f32> {
    Weather::from_keyframe(k).ok().map(|w| w.air([4.0, 4.0, 4.0]).rain)
}

#[tokio::test]
async fn ignition_spreads_and_burns_out() {
    let d = dir("ignite");
    let (server, url) = serve(config(&d.join("world.db"), "clear", true)).await;
    let (mut ws, mut watch, _) = join(&url, "Ann").await;
    stand(&mut ws).await;
    place(&mut ws, &mut watch, FIRE_BESIDE, FIRE).await;
    let done = pump(&mut ws, deadline(40), |m| {
        watch.see(m);
        watch.settled()
    })
    .await;
    assert!(done, "the fire did not burn out; still burning: {:?}", watch.lit_now());

    // the cells beside the fire caught at once
    assert!(watch.ever_lit.contains(&LEAF) && watch.ever_lit.contains(&LOG));
    // every leaf that burned was taken to air by the fire, and the log is charred, not gone
    for c in watch.ever_lit.iter().filter(|c| leaves(**c)) {
        assert!(watch.fire_air.contains(c), "{c:?} burnt but no fire edit took it to air");
        assert_eq!(watch.world.get(*c), 0, "{c:?} is air");
    }
    assert_eq!(watch.world.state(LOG, Kind::Char), 255, "the log burnt out");
    assert_eq!(watch.world.get(LOG), LOG_ID, "a burnt log stays as a block");
    assert_eq!(watch.world.get(FIRE_BESIDE), FIRE, "the fire block stays");
    server.shutdown().await;
}

#[tokio::test]
async fn no_fire_block_no_fire() {
    let d = dir("nofire");
    let (server, url) = serve(config(&d.join("world.db"), "clear", true)).await;
    let (mut ws, mut watch, _) = join(&url, "Ann").await;
    stand(&mut ws).await;
    pump(&mut ws, deadline(5), |m| {
        watch.see(m);
        false
    })
    .await;
    assert!(watch.ever_lit.is_empty(), "something burned: {:?}", watch.ever_lit);
    assert_eq!(watch.fire_edits, 0, "fire made an edit");
    assert_eq!(watch.world.get(LEAF), LEAVES, "the leaves are still there");
    server.shutdown().await;
}

#[tokio::test]
async fn fire_off_flag_burns_nothing() {
    let d = dir("off");
    let mut cfg = config(&d.join("world.db"), "clear", true);
    cfg.fire = false;
    let (server, url) = serve(cfg).await;
    let (mut ws, mut watch, _) = join(&url, "Ann").await;
    stand(&mut ws).await;
    place(&mut ws, &mut watch, FIRE_BESIDE, FIRE).await;
    pump(&mut ws, deadline(5), |m| {
        watch.see(m);
        false
    })
    .await;
    assert_eq!(watch.world.get(FIRE_BESIDE), FIRE, "the fire block is placed");
    assert!(watch.ever_lit.is_empty(), "with fire off, something burned: {:?}", watch.ever_lit);
    assert_eq!(watch.fire_edits, 0, "with fire off, fire made an edit");
    server.shutdown().await;
}

#[tokio::test]
async fn restart_continues_the_fire() {
    let d = dir("restart");
    let db = d.join("world.db");
    let (server, url) = serve(config(&db, "clear", true)).await;
    let (mut ws, mut watch, _) = join(&url, "Ann").await;
    stand(&mut ws).await;
    place(&mut ws, &mut watch, FIRE_BESIDE, FIRE).await;
    let lit = pump(&mut ws, deadline(10), |m| {
        watch.see(m);
        !watch.lit_now().is_empty()
    })
    .await;
    assert!(lit, "nothing caught fire");
    server.shutdown().await;

    // the same database: the fire is woken with the chunk and goes on
    let (server, url) = serve(config(&db, "clear", true)).await;
    let (mut ws, mut after, msgs) = join(&url, "Bea").await;
    let key = ChunkKey([0, 0, 0]);
    let at = msgs.iter().position(|m| matches!(m, ToClient::Chunk { key: k, .. } if *k == key)).expect("the chunk is sent");
    assert!(matches!(msgs.get(at + 1), Some(ToClient::ChunkState { key: k, .. }) if *k == key), "its states come straight after it");
    let lit_again = after.lit_now();
    assert!(!lit_again.is_empty(), "the fire came back with its chunk");
    assert!(lit_again.iter().all(|&c| leaves(c) || c == LOG), "burning outside the structure: {lit_again:?}");

    let done = pump(&mut ws, deadline(40), |m| {
        after.see(m);
        after.settled()
    })
    .await;
    assert!(done, "the fire did not end after the restart; still burning: {:?}", after.lit_now());
    assert_eq!(after.world.get(LEAF), 0, "the leaf the fire started on is air");
    assert_eq!(after.world.state(LOG, Kind::Char), 255, "the log burnt out");
    server.shutdown().await;
}

#[tokio::test]
async fn a_player_who_joins_mid_fire_sees_what_the_others_see() {
    let d = dir("late");
    let (server, url) = serve(config(&d.join("world.db"), "clear", true)).await;
    let (mut a, mut wa, _) = join(&url, "Ann").await;
    stand(&mut a).await;
    place(&mut a, &mut wa, FIRE_BESIDE, FIRE).await;
    let lit = pump(&mut a, deadline(10), |m| {
        wa.see(m);
        !wa.lit_now().is_empty()
    })
    .await;
    assert!(lit, "nothing caught fire");

    let (mut b, mut wb, _) = join(&url, "Bea").await;
    stand(&mut b).await;
    assert!(!wb.lit_now().is_empty(), "the fire was still burning when Bea joined");

    let a_done = pump(&mut a, deadline(40), |m| {
        wa.see(m);
        wa.settled()
    })
    .await;
    assert!(a_done, "Ann: the fire did not end");
    let b_done = pump(&mut b, deadline(40), |m| {
        wb.see(m);
        wb.settled()
    })
    .await;
    assert!(b_done, "Bea: the fire did not end");

    // the same blocks and states over the structure, for both of them
    for x in 0..=6 {
        for y in -1..=3 {
            for z in 0..=5 {
                let c = [x, y, z];
                assert_eq!(wa.world.get(c), wb.world.get(c), "block at {c:?}");
                for kind in [Kind::Burning, Kind::Char, Kind::Snow, Kind::PlantChar] {
                    assert_eq!(wa.world.state(c, kind), wb.world.state(c, kind), "{kind:?} at {c:?}");
                }
            }
        }
    }
    assert_eq!(wa.world.get(LEAF), 0, "the leaf is air");
    assert_eq!(wa.world.state(LOG, Kind::Char), 255, "the log burnt out");
    assert!(wa.fire_air.contains(&LEAF), "Ann saw the fire take the leaf");
    server.shutdown().await;
}

#[tokio::test]
async fn fire_cap_still_burns_everything_out() {
    let d = dir("cap");
    let mut cfg = config(&d.join("world.db"), "clear", false);
    cfg.fire_cap = 2;
    let (server, url) = serve(cfg).await;
    let (mut ws, mut watch, _) = join(&url, "Ann").await;
    stand(&mut ws).await;
    place(&mut ws, &mut watch, FAR_FIRE, FIRE).await;
    let done = pump(&mut ws, deadline(60), |m| {
        watch.see(m);
        watch.settled()
    })
    .await;
    assert!(done, "the fire did not burn out; still burning: {:?}", watch.lit_now());
    // with a cap of 2 the fire spreads slowly, but the burnout is not capped: every cell it
    // reached is air at the end
    assert!(watch.ever_lit.len() >= 3, "the fire spread to {} cells", watch.ever_lit.len());
    for c in &watch.ever_lit {
        assert!(leaves(*c), "{c:?} is not part of the second blob");
        assert!(watch.fire_air.contains(c), "{c:?} burnt but no fire edit took it to air");
        assert_eq!(watch.world.get(*c), 0, "{c:?} is air");
    }
    server.shutdown().await;
}

#[tokio::test]
async fn rain_puts_out_an_exposed_log() {
    let d = dir("rain");
    let (server, url) = serve(config(&d.join("world.db"), "storm", false)).await;
    let (mut ws, mut watch, out) = join(&url, "Ann").await;
    stand(&mut ws).await;

    // rain needs 0.5 mm/h at the chunk's centre (`sim::Env::from_air`); the storm's rain comes and
    // goes, so a world with none at the first keyframe is skipped rather than failed
    let mut rain = out.iter().find_map(|m| match m {
        ToClient::Weather(k) => rain_at(k),
        _ => None,
    });
    if rain.is_none() {
        pump(&mut ws, deadline(5), |m| {
            if let ToClient::Weather(k) = m {
                rain = rain_at(k);
            }
            rain.is_some()
        })
        .await;
    }
    if rain.is_none_or(|r| r < 0.5) {
        eprintln!("skipped: no rain at the chunk's centre ({rain:?} mm/h) within 5 s");
        server.shutdown().await;
        return;
    }

    place(&mut ws, &mut watch, FIRE_BY_TOP, FIRE).await;
    // rain can put the fire out in the very tick it lights the log, so the outcome is what is
    // waited for, not the lit state
    let out_by_rain = pump(&mut ws, deadline(30), |m| {
        watch.see(m);
        let char_ = watch.world.state(LOG_TOP, Kind::Char);
        assert_ne!(char_, 255, "the log burnt out, so rain did not put the fire out");
        char_ != 0
    })
    .await;
    assert!(out_by_rain, "rain did not put out the fire on the log top");
    assert_eq!(watch.world.state(LOG_TOP, Kind::Char), 128, "rain leaves the char at 128");
    assert!(!watch.lit_now().contains(&LOG_TOP), "the log top is not burning");
    assert!(!watch.fire_air.contains(&LOG_TOP), "the log is not taken to air");
    server.shutdown().await;
}
