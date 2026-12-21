//! A load tester for a Vox world (audit 2026-12-19, item 3). `--bots N` headless guests join,
//! random-walk inside a square, send a `Pose` at 30 Hz like the real client, and count what the
//! world sends back. A table of load per N comes out, with a CSV beside it.
//!
//! Without `--world` it starts a world in this process (a flat floor, `trust_moves`, so the move
//! check does not stop the walkers) and reads the world thread's own sim times from
//! `Server::stats()`. With `--world <ws url>` it only drives bots, and the sim columns stay blank.
//!
//! Exit status is 0 only if no bot was dropped (no `Bye`, no socket lost before the end, no bot
//! that failed to join) and the in-process world logged no warning (it reports a reliable message
//! lost to a slow client only that way). Usage: `vox-bots --bots 50 --seconds 30 [--spread-m 40]
//! [--view-radius-m 128] [--csv out.csv] [--world ws://host/ws]`.

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use vox_art::Rng;
use vox_core::BLOCK_M;
use vox_core::wire::{self, PROTOCOL, ToClient, ToServer, View};
use vox_core::world::{CHUNK, ChunkKey};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::Layer as _;
use vox_server::{Config, Server};

/// The size of a real client's pose blob (`Placed` plus the packed skeleton), in bytes.
const POSE_BLOB_LEN: usize = 233;
/// Where in the blob the send time goes. Bytes 0..12 are the client's `Placed.at`, which a world
/// may overwrite, so the stamp must not live there.
const STAMP_AT: usize = 12;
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

/// A pose blob of the real size: the position in metres first (as `Placed.at`), the send time
/// at [`STAMP_AT`], the rest zero.
fn pose_blob(at_m: [f32; 3], stamp_us: u64) -> Vec<u8> {
    let mut b = vec![0u8; POSE_BLOB_LEN];
    for (i, v) in at_m.iter().enumerate() {
        b[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    b[STAMP_AT..STAMP_AT + 8].copy_from_slice(&stamp_us.to_le_bytes());
    b
}

/// The send time a pose blob carries, if it is long enough.
fn blob_stamp(blob: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(blob.get(STAMP_AT..STAMP_AT + 8)?.try_into().ok()?))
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
    sim_ms_avg: Option<f64>,
    sim_ms_max: Option<f64>,
}

fn opt(v: Option<f64>, blank: &str) -> String {
    v.map_or(blank.to_string(), |v| format!("{v:.2}"))
}

fn table_header() -> String {
    format!(
        "{:<5} {:>5} {:>6} {:>10} {:>10} {:>9} {:>9} {:>7} {:>10} {:>10}",
        "row", "bots", "secs", "rx_kbit/s", "poses_rx/s", "age_p50ms", "age_p95ms", "dropped", "sim_ms_avg", "sim_ms_max"
    )
}

/// `label` is `int` for a row of one interval, `total` for the whole run.
fn table_row(label: &str, r: &Row) -> String {
    format!(
        "{:<5} {:>5} {:>6.1} {:>10.1} {:>10.1} {:>9} {:>9} {:>7} {:>10} {:>10}",
        label,
        r.bots,
        r.secs,
        r.rx_kbit_s_per_bot,
        r.poses_rx_s_per_bot,
        opt(r.pose_age_p50_ms, "-"),
        opt(r.pose_age_p95_ms, "-"),
        r.dropped,
        opt(r.sim_ms_avg, "-"),
        opt(r.sim_ms_max, "-"),
    )
}

const CSV_HEADER: &str =
    "bots,secs,rx_kbit_s_per_bot,poses_rx_s_per_bot,pose_age_p50_ms,pose_age_p95_ms,dropped,sim_ms_avg,sim_ms_max";

fn csv_row(r: &Row) -> String {
    format!(
        "{},{:.1},{:.2},{:.2},{},{},{},{},{}",
        r.bots,
        r.secs,
        r.rx_kbit_s_per_bot,
        r.poses_rx_s_per_bot,
        opt(r.pose_age_p50_ms, ""),
        opt(r.pose_age_p95_ms, ""),
        r.dropped,
        opt(r.sim_ms_avg, ""),
        opt(r.sim_ms_max, ""),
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
}

impl Kinds {
    fn new() -> Kinds {
        let first = |m: ToClient| wire::encode(&m)[0];
        Kinds { pose: first(ToClient::Pose { player: 0, blob: Vec::new() }), bye: first(ToClient::Bye { why: String::new() }) }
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
    ]
}

// ---- one bot ----------------------------------------------------------------------------

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Cfg {
    url: String,
    spread_m: f32,
    /// chunks of full detail to ask for; None sends no `View`
    view_chunks: Option<u16>,
}

fn view(centre: ChunkKey, chunks: u16) -> ToServer {
    ToServer::View(View { centre, radius: chunks, rings: 0, budget_kbps: 0 })
}

async fn send(tx: &mut (impl SinkExt<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin), m: &ToServer) -> Result<(), String> {
    tx.send(Message::Binary(wire::encode(m).into())).await.map_err(|e| e.to_string())
}

/// Connect, say hello as a guest and read until `Ready`. Returns the socket and the spawn point.
async fn join(i: usize, cfg: &Cfg, sh: &Shared) -> Result<(Ws, [f32; 3]), String> {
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
    let hello = ToServer::Hello { protocol: PROTOCOL, name: format!("bot{i}"), avatar: vec![], token: None, resume: None };
    send(&mut ws, &hello).await?;
    let mut spawn = [0.0; 3];
    loop {
        let m = tokio::time::timeout(Duration::from_secs(30), ws.next())
            .await
            .map_err(|_| "no Ready in 30 s".to_string())?
            .ok_or("closed before Ready")?
            .map_err(|e| e.to_string())?;
        if let Message::Binary(b) = m {
            sh.count(&b);
            match wire::decode::<ToClient>(&b) {
                Ok(ToClient::Welcome { spawn: s, .. }) => spawn = s,
                Ok(ToClient::Ready) => return Ok((ws, spawn)),
                Ok(ToClient::Bye { why }) => return Err(format!("Bye: {why}")),
                _ => {}
            }
        }
    }
}

/// One bot's whole life. A failure before the end counts it as dropped.
async fn bot(i: usize, cfg: Arc<Cfg>, kinds: Arc<Kinds>, sh: Arc<Shared>) {
    let (ws, spawn) = match join(i, &cfg, &sh).await {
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
    if let Err(e) = play(i, ws, spawn, &cfg, &kinds, &sh).await
        && !sh.stop.load(Relaxed)
    {
        sh.dropped.fetch_add(1, Relaxed);
        eprintln!("bot{i} dropped: {e}");
    }
}

async fn play(
    i: usize,
    ws: Ws,
    spawn: [f32; 3],
    cfg: &Cfg,
    kinds: &Kinds,
    sh: &Shared,
) -> Result<(), String> {
    let (mut tx, mut rx) = ws.split();
    let mut walk = Walk::new(0x5EED_0000 + i as u64, cfg.spread_m);
    let pos = |w: &Walk| [spawn[0] + w.x / BLOCK_M, spawn[1], spawn[2] + w.z / BLOCK_M];
    let mut chunk = chunk_of(pos(&walk));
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
                let dt = last.elapsed().as_secs_f32();
                last = Instant::now();
                walk.step(dt);
                let p = pos(&walk);
                if let Some(r) = cfg.view_chunks {
                    let c = chunk_of(p);
                    if c != chunk {
                        chunk = c;
                        send(&mut tx, &view(c, r)).await?;
                    }
                }
                let at_m = [p[0] * BLOCK_M, p[1] * BLOCK_M, p[2] * BLOCK_M];
                send(&mut tx, &ToServer::Pose { at: p, blob: pose_blob(at_m, now_us()) }).await?;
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
                            if let Ok(ToClient::Pose { blob, .. }) = wire::decode::<ToClient>(&b)
                                && let Some(sent) = blob_stamp(&blob)
                            {
                                local.record_us(now_us().saturating_sub(sent));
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
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args { bots: 8, seconds: 30.0, spread_m: 40.0, world: None, csv: None, view_radius_m: None };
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
            other => return Err(format!("unknown option {other}")),
        }
    }
    if a.bots == 0 || a.bots > 2000 {
        return Err("--bots: 1 to 2000".into());
    }
    if a.spread_m > MAX_SPREAD_M {
        return Err(format!("--spread-m: at most {MAX_SPREAD_M}"));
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

/// Start a world in this process; the URL of its socket and the server (kept for its stats).
async fn local_world(a: &Args) -> Result<(Server, String), String> {
    let mut c = Config::new(":memory:", vec!["grass".to_string()]);
    c.name = "void".into();
    c.seed = Some(level(a.spread_m));
    c.trust_moves = true;
    c.max_players = a.bots + 8;
    if let Some(v) = a.view_radius_m {
        c.view_radius_m = v;
    }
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

fn make_row(sh: &Shared, from: Mark, secs: f64, ages: &Hist, sim: (Option<f64>, Option<f64>)) -> Row {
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
        sim_ms_avg: sim.0,
        sim_ms_max: sim.1,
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

async fn run(a: Args, warns: Arc<AtomicU64>) -> Result<bool, String> {
    // Taken before the world starts, so it is never younger than the world and the check above errs
    // towards skipping a window.
    let world_born = Instant::now();
    let (server, url) = match &a.world {
        Some(u) => (None, u.clone()),
        None => {
            let (s, u) = local_world(&a).await?;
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
    let world_age_at_start = world_born.elapsed().as_secs_f64();
    let (mut total_ages, mut sim_sum, mut sim_n, mut sim_max) = (Hist::new(), 0.0, 0u32, None::<f64>);
    // Stats are published every ten seconds, so a row may see the window it saw before. A window
    // counts only if it began after measuring did (`sim_window_counts`), so the joins are out.
    let mut last_up = server.as_ref().and_then(|s| s.stats()).map(|s| s.uptime_s);
    loop {
        let left = a.seconds - start.elapsed().as_secs_f64();
        if left <= 0.0 {
            break;
        }
        tokio::time::sleep(Duration::from_secs_f64(left.min(ROW_EVERY))).await;
        let taken = std::mem::replace(&mut *sh.ages.lock().unwrap_or_else(|e| e.into_inner()), Hist::new());
        let fresh = server
            .as_ref()
            .and_then(|s| s.stats())
            .filter(|s| sim_window_counts(s.uptime_s, last_up, world_age_at_start));
        let sim = match fresh {
            Some(s) => {
                last_up = Some(s.uptime_s);
                let (avg, max) = (f64::from(s.sim_ms_avg), f64::from(s.sim_ms_max));
                sim_sum += avg;
                sim_n += 1;
                sim_max = Some(sim_max.map_or(max, |m: f64| m.max(max)));
                (Some(avg), Some(max))
            }
            None => (None, None),
        };
        let row = make_row(&sh, last_mark, last_at.elapsed().as_secs_f64(), &taken, sim);
        println!("{}", table_row("int", &row));
        if let Some(f) = csv.as_mut() {
            use std::io::Write;
            writeln!(f, "{}", csv_row(&row)).map_err(|e| e.to_string())?;
        }
        total_ages.merge(&taken);
        (last_mark, last_at) = (mark(&sh), Instant::now());
    }
    // A bot that never finished joining is a lost bot too; counted before the total row is made.
    let unsettled = (a.bots as u64).saturating_sub(sh.settled.load(Relaxed));
    if unsettled > 0 {
        eprintln!("{unsettled} bots never finished joining");
        sh.dropped.fetch_add(unsettled, Relaxed);
    }
    let sim = (if sim_n > 0 { Some(sim_sum / f64::from(sim_n)) } else { None }, sim_max);
    let total = make_row(&sh, start_mark, start.elapsed().as_secs_f64(), &total_ages, sim);
    println!("{}", table_row("total", &total));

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
            eprintln!("vox-bots: {e}");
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
        let b = pose_blob([1.0, 2.0, 3.0], 123_456_789);
        assert_eq!(b.len(), 233);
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
            sim_ms_avg: Some(0.25),
            sim_ms_max: Some(2.0),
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
        assert_eq!(csv_row(&r), "50,5.0,1234.50,1470.00,1.50,,0,0.25,2.00");
        assert_eq!(CSV_HEADER.split(',').count(), csv_row(&r).split(',').count());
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
    }

    #[test]
    fn a_chunk_border_changes_the_chunk() {
        assert_eq!(chunk_of([31.9, 0.0, 0.0]), ChunkKey([0, 0, 0]));
        assert_eq!(chunk_of([32.0, 0.0, -0.1]), ChunkKey([1, 0, -1]));
    }
}
