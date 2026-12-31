//! A load tester for a Vox world (audit 2026-12-19, item 3). `--bots N` headless guests join,
//! random-walk inside a square, send a `Pose` at 30 Hz like the real client, and count what the
//! world sends back. A table of load per N comes out, with a CSV beside it.
//!
//! Without `--world` it starts a world in this process (a flat floor, `trust_moves`, so the move
//! check does not stop the walkers) and reads the world thread's own sim times from
//! `Server::stats()`. With `--world <ws url>` it only drives bots, and the sim columns stay blank.
//!
//! `--input shadow|authoritative` drives the server's walk (`input.rs`): the bots sign in, fly to
//! courses of stairs and columns spread over `--spread-m`, walk a fixed route and send `Input` with
//! their poses; the world checks moves instead of trusting them. The table's `walk_diverge_max_m`
//! is then a load figure, not the owner gate for `--authoritative-moves` (see `input.rs`).
//!
//! Exit status is 0 only if no bot was dropped (no `Bye`, no socket lost before the end, no bot
//! that failed to join) and the in-process world logged no warning (it reports a reliable message
//! lost to a slow client only that way). A bot sent `Correct` more than once gets a warning line,
//! which does not change the status. Usage: [`USAGE`].

mod input;

use std::collections::{BTreeMap, HashMap};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use input::{Course, InputMode, Walker};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use vox_art::Rng;
use vox_core::auth::{self, Character, Claims, SigningKey};
use vox_core::movement::STEP_HZ;
use vox_core::moves::Falling;
use vox_core::pose::{Felt, Node, Packed, Placed, Pose, Rot};
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer, View};
use vox_core::BLOCK_M;
use vox_core::world::{CHUNK, ChunkKey};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::Layer as _;
use vox_server::{Config, Server};

const USAGE: &str = "vox-bots --bots 50 --seconds 30 [--spread-m 40] [--view-radius-m 128] \
[--csv out.csv] [--world ws://host/ws] [--input off|shadow|authoritative] [--shadow-walk on|off]
--shadow-walk (on here, off in a real world's defaults): off steps no walk for players the world does
not own, to compare the cost of --input shadow with and without it.
--input shadow or authoritative: signed-in bots also send move commands to an in-process world that
checks moves. Their walk_diverge_max_m is a load figure (the bots model the server with its own
step); it is NOT the gate for --authoritative-moves, which needs a real client in shadow mode.
The route keeps bots apart (while each has its own course), so the figure leaves out pushes
between players. With authoritative the bots take every Moved, so the figure there says nothing.";
/// The seed of the key the in-process world takes sign-ins from. It opens only that world.
const KEY_SEED: [u8; 32] = [0xB0; 32];
/// The size of a real client's pose blob (`Placed` plus the packed skeleton), in bytes.
const POSE_BLOB_LEN: usize = 247;
/// The client's pose rate (`proto::POSE_HZ`) as a tick length.
const POSE_EVERY: Duration = Duration::from_millis(33);
/// How fast a bot walks, in metres a second, and how often it picks a new heading, in seconds.
const WALK_SPEED: f32 = 4.5;
const TURN_EVERY: f32 = 2.0;
/// Seconds between table rows.
const ROW_EVERY: f64 = 5.0;
/// How long to wait for every bot to join before measuring anyway.
const JOIN_GRACE: Duration = Duration::from_secs(60);
/// The gap between bots' connects, so a hundred do not arrive in one instant.
const STAGGER: Duration = Duration::from_millis(10);
/// The widest `--spread-m`. The floor is one level box, which the level loader caps at 200 m
/// corner to corner, and the world's default bounds are +-128 m.
const MAX_SPREAD_M: f32 = 60.0;
/// Pose age is kept in 0.1 ms buckets up to two seconds.
const BUCKET_US: u64 = 100;
const BUCKETS: usize = 20_000;

fn now_us() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_micros() as u64
}

// ---- the walk ---------------------------------------------------------------------------

/// A random walk inside a square of half-side `spread` metres round the origin.
struct Walk {
    x: f32,
    z: f32,
    heading: f32,
    left: f32,
    spread: f32,
    rng: Rng,
}

impl Walk {
    fn new(seed: u64, spread: f32) -> Walk {
        let mut rng = Rng::new(seed);
        let (x, z) = (rng.range(-spread, spread), rng.range(-spread, spread));
        let heading = rng.range(0.0, std::f32::consts::TAU);
        Walk { x, z, heading, left: TURN_EVERY, spread, rng }
    }

    /// Move for `dt` seconds. A new heading every [`TURN_EVERY`]; at the edge, stop on it and turn
    /// back inwards (within a radian of the way to the centre, so the next step leaves the edge).
    fn step(&mut self, dt: f32) {
        self.left -= dt;
        if self.left <= 0.0 {
            self.heading = self.rng.range(0.0, std::f32::consts::TAU);
            self.left = TURN_EVERY;
        }
        self.x += self.heading.cos() * WALK_SPEED * dt;
        self.z += self.heading.sin() * WALK_SPEED * dt;
        if self.x.abs() > self.spread || self.z.abs() > self.spread {
            self.x = self.x.clamp(-self.spread, self.spread);
            self.z = self.z.clamp(-self.spread, self.spread);
            self.heading = (-self.z).atan2(-self.x) + self.rng.range(-1.0, 1.0);
        }
    }
}

/// A pose blob of about the real size, as a client writes it: the position in metres, the send time as
/// its tick (which rises, as a client's does), and nodes to fill it.
fn pose_blob(at_m: [f32; 3], stamp_us: u64, felt: Option<&Felt>) -> Vec<u8> {
    let root = Packed { rot: Rot(3, [0; 3]), pos: [0; 3], scale: [1024; 3] };
    let mut p = Placed { at: at_m, yaw: 0.0, pose: Pose { tick: stamp_us, who: 1, root, camera: None, face: 0, nodes: Vec::new() } };
    // a node that says nothing is four bytes
    let fill = POSE_BLOB_LEN.saturating_sub(p.blob().len()) / 4;
    p.pose.nodes = vec![Node { i: 0, rot: None, pos: None, scale: None }; fill];
    felt.map_or_else(|| p.blob(), |f| p.blob_with(f))
}

/// The send time a pose blob carries, if it is one.
fn blob_stamp(blob: &[u8]) -> Option<u64> {
    vox_core::pose::tick_of(blob)
}

fn chunk_of(p: [f32; 3]) -> ChunkKey {
    let c = |v: f32| (v / CHUNK as f32).floor() as i32;
    ChunkKey([c(p[0]), c(p[1]), c(p[2])])
}

// ---- measuring --------------------------------------------------------------------------

/// A histogram of pose ages, so a run of a hundred bots keeps a fixed amount of memory.
#[derive(Clone)]
struct Hist {
    counts: Vec<u64>,
    n: u64,
}

impl Hist {
    fn new() -> Hist {
        Hist { counts: vec![0; BUCKETS], n: 0 }
    }

    fn record_us(&mut self, us: u64) {
        let i = ((us / BUCKET_US) as usize).min(BUCKETS - 1);
        self.counts[i] += 1;
        self.n += 1;
    }

    fn merge(&mut self, other: &Hist) {
        for (a, b) in self.counts.iter_mut().zip(&other.counts) {
            *a += b;
        }
        self.n += other.n;
    }

    /// The `p`th percentile (nearest rank) in milliseconds, to 0.1 ms; None with no samples.
    fn percentile_ms(&self, p: f64) -> Option<f64> {
        if self.n == 0 {
            return None;
        }
        let rank = ((p / 100.0 * self.n as f64).ceil() as u64).clamp(1, self.n);
        let mut seen = 0;
        for (i, c) in self.counts.iter().enumerate() {
            seen += c;
            if seen >= rank {
                return Some(i as f64 * BUCKET_US as f64 / 1000.0);
            }
        }
        None
    }
}

/// One table row: what the bots saw over `secs`.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    bots: u64,
    secs: f64,
    rx_kbit_s_per_bot: f64,
    poses_rx_s_per_bot: f64,
    pose_age_p50_ms: Option<f64>,
    pose_age_p95_ms: Option<f64>,
    dropped: u64,
    sim: Sim,
}

/// The world thread's own figures for a row; None where there are none (an external world, no new
/// stats window, and the fast and walk figures with `--input off`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Sim {
    sim_ms_avg: Option<f64>,
    sim_ms_max: Option<f64>,
    fast_ms_avg: Option<f64>,
    walk_diverge_max_m: Option<f64>,
    /// read beside `walk_diverge_max_m`: a reseed hides a distance over 3 m from it
    walk_reseeds: Option<u64>,
    walk_dropped: Option<u64>,
}

fn opt_count(v: Option<u64>, blank: &str) -> String {
    v.map_or(blank.to_string(), |v| v.to_string())
}

fn opt(v: Option<f64>, blank: &str) -> String {
    opt_to(v, blank, 2)
}

fn opt_to(v: Option<f64>, blank: &str, places: usize) -> String {
    v.map_or(blank.to_string(), |v| format!("{v:.places$}"))
}

fn table_header() -> String {
    format!(
        "{:<5} {:>5} {:>6} {:>10} {:>10} {:>9} {:>9} {:>7} {:>10} {:>10} {:>11} {:>18} {:>12} {:>12}",
        "row", "bots", "secs", "rx_kbit/s", "poses_rx/s", "age_p50ms", "age_p95ms", "dropped", "sim_ms_avg", "sim_ms_max", "fast_ms_avg", "walk_diverge_max_m", "walk_reseeds", "walk_dropped"
    )
}

/// `label` is `int` for a row of one interval, `total` for the whole run.
fn table_row(label: &str, r: &Row) -> String {
    format!(
        "{:<5} {:>5} {:>6.1} {:>10.1} {:>10.1} {:>9} {:>9} {:>7} {:>10} {:>10} {:>11} {:>18} {:>12} {:>12}",
        label,
        r.bots,
        r.secs,
        r.rx_kbit_s_per_bot,
        r.poses_rx_s_per_bot,
        opt(r.pose_age_p50_ms, "-"),
        opt(r.pose_age_p95_ms, "-"),
        r.dropped,
        opt(r.sim.sim_ms_avg, "-"),
        opt(r.sim.sim_ms_max, "-"),
        opt_to(r.sim.fast_ms_avg, "-", 3),
        opt_to(r.sim.walk_diverge_max_m, "-", 4),
        opt_count(r.sim.walk_reseeds, "-"),
        opt_count(r.sim.walk_dropped, "-"),
    )
}

const CSV_HEADER: &str =
    "bots,secs,rx_kbit_s_per_bot,poses_rx_s_per_bot,pose_age_p50_ms,pose_age_p95_ms,dropped,sim_ms_avg,sim_ms_max,fast_ms_avg,walk_diverge_max_m,row,walk_reseeds,walk_dropped";

/// `label` is the table's: the `row` column tells the whole run's `total` from the `int` rows.
fn csv_row(label: &str, r: &Row) -> String {
    format!(
        "{},{:.1},{:.2},{:.2},{},{},{},{},{},{},{},{},{},{}",
        r.bots,
        r.secs,
        r.rx_kbit_s_per_bot,
        r.poses_rx_s_per_bot,
        opt(r.pose_age_p50_ms, ""),
        opt(r.pose_age_p95_ms, ""),
        r.dropped,
        opt(r.sim.sim_ms_avg, ""),
        opt(r.sim.sim_ms_max, ""),
        opt_to(r.sim.fast_ms_avg, "", 3),
        opt_to(r.sim.walk_diverge_max_m, "", 4),
        label,
        opt_count(r.sim.walk_reseeds, ""),
        opt_count(r.sim.walk_dropped, ""),
    )
}

/// Everything the bots count, shared with the reporter. Counts only go up.
struct Shared {
    /// bumped when measuring starts, so a bot drops the ages it held from before
    measure_gen: AtomicU64,
    rx_bytes: AtomicU64,
    rx_msgs: AtomicU64,
    poses: AtomicU64,
    dropped: AtomicU64,
    ready: AtomicU64,
    /// bots that are ready or failed to join
    settled: AtomicU64,
    stop: AtomicBool,
    /// pose ages since the reporter last took them
    ages: Mutex<Hist>,
    /// times each bot was sent `Correct`, by its number
    corrects: Mutex<BTreeMap<usize, u32>>,
    /// by the first byte of a message (its variant number): messages and bytes
    kind_msgs: Vec<AtomicU64>,
    kind_bytes: Vec<AtomicU64>,
}

impl Shared {
    fn new() -> Shared {
        let col = || (0..256).map(|_| AtomicU64::new(0)).collect();
        Shared {
            measure_gen: AtomicU64::new(0),
            rx_bytes: AtomicU64::new(0),
            rx_msgs: AtomicU64::new(0),
            poses: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            ready: AtomicU64::new(0),
            settled: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            ages: Mutex::new(Hist::new()),
            corrects: Mutex::new(BTreeMap::new()),
            kind_msgs: col(),
            kind_bytes: col(),
        }
    }

    fn count(&self, bytes: &[u8]) {
        self.rx_bytes.fetch_add(bytes.len() as u64, Relaxed);
        self.rx_msgs.fetch_add(1, Relaxed);
        let k = bytes.first().copied().unwrap_or(0) as usize;
        self.kind_msgs[k].fetch_add(1, Relaxed);
        self.kind_bytes[k].fetch_add(bytes.len() as u64, Relaxed);
    }
}

/// The first byte (postcard's variant number) of the `ToClient` messages the bots tell apart,
/// taken from encoding samples so nothing here repeats the enum's order.
struct Kinds {
    pose: u8,
    bye: u8,
    left: u8,
    correct: u8,
    moved: u8,
}

impl Kinds {
    fn new() -> Kinds {
        let first = |m: ToClient| wire::encode(&m)[0];
        Kinds {
            pose: first(ToClient::Pose { player: 0, blob: Vec::new() }),
            bye: first(ToClient::Bye { why: String::new() }),
            left: first(ToClient::Left { player: 0 }),
            correct: first(ToClient::Correct { at: [0.0; 3] }),
            moved: first(ToClient::Moved { seq: 0, at: [0.0; 3], vy: 0.0, move_v: [0.0; 2], grounded: false }),
        }
    }
}

/// Names for the kinds the summary prints.
fn kind_names() -> Vec<(u8, &'static str)> {
    let first = |m: ToClient| wire::encode(&m)[0];
    vec![
        (first(ToClient::Chunk { key: ChunkKey([0; 3]), version: 0, data: Vec::new() }), "Chunk"),
        (first(ToClient::Ready), "Ready"),
        (first(ToClient::Edits(Vec::new())), "Edits"),
        (first(ToClient::Joined { player: 0, name: String::new(), avatar: Vec::new() }), "Joined"),
        (first(ToClient::Left { player: 0 }), "Left"),
        (first(ToClient::Pose { player: 0, blob: Vec::new() }), "Pose"),
        (first(ToClient::Bye { why: String::new() }), "Bye"),
        (first(ToClient::Correct { at: [0.0; 3] }), "Correct"),
        (first(ToClient::Moved { seq: 0, at: [0.0; 3], vy: 0.0, move_v: [0.0; 2], grounded: false }), "Moved"),
    ]
}

// ---- one bot ----------------------------------------------------------------------------

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Cfg {
    url: String,
    spread_m: f32,
    /// chunks of full detail to ask for; None sends no `View`
    view_chunks: Option<u16>,
    /// the key and the course of an `--input` run; None with `--input off`
    input: Option<Input>,
}

struct Input {
    mode: InputMode,
    key: SigningKey,
    course: Course,
}

/// A sign-in token for bot `i`, its own account, good for an hour.
fn token(i: usize, key: &SigningKey) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let claims = Claims { account: i as u64 + 1, name: format!("bot{i}"), character: Character::default(), issued: now, expires: now + 3600 };
    auth::sign(&claims, key)
}

/// What the world said of itself and of this player while joining.
struct Joined {
    ws: Ws,
    you: u32,
    spawn: [f32; 3],
    block_size: f32,
    /// the world's settings, as JSON
    settings: String,
}

fn view(centre: ChunkKey, chunks: u16) -> ToServer {
    ToServer::View(View { centre, radius: chunks, rings: 0, budget_kbps: 0 })
}

async fn send(tx: &mut (impl SinkExt<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin), m: &ToServer) -> Result<(), String> {
    tx.send(Message::Binary(wire::encode(m).into())).await.map_err(|e| e.to_string())
}

/// Connect, say hello (as a guest, or signed in with `--input`) and read until `Ready`.
async fn join(i: usize, cfg: &Cfg, sh: &Shared) -> Result<Joined, String> {
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(15), connect_async(&cfg.url))
        .await
        .map_err(|_| "connect timed out".to_string())?
        .map_err(|e| e.to_string())?;
    // The real client sends with no delay (`vox-link`); without it Nagle's batching of small
    // writes would be counted as pose age.
    if let tokio_tungstenite::MaybeTlsStream::Plain(s) = ws.get_mut() {
        let _ = s.set_nodelay(true);
    }
    if let Some(r) = cfg.view_chunks {
        send(&mut ws, &view(ChunkKey([0; 3]), r)).await?;
    }
    let token = cfg.input.as_ref().map(|p| token(i, &p.key));
    let hello = ToServer::Hello { protocol: PROTOCOL, name: format!("bot{i}"), avatar: vec![], token, resume: None };
    send(&mut ws, &hello).await?;
    let (mut you, mut spawn, mut block_size, mut settings) = (0, [0.0; 3], BLOCK_M, String::new());
    loop {
        let m = tokio::time::timeout(Duration::from_secs(30), ws.next())
            .await
            .map_err(|_| "no Ready in 30 s".to_string())?
            .ok_or("closed before Ready")?
            .map_err(|e| e.to_string())?;
        if let Message::Binary(b) = m {
            sh.count(&b);
            match wire::decode::<ToClient>(&b) {
                Ok(ToClient::Welcome { you: y, spawn: s, block_size: b, settings: t, .. }) => (you, spawn, block_size, settings) = (y, s, b, t),
                Ok(ToClient::Ready) => return Ok(Joined { ws, you, spawn, block_size, settings }),
                Ok(ToClient::Bye { why }) => return Err(format!("Bye: {why}")),
                _ => {}
            }
        }
    }
}

/// One bot's whole life. A failure before the end counts it as dropped.
async fn bot(i: usize, cfg: Arc<Cfg>, kinds: Arc<Kinds>, sh: Arc<Shared>) {
    let joined = match join(i, &cfg, &sh).await {
        Ok(j) => j,
        Err(e) => {
            sh.dropped.fetch_add(1, Relaxed);
            sh.settled.fetch_add(1, Relaxed);
            eprintln!("bot{i} could not join: {e}");
            return;
        }
    };
    sh.ready.fetch_add(1, Relaxed);
    sh.settled.fetch_add(1, Relaxed);
    if let Err(e) = play(i, joined, &cfg, &kinds, &sh).await
        && !sh.stop.load(Relaxed)
    {
        sh.dropped.fetch_add(1, Relaxed);
        eprintln!("bot{i} dropped: {e}");
    }
}

async fn play(i: usize, joined: Joined, cfg: &Cfg, kinds: &Kinds, sh: &Shared) -> Result<(), String> {
    let Joined { ws, you, spawn, block_size, settings } = joined;
    let (mut tx, mut rx) = ws.split();
    let mut walk = Walk::new(0x5EED_0000 + i as u64, cfg.spread_m);
    let pos = |w: &Walk| [spawn[0] + w.x / block_size, spawn[1], spawn[2] + w.z / block_size];
    // with `--input`, the body this bot predicts: the server's own falling and step
    let mut walker = match &cfg.input {
        Some(p) => {
            let settings: serde_json::Value = serde_json::from_str(&settings).map_err(|e| format!("the world's settings: {e}"))?;
            let falling = Falling::from_settings(&settings);
            Some(Walker::new(spawn, p.course.anchor(i), block_size, falling, p.mode == InputMode::Authoritative))
        }
        None => None,
    };
    // where the other players' poses say they are, in blocks: an `--input` bot is pushed off them
    let mut others: HashMap<u32, [f32; 3]> = HashMap::new();
    // steps of the walker's time: since it began, and how many are spent
    let (began, mut made) = (Instant::now(), 0u64);
    let mut chunk = chunk_of(walker.as_ref().map_or_else(|| pos(&walk), |w| w.state.body.pos));
    if let Some(r) = cfg.view_chunks {
        send(&mut tx, &view(chunk, r)).await?;
    }
    let mut tick = tokio::time::interval(POSE_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let (mut last, mut ticks, mut local) = (Instant::now(), 0u32, Hist::new());
    let mut seen_gen = sh.measure_gen.load(Relaxed);
    let mut flush = |local: &mut Hist| {
        // ages taken before measuring began are not part of it
        // the generation is read under the lock the reset holds, so no old sample slips in
        let mut ages = sh.ages.lock().unwrap_or_else(|e| e.into_inner());
        let g = sh.measure_gen.load(Relaxed);
        if g == seen_gen {
            ages.merge(local);
        }
        drop(ages);
        seen_gen = g;
        *local = Hist::new();
    };
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if sh.stop.load(Relaxed) {
                    flush(&mut local);
                    let _ = tx.close().await;
                    return Ok(());
                }
                let mut felt = None;
                let p = match (walker.as_mut(), &cfg.input) {
                    (Some(w), Some(input)) => {
                        // the commands the time since the last tick holds; after a stall past one
                        // message's worth, the rest of that time is let go
                        let due = (began.elapsed().as_secs_f64() * f64::from(STEP_HZ)) as u64;
                        let near: Vec<(u32, [f32; 3])> = others.iter().map(|(&id, &at)| (id, at)).collect();
                        let (first, cmds, push) = w.advance(due - made, you, &near, &input.course);
                        made = due;
                        // the commands first, then the pose they lead to: the server measures the
                        // pose against its body after the newest command sent before it
                        if !cmds.is_empty() {
                            felt = Some(push);
                            send(&mut tx, &ToServer::Input { first, cmds }).await?;
                        }
                        w.state.body.pos
                    }
                    _ => {
                        let dt = last.elapsed().as_secs_f32();
                        last = Instant::now();
                        walk.step(dt);
                        pos(&walk)
                    }
                };
                if let Some(r) = cfg.view_chunks {
                    let c = chunk_of(p);
                    if c != chunk {
                        chunk = c;
                        send(&mut tx, &view(c, r)).await?;
                    }
                }
                let at_m = p.map(|v| v * block_size);
                send(&mut tx, &ToServer::Pose { at: p, blob: pose_blob(at_m, now_us(), felt.as_ref()) }).await?;
                ticks += 1;
                // a few ticks at a time, so a hundred bots do not fight over one lock
                if ticks % 8 == 0 {
                    flush(&mut local);
                }
            }
            m = rx.next() => match m {
                None => return Err("socket closed".into()),
                Some(Err(e)) => return Err(e.to_string()),
                Some(Ok(Message::Close(_))) => return Err("socket closed".into()),
                Some(Ok(Message::Binary(b))) => {
                    sh.count(&b);
                    match b.first() {
                        Some(&k) if k == kinds.bye => return Err("Bye".into()),
                        Some(&k) if k == kinds.pose => {
                            sh.poses.fetch_add(1, Relaxed);
                            if let Ok(ToClient::Pose { player, blob }) = wire::decode::<ToClient>(&b) {
                                if let Some(sent) = blob_stamp(&blob) {
                                    local.record_us(now_us().saturating_sub(sent));
                                }
                                if walker.is_some()
                                    && let Some(at) = wire::pose_blob_at(&blob)
                                {
                                    others.insert(player, at.map(|v| v / block_size));
                                }
                            }
                        }
                        Some(&k) if k == kinds.left => {
                            if let Ok(ToClient::Left { player }) = wire::decode::<ToClient>(&b) {
                                others.remove(&player);
                            }
                        }
                        Some(&k) if k == kinds.correct => {
                            if let Ok(ToClient::Correct { at }) = wire::decode::<ToClient>(&b) {
                                *sh.corrects.lock().unwrap_or_else(|e| e.into_inner()).entry(i).or_default() += 1;
                                if let Some(w) = walker.as_mut() {
                                    w.correct(at);
                                }
                            }
                        }
                        Some(&k) if k == kinds.moved => {
                            if let (Some(w), Some(input), Ok(ToClient::Moved { seq, at, vy, move_v, grounded })) =
                                (walker.as_mut(), &cfg.input, wire::decode::<ToClient>(&b))
                            {
                                w.moved(seq, at, vy, move_v, grounded, &input.course);
                            }
                        }
                        _ => {}
                    }
                }
                Some(Ok(_)) => {}
            },
        }
    }
}

// ---- the run ----------------------------------------------------------------------------

struct Args {
    bots: usize,
    seconds: f64,
    spread_m: f32,
    world: Option<String>,
    csv: Option<String>,
    view_radius_m: Option<f32>,
    input: InputMode,
    shadow_walk: bool,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args { bots: 8, seconds: 30.0, spread_m: 40.0, world: None, csv: None, view_radius_m: None, input: InputMode::Off, shadow_walk: true };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        let num = |s: &String| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0).ok_or(format!("{flag}: a positive number, not {s}"));
        match flag.as_str() {
            "--bots" => a.bots = num(val()?)? as usize,
            "--seconds" => a.seconds = num(val()?)?,
            "--spread-m" => a.spread_m = num(val()?)? as f32,
            "--view-radius-m" => a.view_radius_m = Some(num(val()?)? as f32),
            "--world" => a.world = Some(val()?.clone()),
            "--csv" => a.csv = Some(val()?.clone()),
            "--input" => {
                let v = val()?;
                a.input = InputMode::parse(v).ok_or(format!("--input: off, shadow or authoritative, not {v}"))?;
            }
            "--shadow-walk" => {
                let v = val()?;
                a.shadow_walk = match v.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("--shadow-walk: on or off, not {v}")),
                };
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    if a.bots == 0 || a.bots > 2000 {
        return Err("--bots: 1 to 2000".into());
    }
    if a.spread_m > MAX_SPREAD_M {
        return Err(format!("--spread-m: at most {MAX_SPREAD_M}"));
    }
    if a.input != InputMode::Off && a.world.is_some() {
        // the bots sign their own tokens and model their own course
        return Err("--input shadow and authoritative need the in-process world, not --world".into());
    }
    Ok(a)
}

/// A flat floor under the walkers, a little wider than they roam.
fn level(spread_m: f32) -> String {
    let r = (spread_m / BLOCK_M).ceil() as i32 + CHUNK;
    format!(
        r#"{{ "world": {{ "sky": "void" }}, "boxes": [ {{ "block": "grass", "from": [-{r}, -1, -{r}], "to": [{r}, -1, {r}] }} ] }}"#
    )
}

/// The in-process world's settings. With `--input off` it trusts its guests' moves; otherwise it
/// checks them and takes the bots' sign-ins, since a guest in a world with no sign-in is never
/// stepped by the server.
fn world_config(a: &Args, input: Option<&Input>) -> Config {
    let mut c = Config::new(":memory:", vec!["grass".to_string()]);
    c.name = "void".into();
    c.max_players = a.bots + 8;
    c.shadow_walk = a.shadow_walk;
    if let Some(v) = a.view_radius_m {
        c.view_radius_m = v;
    }
    match input {
        None => {
            c.seed = Some(level(a.spread_m));
            c.trust_moves = true;
        }
        Some(p) => {
            c.seed = Some(p.course.level());
            c.trust_moves = false;
            c.authoritative_moves = p.mode == InputMode::Authoritative;
            c.directory = Some(p.key.verifying_key());
        }
    }
    c
}

fn input_of(a: &Args) -> Option<Input> {
    (a.input != InputMode::Off).then(|| Input { mode: a.input, key: auth::key_from_seed(KEY_SEED), course: Course::new(a.bots, a.spread_m) })
}

/// Start a world in this process; the URL of its socket and the server (kept for its stats).
async fn local_world(c: Config) -> Result<(Server, String), String> {
    let server = Server::start(c)?;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let url = format!("ws://{}/ws", l.local_addr().map_err(|e| e.to_string())?);
    let router = server.router();
    // The same as vox-host's listener, so the bots measure what production does: axum::serve leaves
    // Nagle's batching on, and a pose sent behind an unacked one would wait for its ACK.
    let l = axum::serve::ListenerExt::tap_io(l, |s| {
        let _ = s.set_nodelay(true);
    });
    tokio::spawn(async move {
        if let Err(e) = axum::serve(l, router).await {
            eprintln!("the world's listener stopped: {e}");
        }
    });
    Ok((server, url))
}

/// What the counters held when a window began.
#[derive(Clone, Copy, Default)]
struct Mark {
    bytes: u64,
    poses: u64,
}

fn mark(sh: &Shared) -> Mark {
    Mark { bytes: sh.rx_bytes.load(Relaxed), poses: sh.poses.load(Relaxed) }
}

fn make_row(sh: &Shared, from: Mark, secs: f64, ages: &Hist, sim: Sim) -> Row {
    let bots = sh.ready.load(Relaxed);
    let per_bot = secs.max(1e-6) * bots.max(1) as f64;
    let now = mark(sh);
    Row {
        bots,
        secs,
        rx_kbit_s_per_bot: (now.bytes - from.bytes) as f64 * 8.0 / 1000.0 / per_bot,
        poses_rx_s_per_bot: (now.poses - from.poses) as f64 / per_bot,
        pose_age_p50_ms: ages.percentile_ms(50.0),
        pose_age_p95_ms: ages.percentile_ms(95.0),
        dropped: sh.dropped.load(Relaxed),
        sim,
    }
}

/// Counts the WARN (and worse) events the in-process world logs. Its `tracing::warn!` is the only
/// sign of a reliable message lost to a slow client that does not also close the socket.
struct WarnCount(Arc<AtomicU64>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for WarnCount {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        if *event.metadata().level() <= tracing::Level::WARN {
            self.0.fetch_add(1, Relaxed);
        }
    }
}

/// Send the world's warnings to stderr and count them.
fn init_logging() -> Arc<AtomicU64> {
    let warns = Arc::new(AtomicU64::new(0));
    tracing_subscriber::registry()
        .with(WarnCount(warns.clone()))
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr).with_filter(LevelFilter::WARN))
        .init();
    warns
}

/// How often the world publishes stats (`PUBLISH_EVERY` in its `stats.rs`), in seconds.
const STATS_EVERY_S: u64 = 10;

/// Whether a published window belongs in the sim columns. It must be new (a different `uptime_s`
/// from the last one counted) and must have begun after measuring did: it ends at `uptime_s` and
/// is at least [`STATS_EVERY_S`] long, so one second is allowed for a late tick and for the
/// seconds being whole. `world_age_at_start` is the world's age in seconds when measuring began.
fn sim_window_counts(uptime_s: u64, last_up: Option<u64>, world_age_at_start: f64) -> bool {
    Some(uptime_s) != last_up && uptime_s as f64 - (STATS_EVERY_S + 1) as f64 >= world_age_at_start
}

/// The stats windows counted so far, and their figures.
#[derive(Default)]
struct Windows {
    last_up: Option<u64>,
    /// the world's age in seconds when measuring began
    age_at_start: f64,
    /// read the walk's figures too (`--input`)
    walk: bool,
    n: u32,
    sim_sum: f64,
    fast_sum: f64,
    max: Sim,
    reseeds: u64,
    dropped_cmds: u64,
}

impl Windows {
    /// The figures of the world's latest window, if it is one not counted yet that counts.
    fn take(&mut self, server: Option<&Server>) -> Sim {
        let fresh = server.and_then(|s| s.stats()).filter(|s| sim_window_counts(s.uptime_s, self.last_up, self.age_at_start));
        let Some(s) = fresh else { return Sim::default() };
        self.last_up = Some(s.uptime_s);
        let now = Sim {
            sim_ms_avg: Some(f64::from(s.sim_ms_avg)),
            sim_ms_max: Some(f64::from(s.sim_ms_max)),
            fast_ms_avg: self.walk.then(|| f64::from(s.fast_ms_avg)),
            walk_diverge_max_m: self.walk.then(|| f64::from(s.walk_diverge_max_m)),
            walk_reseeds: self.walk.then(|| u64::from(s.walk_reseeds)),
            walk_dropped: self.walk.then(|| u64::from(s.walk_dropped)),
        };
        self.n += 1;
        self.sim_sum += f64::from(s.sim_ms_avg);
        self.fast_sum += f64::from(s.fast_ms_avg);
        let over = |a: Option<f64>, b: Option<f64>| a.map_or(b, |a| Some(b.map_or(a, |b| a.max(b))));
        self.max.sim_ms_max = over(self.max.sim_ms_max, now.sim_ms_max);
        self.max.walk_diverge_max_m = over(self.max.walk_diverge_max_m, now.walk_diverge_max_m);
        self.reseeds += u64::from(s.walk_reseeds);
        self.dropped_cmds += u64::from(s.walk_dropped);
        now
    }

    /// The whole run's figures: the means of the windows' averages, the worst of their worst and
    /// the sums of their counts.
    fn total(&self) -> Sim {
        let mean = |sum: f64| (self.n > 0).then(|| sum / f64::from(self.n));
        let walked = self.walk && self.n > 0;
        Sim {
            sim_ms_avg: mean(self.sim_sum),
            fast_ms_avg: if walked { mean(self.fast_sum) } else { None },
            walk_reseeds: walked.then_some(self.reseeds),
            walk_dropped: walked.then_some(self.dropped_cmds),
            ..self.max
        }
    }
}

async fn run(a: Args, warns: Arc<AtomicU64>) -> Result<bool, String> {
    // Taken before the world starts, so it is never younger than the world and the check above errs
    // towards skipping a window.
    let world_born = Instant::now();
    let input = input_of(&a);
    if let Some(p) = &input
        && p.course.courses() < a.bots
    {
        println!("{} bots share {} courses: pushes between them can widen walk_diverge_max_m", a.bots, p.course.courses());
    }
    let (server, url) = match &a.world {
        Some(u) => (None, u.clone()),
        None => {
            let (s, u) = local_world(world_config(&a, input.as_ref())).await?;
            (Some(s), u)
        }
    };
    // Opening the world logs a warning that is not a loss (no pack folder), so what is already
    // counted is a baseline, and only later warnings count against the run.
    let warns_at_start = warns.load(Relaxed);
    let cfg = Arc::new(Cfg {
        url,
        spread_m: a.spread_m,
        view_chunks: a.view_radius_m.map(|m| ((m / (CHUNK as f32 * BLOCK_M)).ceil() as u16).max(1)),
        input,
    });
    let (kinds, sh) = (Arc::new(Kinds::new()), Arc::new(Shared::new()));
    let mut csv = match &a.csv {
        Some(p) => {
            let mut f = std::fs::File::create(p).map_err(|e| format!("{p}: {e}"))?;
            use std::io::Write;
            writeln!(f, "{CSV_HEADER}").map_err(|e| e.to_string())?;
            Some(f)
        }
        None => None,
    };
    let mut tasks = Vec::new();
    let joining = Instant::now();
    for i in 0..a.bots {
        tasks.push(tokio::spawn(bot(i, cfg.clone(), kinds.clone(), sh.clone())));
        tokio::time::sleep(STAGGER).await;
    }
    while sh.settled.load(Relaxed) < a.bots as u64 && joining.elapsed() < JOIN_GRACE {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    println!("{} of {} bots joined in {:.1} s; measuring for {} s", sh.ready.load(Relaxed), a.bots, joining.elapsed().as_secs_f64(), a.seconds);
    println!("{}", table_header());

    // The joins' chunk burst is not the load being measured: the window starts here.
    let (start, mut last_at) = (Instant::now(), Instant::now());
    let (mut last_mark, start_mark) = (mark(&sh), mark(&sh));
    {
        let mut ages = sh.ages.lock().unwrap_or_else(|e| e.into_inner());
        sh.measure_gen.fetch_add(1, Relaxed);
        *ages = Hist::new();
    }
    let mut total_ages = Hist::new();
    // Stats are published every ten seconds, so a row may see the window it saw before. A window
    // counts only if it began after measuring did (`sim_window_counts`), so the joins are out.
    let mut windows = Windows {
        age_at_start: world_born.elapsed().as_secs_f64(),
        last_up: server.as_ref().and_then(|s| s.stats()).map(|s| s.uptime_s),
        walk: cfg.input.is_some(),
        ..Windows::default()
    };
    loop {
        let left = a.seconds - start.elapsed().as_secs_f64();
        if left <= 0.0 {
            break;
        }
        tokio::time::sleep(Duration::from_secs_f64(left.min(ROW_EVERY))).await;
        let taken = std::mem::replace(&mut *sh.ages.lock().unwrap_or_else(|e| e.into_inner()), Hist::new());
        let sim = windows.take(server.as_ref());
        let row = make_row(&sh, last_mark, last_at.elapsed().as_secs_f64(), &taken, sim);
        println!("{}", table_row("int", &row));
        if let Some(f) = csv.as_mut() {
            use std::io::Write;
            writeln!(f, "{}", csv_row("int", &row)).map_err(|e| e.to_string())?;
        }
        total_ages.merge(&taken);
        (last_mark, last_at) = (mark(&sh), Instant::now());
    }
    let mut total = make_row(&sh, start_mark, start.elapsed().as_secs_f64(), &total_ages, Sim::default());
    // A run too short to hold a whole stats window has none of the walk's figures: the bots walk on
    // until the world publishes one. The bandwidth and ages above are already taken.
    if cfg.input.is_some() && server.is_some() && windows.n == 0 {
        println!("waiting for the world's next stats window");
        let waiting = Instant::now();
        while windows.n == 0 && waiting.elapsed() < Duration::from_secs(2 * STATS_EVERY_S + 2) {
            tokio::time::sleep(Duration::from_millis(200)).await;
            windows.take(server.as_ref());
        }
    }
    // A bot that never finished joining is a lost bot too, so it is added before the total row's
    // `dropped` is read.
    let unsettled = (a.bots as u64).saturating_sub(sh.settled.load(Relaxed));
    if unsettled > 0 {
        eprintln!("{unsettled} bots never finished joining");
        sh.dropped.fetch_add(unsettled, Relaxed);
    }
    total.dropped = sh.dropped.load(Relaxed);
    total.sim = windows.total();
    println!("{}", table_row("total", &total));
    // In the CSV too: a short run's walk figures come from the window waited for, which no `int`
    // row holds.
    if let Some(f) = csv.as_mut() {
        use std::io::Write;
        writeln!(f, "{}", csv_row("total", &total)).map_err(|e| e.to_string())?;
    }

    sh.stop.store(true, Relaxed);
    for t in tasks {
        let _ = tokio::time::timeout(Duration::from_secs(5), t).await;
    }
    let names = kind_names();
    println!("received by kind (whole run, joins included):");
    for k in 0..256 {
        let (m, b) = (sh.kind_msgs[k].load(Relaxed), sh.kind_bytes[k].load(Relaxed));
        if m > 0 {
            let name = names.iter().find(|(c, _)| *c as usize == k).map_or("other", |(_, n)| n);
            println!("  {k:#04x} {name:<7} {m:>10} msgs {b:>12} bytes");
        }
    }
    for (i, n) in sh.corrects.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(_, n)| **n > 1) {
        println!("warning: bot{i} was sent Correct {n} times");
    }
    let (dropped, warned) = (sh.dropped.load(Relaxed), warns.load(Relaxed).saturating_sub(warns_at_start));
    println!("server warnings: {warned} (not counting {warns_at_start} logged while the world opened)");
    // loadtest.sh reads this line for its status, so a warning must change it
    if warned == 0 {
        println!("dropped: {dropped}");
    } else {
        println!("dropped: {dropped} (and {warned} server warnings)");
    }
    Ok(dropped == 0 && warned == 0)
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = match parse_args(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("vox-bots: {e}\nusage: {USAGE}");
            return ExitCode::from(2);
        }
    };
    let warns = init_logging();
    match run(a, warns).await {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("vox-bots: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_stays_inside_its_square() {
        for seed in 0..20 {
            let mut w = Walk::new(seed, 10.0);
            for _ in 0..30_000 {
                w.step(0.033);
                assert!(w.x.abs() <= 10.0 && w.z.abs() <= 10.0, "left the square: ({}, {})", w.x, w.z);
            }
        }
    }

    #[test]
    fn the_walk_moves_at_walking_speed() {
        let mut w = Walk::new(3, 1000.0);
        let (x, z) = (w.x, w.z);
        w.step(1.0);
        let d = ((w.x - x).powi(2) + (w.z - z).powi(2)).sqrt();
        assert!((d - WALK_SPEED).abs() < 0.01, "moved {d} m in a second");
    }

    #[test]
    fn a_pose_blob_has_the_real_size_and_the_stamp_apart_from_the_position() {
        let b = pose_blob([1.0, 2.0, 3.0], 123_456_789, None);
        assert!((POSE_BLOB_LEN - 3..=POSE_BLOB_LEN).contains(&b.len()), "{}", b.len());
        assert_eq!(blob_stamp(&b), Some(123_456_789));
        assert_eq!(f32::from_le_bytes(b[0..4].try_into().unwrap()), 1.0);
        assert_eq!(blob_stamp(&b[..10]), None);
    }

    #[test]
    fn a_sim_window_counts_only_if_it_began_after_measuring() {
        // measuring began 1.5 s into the world: the 10 s window holds the joins, the 20 s one does not
        assert!(!sim_window_counts(0, None, 1.5));
        assert!(!sim_window_counts(10, Some(0), 1.5));
        assert!(sim_window_counts(20, Some(10), 1.5));
        // the same window twice counts once
        assert!(!sim_window_counts(20, Some(20), 1.5));
    }

    #[test]
    fn the_percentile_is_the_nearest_rank() {
        let mut h = Hist::new();
        assert_eq!(h.percentile_ms(50.0), None);
        for ms in 1..=100u64 {
            h.record_us(ms * 1000);
        }
        assert_eq!(h.percentile_ms(50.0), Some(50.0));
        assert_eq!(h.percentile_ms(95.0), Some(95.0));
        assert_eq!(h.percentile_ms(100.0), Some(100.0));
        // a huge age lands in the last bucket instead of past it
        h.record_us(u64::MAX / 2);
        assert_eq!(h.percentile_ms(100.0), Some((BUCKETS - 1) as f64 * 0.1));
    }

    #[test]
    fn histograms_merge() {
        let (mut a, mut b) = (Hist::new(), Hist::new());
        a.record_us(1000);
        b.record_us(3000);
        a.merge(&b);
        assert_eq!(a.n, 2);
        assert_eq!(a.percentile_ms(100.0), Some(3.0));
    }

    fn row() -> Row {
        Row {
            bots: 50,
            secs: 5.0,
            rx_kbit_s_per_bot: 1234.5,
            poses_rx_s_per_bot: 1470.0,
            pose_age_p50_ms: Some(1.5),
            pose_age_p95_ms: None,
            dropped: 0,
            sim: Sim { sim_ms_avg: Some(0.25), sim_ms_max: Some(2.0), ..Sim::default() },
        }
    }

    #[test]
    fn the_table_lines_up_and_marks_what_is_missing() {
        let r = row();
        let (h, l) = (table_header(), table_row("int", &r));
        assert_eq!(h.len(), l.len(), "{h}\n{l}");
        assert!(l.starts_with("int"));
        assert!(l.contains("1234.5") && l.contains("1470.0") && l.contains("1.50"));
        // a missing figure is a dash in the table and blank in the CSV
        assert_eq!(l.split_whitespace().nth(6), Some("-"));
        assert_eq!(csv_row("int", &r), "50,5.0,1234.50,1470.00,1.50,,0,0.25,2.00,,,int,,");
        assert_eq!(CSV_HEADER.split(',').count(), csv_row("int", &r).split(',').count());
        let sim = Sim { fast_ms_avg: Some(0.0125), walk_diverge_max_m: Some(0.0312), walk_reseeds: Some(3), walk_dropped: Some(0), ..r.sim };
        let walked = Row { sim, ..r };
        assert_eq!(csv_row("total", &walked), "50,5.0,1234.50,1470.00,1.50,,0,0.25,2.00,0.013,0.0312,total,3,0");
        let line = table_row("total", &walked);
        assert_eq!(table_header().len(), line.len());
        assert!(line.split_whitespace().rev().take(2).eq(["0", "3"]), "{line}");
    }

    #[test]
    fn the_total_has_walk_counts_only_when_a_walk_window_was_read() {
        let w = Windows { walk: true, n: 2, reseeds: 3, dropped_cmds: 5, ..Windows::default() };
        assert_eq!((w.total().walk_reseeds, w.total().walk_dropped), (Some(3), Some(5)));
        for w in [Windows { walk: true, ..Windows::default() }, Windows { n: 2, ..Windows::default() }] {
            assert_eq!((w.total().walk_reseeds, w.total().walk_dropped), (None, None));
        }
    }

    #[test]
    fn the_flags_are_checked() {
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let a = parse_args(&s(&["--bots", "50", "--seconds", "30", "--csv", "x.csv"])).unwrap();
        assert_eq!((a.bots, a.seconds, a.csv.as_deref()), (50, 30.0, Some("x.csv")));
        assert!(parse_args(&s(&["--bots", "0"])).is_err());
        assert!(parse_args(&s(&["--bots"])).is_err());
        assert!(parse_args(&s(&["--spread-m", "61"])).is_err());
        assert_eq!(parse_args(&s(&["--spread-m", "60"])).unwrap().spread_m, 60.0);
        assert!(parse_args(&s(&["--nope"])).is_err());
        assert!(!world_config(&parse_args(&s(&["--shadow-walk", "off"])).unwrap(), None).shadow_walk);
        assert!(world_config(&parse_args(&s(&[])).unwrap(), None).shadow_walk);
        assert!(parse_args(&s(&["--shadow-walk", "no"])).is_err());
    }

    #[test]
    fn the_stamp_is_not_read_from_the_position_the_server_overwrites() {
        let mut b = pose_blob([1.0, 2.0, 3.0], 123_456_789, None);
        // what `--authoritative-moves` writes into a pose it relays
        assert!(wire::set_pose_blob_at(&mut b, [-7.5, 8.25, 9.0]));
        assert_eq!(blob_stamp(&b), Some(123_456_789));
    }

    #[test]
    fn bots_input_modes_sign_in() {
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        for (mode, owned) in [("shadow", false), ("authoritative", true)] {
            let a = parse_args(&s(&["--input", mode])).unwrap();
            let input = input_of(&a).unwrap();
            let c = world_config(&a, Some(&input));
            assert!(!c.trust_moves, "{mode}");
            assert_eq!(c.authoritative_moves, owned, "{mode}");
            let key = c.directory.expect("a directory key");
            for i in [0, 7] {
                let claims = auth::verify(&token(i, &input.key), &key, now).unwrap();
                assert_eq!(claims.account, i as u64 + 1, "{mode}");
            }
        }
        let a = parse_args(&s(&[])).unwrap();
        assert!(input_of(&a).is_none());
        let c = world_config(&a, None);
        assert!(c.trust_moves && !c.authoritative_moves && c.directory.is_none());
        assert!(parse_args(&s(&["--input", "on"])).is_err());
        assert!(parse_args(&s(&["--input", "shadow", "--world", "ws://127.0.0.1:1/ws"])).is_err());
    }

    #[test]
    fn a_chunk_border_changes_the_chunk() {
        assert_eq!(chunk_of([31.9, 0.0, 0.0]), ChunkKey([0, 0, 0]));
        assert_eq!(chunk_of([32.0, 0.0, -0.1]), ChunkKey([1, 0, -1]));
    }
}
