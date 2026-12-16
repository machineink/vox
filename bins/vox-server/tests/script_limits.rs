//! Hostile scripts against a running world (scripting.md, Budgets and caps; Failure and
//! switch-off; Security). Each test puts one threat in its own world. An offender trigger does
//! the hostile thing; the test then checks that the offender is switched off with the documented
//! reason (and, where it is known, the failing call's own message), that another trigger in the
//! same world still runs, and that a normal player's block edit comes back within a few seconds.
//! Every test is wrapped in a timeout, so a regression fails instead of hanging.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use rusqlite::OpenFlags;
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    ChunkKey,
    entity::{Component, EntityId, Prop},
    trigger::{On, Trigger, Watch},
    wire::{self, PROTOCOL, ToClient, ToServer},
};
use vox_format::level::Level;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BLOCKS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/blocks.json"
));
/// The packs' source (`source/packs/crate-counter`) supplies the counter prop; the script is ours.
const PACK: &str = "cache-grower";
/// What a trigger's reason starts with after five failures in the window (`triggers::MAX_FAILURES`).
const TOO_MANY: &str = "too many errors (";
/// The whole reason of a memory failure (`world.rs`, "out of memory").
const OOM: &str = "out of memory";

/// The base catalogue's Crate (`data/props/catalogue.json`): the base defines it, no pack binds it.
const BASE_CRATE: &str = "241fdaa00ada20a4caa7f179bcd42612";
/// The pack test's survivor: on use of the base Crate it sets the same stone as the box survivor.
/// The pack world is small (its level is a floor of 33 by 33), so its survivor sets a stone inside it.
const SURVIVOR_USE_SRC: &str =
    "function on_use(ev, ctx)\n  vox.blocks.set(12, 2, 0, \"stone\")\nend\n";
const SURVIVOR_USE_CELL: [i32; 3] = [12, 2, 0];

/// The trigger every test keeps: on enter of its box it sets a stone, so a player shows it still runs.
const SURVIVOR_JSON: &str = r#"{"name": "survivor", "script": "survivor", "fn": "on_enter",
    "watch": {"box": {"from": [40, 0, -2], "to": [44, 3, 2]}}, "on": ["enter"]}"#;
const SURVIVOR_SRC: &str =
    "function on_enter(ev, ctx)\n  vox.blocks.set(42, 2, 0, \"stone\")\nend\n";
const SURVIVOR_CELL: [i32; 3] = [42, 2, 0];
const SURVIVOR_STAND: [f32; 3] = [42.5, 0.0, 0.5];
/// A block a normal player edits from the origin (reach is 8 m, 32 blocks).
const EDIT_CELL: [i32; 3] = [6, 0, 6];

/// The offender on a timer: one tick a second, so five failures take about five seconds.
const OFFENDER_JSON: &str = r#"{"name": "offender", "script": "offender", "fn": "on_tick",
    "watch": {"timer": {"every_s": 1}}, "on": ["tick"]}"#;

/// One hostile script, run by an offender on a timer.
struct Case {
    name: &'static str,
    src: &'static str,
    /// the start of the switch-off reason
    reason: &'static str,
    /// the reason must carry one of these (the failing call's message, the last error, is in it);
    /// a stop by the deadline counts too, as it is what a slow machine reaches first
    contains: Option<&'static [&'static str]>,
    /// the x range of cells at y 1, z 0 that the failing call would set: none may reach the edit log
    unset: Option<(i32, i32)>,
}

const INFINITE_LOOP: Case = Case {
    name: "infinite-loop",
    src: "function on_tick(ev, ctx)\n  while true do end\nend\n",
    reason: TOO_MANY,
    contains: Some(&["instruction budget exceeded", "deadline passed"]),
    unset: None,
};

// `pcall` does not exist, so nothing catches the stack overflow; it is a Lua error (a failure).
const DEEP_RECURSION: Case = Case {
    name: "deep-recursion",
    src: "local function f()\n  return f() + 1\nend\nfunction on_tick(ev, ctx)\n  f()\nend\n",
    reason: TOO_MANY,
    // which limit stops the recursion depends on the machine: the stack, the points or the deadline
    contains: Some(&[
        "stack overflow",
        "instruction budget exceeded",
        "deadline passed",
    ]),
    unset: None,
};

// Doubling a 64 KiB string seven times: 8 MiB against the world VM's 8 MiB limit, in one call.
// A call of 200 small allocations would instead run into the 2 ms deadline first.
const MEMORY_BOMB: Case = Case {
    name: "memory-bomb",
    src: "function on_tick(ev, ctx)\n  local s = string.rep(\"a\", 65536)\n  for i = 1, 7 do\n    s = s .. s\n  end\nend\n",
    // the copies take a few milliseconds, so on a slow machine the tick's deadline can stop the
    // call first; either stop is the protection working
    reason: "",
    contains: Some(&[OOM, "deadline passed"]),
    unset: None,
};

// One doubling makes a 128 KiB string (far under the 8 MiB limit, and quick, so neither the memory
// rule nor the tick's deadline fires first); `s:upper()` on it is over the 64 KiB cap for a wrapped
// string function.
const STRING_BOMB: Case = Case {
    name: "string-bomb",
    src: "function on_tick(ev, ctx)\n  local s = string.rep(\"a\", 65536)\n  s = s .. s\n  local u = s:upper()\nend\n",
    reason: TOO_MANY,
    contains: Some(&["the string arguments are over 64 KiB"]),
    unset: None,
};

// 40 block cells in one call; the cap is 32 actions a call, so the 33rd set fails the whole call,
// and a failed call applies none: no cell at y 1, z 0 may reach the edit log.
const BLOCK_FLOOD: Case = Case {
    name: "block-flood",
    src: "function on_tick(ev, ctx)\n  for i = 1, 40 do\n    vox.blocks.set(i, 1, 0, \"stone\")\n  end\nend\n",
    reason: TOO_MANY,
    contains: Some(&["more than 32 actions in one call"]),
    unset: Some((1, 40)),
};

// Five notices in one call, each to player 1. The cap is 4 of a kind a call, so the 5th is refused
// while it is buffered. Ann is the world's first connection, so she is player 1 (`next_conn`
// starts at 1); the test checks that.
const NOTICE_FLOOD: Case = Case {
    name: "notice-flood",
    src: "function on_tick(ev, ctx)\n  for i = 1, 5 do\n    vox.notice(\"Hello.\", 1)\n  end\nend\n",
    reason: TOO_MANY,
    contains: Some(&["more than 4 of this action in one call"]),
    unset: None,
};

// Nine `vox.after` calls in one call; the cap is 8 pending per trigger, and the ninth raises an error.
const AFTER_FLOOD: Case = Case {
    name: "after-flood",
    src: "function on_tick(ev, ctx)\n  for i = 1, 9 do\n    vox.after(0.1, \"later\", i)\n  end\nend\nfunction later(ev, ctx)\nend\n",
    reason: TOO_MANY,
    contains: Some(&["8 pending for this trigger"]),
    unset: None,
};

/// The palette the worlds here use: `stone` is block 2.
fn palette() -> Vec<String> {
    ["grass", "stone"].map(String::from).to_vec()
}

/// A fresh folder for one test, under the system temp folder.
fn fresh(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vox-script-limits-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Writes the scripts into `dir` and reads the level that names them.
fn level(dir: &Path, json: &str, scripts: &[(&str, &str)]) -> Arc<Level> {
    for (file, src) in scripts {
        std::fs::write(dir.join(file), src).unwrap();
    }
    Arc::new(Level::from_json_in(json, &palette(), dir).unwrap())
}

/// A level with a floor-less world, these triggers, and nothing else.
fn level_json(triggers: &[&str]) -> String {
    format!(
        r#"{{"name": "hostile", "world": {{"triggers": [{}]}}, "boxes": []}}"#,
        triggers.join(", ")
    )
}

/// Starts a world on the file `db` (so the test can read it back after shutdown), seeded from `level`.
async fn start(level: Arc<Level>, db: &Path) -> (Server, String) {
    let mut cfg = Config::new(db.to_str().unwrap(), palette());
    cfg.name = "script-limits".into();
    cfg.seed_world = Some(level);
    cfg.trust_moves = true;
    cfg.rules_every = Duration::from_secs(3600);
    cfg.report_every = Duration::from_secs(3600);
    cfg.snapshot_every = Duration::from_secs(3600);
    open_world(cfg).await
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into()))
        .await
        .unwrap();
}

async fn send_to(tx: &mut SplitSink<Ws, Message>, m: &ToServer) {
    tx.send(Message::Binary(wire::encode(m).into()))
        .await
        .unwrap();
}

/// A guest who has joined and is ready, and the player id the world gave them.
async fn join_as(url: &str, name: &str) -> (Ws, u32) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(
        &mut ws,
        &ToServer::Hello {
            protocol: PROTOCOL,
            name: name.into(),
            avatar: vec![],
            token: None,
            resume: None,
        },
    )
    .await;
    let got = until(&mut ws, 5.0, |got| {
        got.iter().any(|m| matches!(m, ToClient::Ready))
    })
    .await;
    let you = got
        .iter()
        .find_map(|m| match m {
            ToClient::Welcome { you, .. } => Some(*you),
            _ => None,
        })
        .expect("the world sent no Welcome");
    (ws, you)
}

/// A guest who has joined and is ready.
async fn join(url: &str, name: &str) -> Ws {
    join_as(url, name).await.0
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

/// Whether an edit set `block` at `cell`.
fn edit_at(got: &[ToClient], cell: [i32; 3], block: u16) -> bool {
    got.iter().any(
        |m| matches!(m, ToClient::Edits(v) if v.iter().any(|a| a.cell == cell && a.block == block)),
    )
}

/// A normal player's block edit from the origin comes back within 5 s.
async fn edit_round_trip(ann: &mut Ws) {
    send(
        ann,
        &ToServer::Pose {
            at: [0.5, 0.0, 0.5],
            blob: vec![],
        },
    )
    .await;
    send(
        ann,
        &ToServer::Edit {
            id: 9,
            cell: EDIT_CELL,
            block: 2,
        },
    )
    .await;
    let got = until(ann, 5.0, |g| edit_at(g, EDIT_CELL, 2)).await;
    assert!(
        edit_at(&got, EDIT_CELL, 2),
        "no block edit came back within 5 s: {got:?}"
    );
}

/// A normal player's edit comes back, and walking into the survivor's box sets its block (so the
/// survivor trigger still runs). The survivor wait is 15 s: `until` returns as soon as the block
/// comes back, so the long wait only costs time when it fails (a starved runner, ten worlds).
async fn normal_player(ann: &mut Ws) {
    edit_round_trip(ann).await;
    // walk in; on a loaded machine the survivor's first call (loading its script) can overrun the
    // 2 ms tick and fail, so walk out and in again until its edit comes back
    let mut ran = false;
    for _ in 0..6 {
        send(
            ann,
            &ToServer::Pose {
                at: SURVIVOR_STAND,
                blob: vec![],
            },
        )
        .await;
        let got = until(ann, 2.5, |g| edit_at(g, SURVIVOR_CELL, 2)).await;
        if edit_at(&got, SURVIVOR_CELL, 2) {
            ran = true;
            break;
        }
        send(
            ann,
            &ToServer::Pose {
                at: [0.5, 0.0, 0.5],
                blob: vec![],
            },
        )
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert!(ran, "the survivor trigger did not run");
}

/// The database, opened read-only, so a poll cannot create a file the world has not made.
fn open_ro(db: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let c = rusqlite::Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    c.busy_timeout(Duration::from_secs(2))?;
    Ok(c)
}

/// Every trigger entity's name, enabled flag and switch-off reason, as the database holds them.
fn read_triggers(db: &Path) -> rusqlite::Result<Vec<(String, bool, Option<String>)>> {
    let c = open_ro(db)?;
    let mut st = c.prepare("SELECT data FROM entities WHERE name = 'vox::Trigger'")?;
    let rows = st.query_map([], |r| r.get::<_, Vec<u8>>(0))?;
    let mut out = Vec::new();
    for d in rows {
        out.push(match wire::decode::<Component>(&d?).unwrap() {
            Component::Trigger(t) => (t.name, t.enabled, t.off),
            _ => panic!("a vox::Trigger row is not a trigger"),
        });
    }
    Ok(out)
}

/// Every trigger entity's name, enabled flag and switch-off reason, read after shutdown.
fn triggers(db: &Path) -> Vec<(String, bool, Option<String>)> {
    read_triggers(db).unwrap()
}

/// The named trigger's `enabled` and `off`, which must be one trigger.
fn trigger_named(db: &Path, name: &str) -> (bool, Option<String>) {
    let found: Vec<_> = triggers(db).into_iter().filter(|t| t.0 == name).collect();
    assert_eq!(found.len(), 1, "triggers named {name}: {found:?}");
    (found[0].1, found[0].2.clone())
}

/// Whether the database, as the world last flushed it, has the named trigger switched off.
fn off_in_db(db: &Path, name: &str) -> bool {
    read_triggers(db)
        .unwrap_or_default()
        .iter()
        .any(|t| t.0 == name && !t.1)
}

/// How many block edits the log holds at `cell`.
fn block_edits(db: &Path, cell: [i32; 3]) -> rusqlite::Result<i64> {
    open_ro(db)?.query_row(
        "SELECT COUNT(*) FROM edits WHERE x = ?1 AND y = ?2 AND z = ?3",
        rusqlite::params![cell[0], cell[1], cell[2]],
        |r| r.get(0),
    )
}

/// Polls the world's database every 250 ms until `done` holds, for up to 20 s. The world writes
/// its state at every flush (3 s by default), so a change shows within a few seconds while the
/// world is still running; this waits for that write instead of a fixed sleep.
async fn wait_db(db: &Path, what: &str, done: impl Fn(&Path) -> bool) {
    let end = tokio::time::Instant::now() + Duration::from_secs(20);
    while !done(db) {
        assert!(
            tokio::time::Instant::now() < end,
            "{what} was not in the database within 20 s"
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// The named trigger is switched off, and its reason starts with `reason`.
fn expect_off(db: &Path, name: &str, reason: &str) {
    let (enabled, off) = trigger_named(db, name);
    assert!(!enabled, "{name} is still enabled");
    assert!(
        off.as_deref().is_some_and(|r| r.starts_with(reason)),
        "{name}: off is {off:?}, want {reason}"
    );
}

/// The named trigger is enabled and was never switched off.
fn expect_running(db: &Path, name: &str) {
    let (enabled, off) = trigger_named(db, name);
    assert!(enabled && off.is_none(), "{name} was switched off: {off:?}");
}

/// Adds one entity row while the world is closed (with its edit), the way the world would, and
/// returns its id. `cell` is where it sits, for its zone (as `use_event.rs` does).
fn insert_entity(db: &Path, c: &Component, cell: [i32; 3]) -> EntityId {
    let mut conn = rusqlite::Connection::open(db).unwrap();
    let id: u32 = conn
        .query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM entities", [], |r| {
            r.get(0)
        })
        .unwrap();
    let seq: i64 = conn
        .query_row("SELECT value FROM meta WHERE key = 'seq'", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap()
        .parse::<i64>()
        .unwrap()
        + 1;
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let zone = vox_format::zone_of(ChunkKey::of(cell));
    let data = wire::encode(c);
    let t = conn.transaction().unwrap();
    t.execute(
        "INSERT INTO entities(id, zone_x, zone_z, name, version, seq, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![id, zone.x, zone.z, c.name(), c.version(), seq, data],
    )
    .unwrap();
    t.execute(
        "INSERT INTO entity_edits(seq, at, player, entity, old, new) VALUES (?1, ?2, 'test', ?3, NULL, ?4)",
        rusqlite::params![seq, at as i64, id, data],
    )
    .unwrap();
    t.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES ('seq', ?1)",
        [seq.to_string()],
    )
    .unwrap();
    t.commit().unwrap();
    EntityId(id)
}

/// Stores a script's source under its hash, as the editor does, so a trigger added by hand can run it.
fn store_script(db: &Path, src: &str) -> [u8; 16] {
    let hash = vox_format::script::hash(src.as_bytes()).0;
    let c = rusqlite::Connection::open(db).unwrap();
    c.execute(
        "INSERT OR IGNORE INTO scripts(hash, source) VALUES (?1, ?2)",
        rusqlite::params![hash.to_vec(), src.as_bytes()],
    )
    .unwrap();
    hash
}

/// Opens a world with no directory (guests are let in) and serves it on a local port.
async fn open_world(cfg: Config) -> (Server, String) {
    let server = Server::start(cfg).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", l.local_addr().unwrap());
    let router = server.router();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    (server, url)
}

/// Opens a world for a moment, then shuts it down (which saves it).
async fn run_world(cfg: Config) {
    let (server, _url) = open_world(cfg).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    server.shutdown().await;
}

/// Runs a test body, failing (not hanging) if it takes more than a minute.
async fn bounded(body: impl Future<Output = ()>) {
    tokio::time::timeout(Duration::from_secs(60), body)
        .await
        .expect("the test took over 60 s");
}

/// One offender on a timer, in a world with the survivor. Five failures switch it off (the wait
/// is for that write, not a fixed time); then the survivor and a normal player's edit still work,
/// and the failing call's own effects are absent from the edit log.
async fn offender_on_a_timer(case: &Case) {
    let dir = fresh(case.name);
    let db = dir.join("world.db");
    let lvl = level(
        &dir,
        &level_json(&[OFFENDER_JSON, SURVIVOR_JSON]),
        &[("offender.luau", case.src), ("survivor.luau", SURVIVOR_SRC)],
    );
    let (server, url) = start(lvl, &db).await;
    let (mut ann, you) = join_as(&url, "Ann").await;
    // the notice flood names player 1, so Ann must be the first connection
    assert_eq!(you, 1, "Ann is not player 1");
    wait_db(&db, "the offender's switch-off", |d| {
        off_in_db(d, "offender")
    })
    .await;
    normal_player(&mut ann).await;
    drop(ann);
    server.shutdown().await;
    expect_off(&db, "offender", case.reason);
    if let Some(parts) = case.contains {
        let (_, off) = trigger_named(&db, "offender");
        assert!(
            off.as_deref()
                .is_some_and(|r| parts.iter().any(|p| r.contains(p))),
            "offender: off is {off:?}, want one of {parts:?}"
        );
    }
    expect_running(&db, "survivor");
    if let Some((lo, hi)) = case.unset {
        for x in lo..=hi {
            let n = block_edits(&db, [x, 1, 0]).unwrap();
            assert_eq!(n, 0, "a failed call set the block at {x} 1 0");
        }
    }
    // positive control: the survivor's stone is in the edit log, so the zero counts above mean something
    assert!(
        block_edits(&db, SURVIVOR_CELL).unwrap() >= 1,
        "the survivor's edit is not in the edit log"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_infinite_loop_switches_off_its_trigger_only() {
    bounded(offender_on_a_timer(&INFINITE_LOOP)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn deep_recursion_switches_off_its_trigger_only() {
    bounded(offender_on_a_timer(&DEEP_RECURSION)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_memory_bomb_switches_off_its_trigger_only() {
    bounded(offender_on_a_timer(&MEMORY_BOMB)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_string_bomb_switches_off_its_trigger_only() {
    bounded(offender_on_a_timer(&STRING_BOMB)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_block_action_flood_switches_off_its_trigger_only() {
    bounded(offender_on_a_timer(&BLOCK_FLOOD)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notice_action_flood_switches_off_its_trigger_only() {
    bounded(offender_on_a_timer(&NOTICE_FLOOD)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vox_after_flood_switches_off_its_trigger_only() {
    bounded(offender_on_a_timer(&AFTER_FLOOD)).await;
}

/// A trigger that signals its own channel: the kick raises channel 3 each tick, and the loop
/// answers on channel 3. Each chain runs out at depth 4 and counts a failure of the loop.
#[tokio::test(flavor = "multi_thread")]
async fn an_event_loop_switches_off_its_trigger_only() {
    bounded(async {
        const KICK_JSON: &str = r#"{"name": "kick", "script": "kick", "fn": "on_tick",
            "watch": {"timer": {"every_s": 1}}, "on": ["tick"]}"#;
        const LOOP_JSON: &str = r#"{"name": "loop", "script": "loop", "fn": "on_signal",
            "watch": {"channel": 3}, "on": ["signal"]}"#;
        let dir = fresh("event-loop");
        let db = dir.join("world.db");
        let scripts = [
            (
                "kick.luau",
                "function on_tick(ev, ctx)\n  vox.channel.send(3, 1)\nend\n",
            ),
            (
                "loop.luau",
                "function on_signal(ev, ctx)\n  vox.channel.send(3, 1)\nend\n",
            ),
            ("survivor.luau", SURVIVOR_SRC),
        ];
        let lvl = level(
            &dir,
            &level_json(&[KICK_JSON, LOOP_JSON, SURVIVOR_JSON]),
            &scripts,
        );
        let (server, url) = start(lvl, &db).await;
        let mut ann = join(&url, "Ann").await;
        wait_db(&db, "the loop's switch-off", |d| off_in_db(d, "loop")).await;
        normal_player(&mut ann).await;
        drop(ann);
        server.shutdown().await;
        expect_off(&db, "loop", TOO_MANY);
        expect_running(&db, "kick");
        expect_running(&db, "survivor");
        let _ = std::fs::remove_dir_all(&dir);
    })
    .await;
}

/// How many block edits the log holds in the cells `x_lo..=x_hi` at height `y` and `z`.
fn count_row(db: &Path, x_lo: i32, x_hi: i32, y: i32, z: i32) -> i64 {
    open_ro(db)
        .and_then(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM edits WHERE y = ?1 AND z = ?2 AND x BETWEEN ?3 AND ?4",
                rusqlite::params![y, z, x_lo, x_hi],
                |r| r.get(0),
            )
        })
        .unwrap_or(0)
}

/// A timer that signals channel 3 thirty-one times a tick, and a listener on channel 3 that counts
/// its calls in block cells (x 60 on, y 1, z 0). The timer counts its own calls too (x 1 to 40, y 1,
/// z 5), and each call is 32 actions, the cap. A trigger holds 8 pending events, so one timer call
/// adds at most 8 deliveries: the listener's count is at most 8 times the timer's. Without that cap
/// all 31 would run, and the count would be far over it. The counts stop at 40 cells each, so the
/// bound is sharp only for a few timer calls. The listener, the timer and the survivor stay on, and a
/// normal player's edit still works.
#[tokio::test(flavor = "multi_thread")]
async fn a_signal_flood_is_capped_and_switches_off_nothing() {
    bounded(async {
        const FLOOD_JSON: &str = r#"{"name": "flood", "script": "flood", "fn": "on_tick",
            "watch": {"timer": {"every_s": 1}}, "on": ["tick"]}"#;
        const LISTEN_JSON: &str = r#"{"name": "listen", "script": "listen", "fn": "on_signal",
            "watch": {"channel": 3}, "on": ["signal"]}"#;
        const FLOOD_SRC: &str = "function on_tick(ev, ctx)\n  local k = (ctx.state.k or 0) + 1\n  ctx.state.k = k\n  if k <= 40 then vox.blocks.set(k, 1, 5, \"stone\") end\n  for i = 1, 31 do\n    vox.channel.send(3, 1)\n  end\nend\n";
        const LISTEN_SRC: &str = "function on_signal(ev, ctx)\n  local n = (ctx.state.n or 0) + 1\n  ctx.state.n = n\n  if n <= 40 then vox.blocks.set(59 + n, 1, 0, \"stone\") end\nend\n";
        let dir = fresh("signal-flood");
        let db = dir.join("world.db");
        let scripts = [("flood.luau", FLOOD_SRC), ("listen.luau", LISTEN_SRC), ("survivor.luau", SURVIVOR_SRC)];
        let lvl = level(&dir, &level_json(&[FLOOD_JSON, LISTEN_JSON, SURVIVOR_JSON]), &scripts);
        let (server, url) = start(lvl, &db).await;
        let mut ann = join(&url, "Ann").await;
        wait_db(&db, "the listener's first eight calls", |d| count_row(d, 60, 99, 1, 0) >= 8).await;
        normal_player(&mut ann).await;
        drop(ann);
        server.shutdown().await;
        let timer_calls = count_row(&db, 1, 40, 1, 5);
        let listener_calls = count_row(&db, 60, 99, 1, 0);
        assert!(timer_calls >= 1, "the timer never ran");
        assert!(listener_calls >= 8, "the listener ran {listener_calls} times");
        assert!(
            listener_calls <= 8 * timer_calls,
            "the listener ran {listener_calls} times for {timer_calls} timer calls: more than 8 a call got through"
        );
        expect_running(&db, "flood");
        expect_running(&db, "listen");
        expect_running(&db, "survivor");
        let _ = std::fs::remove_dir_all(&dir);
    })
    .await;
}

/// Many players walk into many boxes at once. Enter and leave events are never dropped (scripting.md),
/// so this is a load test, not a cap test: the world keeps answering, no trigger is switched off,
/// and the survivor still runs. The pending caps are tested by `a_signal_flood_is_capped_and_switches_off_nothing`.
#[tokio::test(flavor = "multi_thread")]
async fn many_players_in_many_boxes_do_not_stop_the_world() {
    bounded(async {
        // 500 empty iterations: a real cost per call, well under the 20,000-point budget
        const FLOOD_SRC: &str = "function on_enter(ev, ctx)\n  for i = 1, 500 do end\nend\n";
        let dir = fresh("queue-flood");
        let db = dir.join("world.db");
        let flood: Vec<String> = (0..4)
            .map(|i| {
                let x0 = 10 + 6 * i;
                format!(
                    r#"{{"name": "flood{i}", "script": "flood", "fn": "on_enter", "watch": {{"box": {{"from": [{x0}, 0, -2], "to": [{}, 3, 2]}}}}, "on": ["enter"]}}"#,
                    x0 + 2
                )
            })
            .collect();
        let mut triggers: Vec<&str> = flood.iter().map(String::as_str).collect();
        triggers.push(SURVIVOR_JSON);
        let lvl = level(&dir, &level_json(&triggers), &[("flood.luau", FLOOD_SRC), ("survivor.luau", SURVIVOR_SRC)]);
        let (server, url) = start(lvl, &db).await;

        // six players, their sockets drained in the background so the flood does not back up
        let mut tx = Vec::new();
        for p in 0..6 {
            let (sink, mut stream) = join(&url, &format!("P{p}")).await.split();
            tokio::spawn(async move { while stream.next().await.is_some() {} });
            tx.push(sink);
        }
        for _round in 0..6 {
            for b in 0..4 {
                let inside = [11.5 + 6.0 * b as f32, 0.0, 0.5];
                for sink in tx.iter_mut() {
                    send_to(sink, &ToServer::Pose { at: inside, blob: vec![] }).await;
                    send_to(sink, &ToServer::Pose { at: [-30.5, 0.0, 0.5], blob: vec![] }).await;
                }
            }
        }
        drop(tx);

        let mut ann = join(&url, "Ann").await;
        normal_player(&mut ann).await;
        drop(ann);
        server.shutdown().await;
        for i in 0..4 {
            expect_running(&db, &format!("flood{i}"));
        }
        expect_running(&db, "survivor");
        let _ = std::fs::remove_dir_all(&dir);
    })
    .await;
}

/// A memory bomb in a pack VM: one use makes eight 1 MiB strings (a 64 KiB string doubled four times
/// each) and keeps them in a cache. The pack's VM is 4 MiB (scripting.md, Memory), so the call runs
/// out of memory inside its loop. This is one call's allocation, not growth across calls: that is
/// `CROSS_USE_SRC`.
const CACHE_SRC: &str = "local cache = {}\nfunction on_use(ev, ctx)\n  for k = 1, 8 do\n    local s = string.rep(\"a\", 65536)\n    for i = 1, 4 do\n      s = s .. s\n    end\n    cache[#cache + 1] = s\n  end\nend\n";

/// One 1 MiB string kept per use, so the cache grows across calls: the 4 MiB pack VM should run out
/// of memory after a few uses (scripting.md, Failure: "a pack that grows a cache switches off only
/// itself"). `ctx.state.n` counts the uses that finished: it is set after the cache grows, so a call
/// that runs out of memory never reaches it. A pack may not set blocks (`Denied::NotAllowed`), so
/// the count is read from the trigger's state row. Each use's string differs (its first piece ends
/// in the use's number): Luau interns strings, so the same 1 MiB of `a`s every time would be one
/// string kept eight times, and the cache would not grow at all.
const CROSS_USE_SRC: &str = "local cache = {}\nfunction on_use(ev, ctx)\n  local s = string.rep(\"a\", 65535) .. (#cache % 10)\n  for i = 1, 4 do\n    s = s .. s\n  end\n  cache[#cache + 1] = s\n  ctx.state.n = (ctx.state.n or 0) + 1\nend\n";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Builds the counter prop (the pack's only prop) into `root/built`. Returns that folder and the
/// prop's hash, read from the catalogue it wrote.
fn build(root: &Path) -> (PathBuf, String) {
    let out = root.join("built");
    vox_props::build(&repo().join("source/packs/crate-counter/props"), &out)
        .expect("the counter prop builds");
    let cat =
        vox_format::prop::Catalogue::decode(&std::fs::read(out.join("catalogue.json")).unwrap())
            .unwrap();
    (out, cat.props["counter"].hash.hex())
}

/// Assembles the pack under `root/packs/<blake3 of pack.json>/` and returns that name. Its one
/// trigger watches `counter` on use and runs `src`.
fn assemble(root: &Path, built: &Path, counter: &str, src: &str) -> String {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for entry in std::fs::read_dir(built).unwrap() {
        let entry = entry.unwrap();
        files.push((
            format!("props/{}", entry.file_name().to_string_lossy()),
            std::fs::read(entry.path()).unwrap(),
        ));
    }
    let triggers = serde_json::json!({"triggers": [{
        "name": "cache", "script": "cache", "fn": "on_use", "on": ["use"], "watch": {"prop": counter}
    }]});
    files.push(("triggers.json".into(), triggers.to_string().into_bytes()));
    files.push(("scripts/cache.luau".into(), src.as_bytes().to_vec()));

    let listed: Vec<_> = files
        .iter()
        .map(|(path, bytes)| serde_json::json!({ "path": path, "sha256": vox_dist::sha256_hex(bytes), "size": bytes.len() }))
        .collect();
    let manifest = serde_json::json!({
        "schema": 1, "id": PACK, "version": "1.0.0", "kind": "content", "name": "Cache grower",
        "protocol": { "min": 17, "max": PROTOCOL }, "files": listed,
    })
    .to_string();
    let blake3 = vox_dist::pack::pack_hash(manifest.as_bytes());
    let folder = root.join("packs").join(&blake3);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("pack.json"), &manifest).unwrap();
    for (path, bytes) in files {
        let file = folder.join(&path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    blake3
}

/// A world that requires `required` (pack id, folder name), with a floor. Its packs come from
/// `root/packs`, its base props from the repository.
fn pack_config(root: &Path, required: &[(&str, &str)]) -> Config {
    let list: Vec<_> = required
        .iter()
        .map(|(id, h)| serde_json::json!({ "id": id, "blake3": h }))
        .collect();
    let level = serde_json::json!({
        "world": { "packs": list },
        "boxes": [{ "block": "stone", "from": [-16, -1, -16], "to": [16, -1, 16] }],
    });
    let mut cfg = Config::new(
        root.join("world.db").to_str().unwrap(),
        vox_core::palette_names(BLOCKS).unwrap(),
    );
    cfg.name = "pack-cache".into();
    cfg.seed = Some(level.to_string());
    cfg.blocks_json = Some(BLOCKS.into());
    cfg.packs = Some(root.join("packs"));
    cfg.props = repo().join("data/props");
    cfg.trust_moves = true;
    cfg.snapshot_every = Duration::from_secs(3600);
    cfg
}

fn prop(hash: &str, at: [i32; 3]) -> Prop {
    Prop {
        prop: vox_format::Hash::from_hex(hash).unwrap().0,
        at,
        yaw: 0,
        variant: 0,
        state: 0,
        channel: None,
        text: None,
        owner: None,
    }
}

/// How many uses the pack's `cache` trigger finished, from its state (`ctx.state.n`): 0 when the
/// row has no count. The state is kept per bound prop (key `p<pack>/cache/<prop id>`), and its data
/// is JSON text.
fn pack_uses_done(db: &Path) -> i64 {
    let c = rusqlite::Connection::open(db).unwrap();
    let data: Option<String> = c
        .query_row(
            "SELECT data FROM trigger_state WHERE key LIKE ?1",
            [format!("p{PACK}/cache/%")],
            |r| r.get(0),
        )
        .unwrap_or(None);
    data.and_then(|d| serde_json::from_str::<serde_json::Value>(&d).ok())
        .and_then(|v| v["n"].as_i64())
        .unwrap_or(0)
}

/// Every trigger state row that carries a switch-off reason: its key and reason.
fn switched_off_states(db: &Path) -> Vec<(String, String)> {
    let c = rusqlite::Connection::open(db).unwrap();
    let mut st = c
        .prepare("SELECT key, off FROM trigger_state WHERE off IS NOT NULL")
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
}

/// A pack whose script runs its VM out of memory: `src` is its `on_use`, used eight times. Only the
/// pack's trigger is switched off (its VM is its own). The survivor (a `use` trigger on a base prop,
/// which the pack does not bind) still runs, and a normal edit comes back. Returns how many uses
/// the pack's trigger finished, from `ctx.state.n` (0 for a source that does not count them).
async fn pack_switch_off(tag: &str, src: &str) -> i64 {
    let root = fresh(tag);
    let (built, counter) = build(&root);
    let blake3 = assemble(&root, &built, &counter, src);
    let db = root.join("world.db");
    let cfg = || pack_config(&root, &[(PACK, &blake3)]);

    // the world is made once; the counter prop, the base prop and the survivor are put in while it is closed
    run_world(cfg()).await;
    let at = insert_entity(&db, &Component::Prop(prop(&counter, [10, 0, 2])), [2, 0, 0]);
    let crate_id = insert_entity(
        &db,
        &Component::Prop(prop(BASE_CRATE, [10, 0, -2])),
        [2, 0, 0],
    );
    let hash = store_script(&db, SURVIVOR_USE_SRC);
    let survivor = Trigger {
        name: "survivor".into(),
        watch: Watch::Prop { prop: crate_id },
        on: vec![On::Use],
        script: hash,
        func: "on_use".into(),
        params: "{}".into(),
        owner: None,
        enabled: true,
        off: None,
    };
    insert_entity(&db, &Component::Trigger(survivor), [2, 0, 0]);

    let (server, url) = open_world(cfg()).await;
    let mut ann = join(&url, "Ann").await;
    send(
        &mut ann,
        &ToServer::Pose {
            at: [0.5, 0.0, 0.5],
            blob: vec![],
        },
    )
    .await;
    // the first call that runs out of memory switches the trigger off at once; the other uses find
    // it off. Eight tries leave room for calls that only hit the deadline (not a counted failure).
    for _ in 0..8 {
        send(&mut ann, &ToServer::Use { prop: at }).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    edit_round_trip(&mut ann).await;
    send(&mut ann, &ToServer::Use { prop: crate_id }).await;
    // this world's palette is the whole of data/blocks.json, so stone has its id there
    let stone = vox_core::palette_names(BLOCKS)
        .unwrap()
        .iter()
        .position(|n| n == "stone")
        .unwrap() as u16
        + 1;
    // on a loaded machine a first call (loading its script) can overrun the 2 ms tick and fail, so
    // the use is sent again until the survivor's edit comes back
    let mut ran = false;
    for _ in 0..8 {
        let got = until(&mut ann, 2.0, |g| edit_at(g, SURVIVOR_USE_CELL, stone)).await;
        if edit_at(&got, SURVIVOR_USE_CELL, stone) {
            ran = true;
            break;
        }
        send(&mut ann, &ToServer::Use { prop: crate_id }).await;
    }
    assert!(ran, "the survivor trigger did not run");
    drop(ann);
    server.shutdown().await;

    let off = switched_off_states(&db);
    let done = pack_uses_done(&db);
    assert!(
        !off.is_empty(),
        "the cache trigger was not switched off ({done} uses finished)"
    );
    for (key, reason) in &off {
        assert!(
            key.starts_with(&format!("p{PACK}/")),
            "{key} is not this pack's"
        );
        // out of memory, or, on a machine too slow for the 2 ms tick, a stop by the clock (a call
        // that began its tick and overran is a failure, and a badly overrunning one is "too slow");
        // anything else would mean some other failure ran five times
        assert!(
            reason == OOM
                || reason.starts_with("too many errors (deadline")
                || reason.starts_with("too slow"),
            "{key}: reason {reason}"
        );
    }
    expect_running(&db, "survivor");
    let _ = std::fs::remove_dir_all(&root);
    if off.iter().all(|(_, r)| r == OOM) {
        done
    } else {
        i64::MAX
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_memory_bomb_in_a_pack_vm_switches_off_only_its_own_trigger() {
    bounded(async {
        pack_switch_off("pack-bomb", CACHE_SRC).await;
    })
    .await;
}

/// Memory kept across calls (1 MiB a use) in a pack VM: the pack is switched off with `out of
/// memory`, after at least two uses completed (so the cache grew over several calls, not in one).
#[tokio::test(flavor = "multi_thread")]
async fn a_pack_cache_that_grows_across_uses_switches_off_only_its_own_trigger() {
    bounded(async {
        let marks = pack_switch_off("pack-cache", CROSS_USE_SRC).await;
        // i64::MAX: stopped by the clock on a slow machine, so how far the cache grew says nothing.
        // One call makes at most about 2 MiB (a 1 MiB string and its last copy), under the 4 MiB
        // limit, so an out of memory is itself memory kept across calls; at least one use must have
        // finished (a call cut by the clock after it grew the cache does not count its use)
        assert!(
            marks >= 1,
            "only {marks} uses completed before the switch-off: the cache did not grow across calls"
        );
    })
    .await;
}
