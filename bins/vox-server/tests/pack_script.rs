//! The example content pack with a script (docs/design/scripting.md, "Example content pack";
//! content-packs.md, l). `source/packs/crate-counter` is built with `vox_props` into a temp
//! folder, assembled as a real content pack (its `pack.json` pins every file by SHA-256), and
//! required by a world. Its trigger counts uses in the saved state and tells the player. A second
//! pack's trigger watches the base Crate, which only the base defines, so it is switched off.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rusqlite::OptionalExtension;
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    ChunkKey,
    entity::{Component, EntityId, Prop},
    wire::{self, PROTOCOL, ToClient, ToServer},
};
use vox_format::prop::Catalogue;
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
/// The base catalogue's Crate (`data/props/catalogue.json`): the base defines it, no pack may.
const BASE_CRATE: &str = "241fdaa00ada20a4caa7f179bcd42612";
/// The pack's id, as `source/packs/crate-counter`'s `pack.json` names it.
const PACK: &str = "crate-counter";
/// What the counter's trigger says when the base Crate is the prop it watches.
const NOT_ONLY_THE_PACKS: &str = "its prop is not only this pack's";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A fresh folder for one test, under the system temp folder.
fn fresh(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vox-pack-script-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Builds the pack's props with `vox_props::build` into `root/built`. Returns that folder and the
/// counter's hash, read from the catalogue it wrote (32 lowercase hex digits).
fn build(root: &Path) -> (PathBuf, String) {
    let out = root.join("built");
    vox_props::build(&repo().join("source/packs/crate-counter/props"), &out).expect("the counter prop builds");
    let cat = Catalogue::decode(&std::fs::read(out.join("catalogue.json")).unwrap()).unwrap();
    let counter = cat.props["counter"].hash.hex();
    // a new recipe, not the base's Crate: its hash is in neither the base catalogue nor another pack
    assert_ne!(counter, BASE_CRATE);
    let base = Catalogue::decode(&std::fs::read(repo().join("data/props/catalogue.json")).unwrap()).unwrap();
    assert!(base.props.values().all(|e| e.hash.hex() != counter), "the counter's hash is in the base catalogue");
    (out, counter)
}

/// Assembles the pack under `root/packs/<blake3 of pack.json>/` and returns that name. Its
/// `triggers.json` watches `watch` (the source's placeholder is replaced); the rest is the
/// build's props and the source's script.
fn assemble(root: &Path, built: &Path, watch: &str) -> String {
    let src = repo().join("source/packs/crate-counter");
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for entry in std::fs::read_dir(built).unwrap() {
        let entry = entry.unwrap();
        files.push((format!("props/{}", entry.file_name().to_string_lossy()), std::fs::read(entry.path()).unwrap()));
    }
    let mut triggers: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(src.join("triggers.json")).unwrap()).unwrap();
    triggers["triggers"][0]["watch"]["prop"] = serde_json::Value::String(watch.into());
    files.push(("triggers.json".into(), serde_json::to_vec_pretty(&triggers).unwrap()));
    files.push(("scripts/count.luau".into(), std::fs::read(src.join("scripts/count.luau")).unwrap()));

    let listed: Vec<_> = files
        .iter()
        .map(|(path, bytes)| serde_json::json!({ "path": path, "sha256": vox_dist::sha256_hex(bytes), "size": bytes.len() }))
        .collect();
    let manifest = serde_json::json!({
        "schema": 1, "id": PACK, "version": "1.0.0", "kind": "content", "name": "Crate counter",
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
fn config(root: &Path, required: &[(&str, &str)]) -> Config {
    let list: Vec<_> = required.iter().map(|(id, h)| serde_json::json!({ "id": id, "blake3": h })).collect();
    let level = serde_json::json!({
        "world": { "packs": list },
        "boxes": [{ "block": "stone", "from": [-16, -1, -16], "to": [16, -1, 16] }],
    });
    let mut cfg = Config::new(root.join("world.db").to_str().unwrap(), vox_core::palette_names(BLOCKS).unwrap());
    cfg.name = "pack-script".into();
    cfg.seed = Some(level.to_string());
    cfg.blocks_json = Some(BLOCKS.into());
    cfg.packs = Some(root.join("packs"));
    cfg.props = repo().join("data/props");
    cfg.trust_moves = true;
    cfg.snapshot_every = Duration::from_secs(3600);
    cfg
}

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

/// The next notice within `secs`, if one comes.
async fn notice(ws: &mut Ws, secs: f32) -> Option<String> {
    let until = tokio::time::Instant::now() + Duration::from_secs_f32(secs);
    loop {
        let m = tokio::time::timeout_at(until, ws.next()).await.ok()??.ok()?;
        if let Message::Binary(b) = m
            && let ToClient::Notice { text } = wire::decode(&b).unwrap()
        {
            return Some(text);
        }
    }
}

async fn join_guest(url: &str, name: &str) -> Ws {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap().unwrap().unwrap();
        if let Message::Binary(b) = m
            && matches!(wire::decode(&b).unwrap(), ToClient::Ready)
        {
            return ws;
        }
    }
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

fn prop(hash: &str, at: [i32; 3]) -> Prop {
    Prop { prop: vox_format::Hash::from_hex(hash).unwrap().0, at, yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None }
}

/// Adds one prop row while the world is closed (with its edit), the way the world would, and
/// returns its id. `cell` is where it sits, for its zone (as `use_event.rs` does).
fn insert_prop(db: &Path, p: Prop, cell: [i32; 3]) -> EntityId {
    let c = Component::Prop(p);
    let mut conn = rusqlite::Connection::open(db).unwrap();
    let id: u32 = conn.query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM entities", [], |r| r.get(0)).unwrap();
    let seq: i64 = conn.query_row("SELECT value FROM meta WHERE key = 'seq'", [], |r| r.get::<_, String>(0)).unwrap().parse::<i64>().unwrap() + 1;
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let zone = vox_format::zone_of(ChunkKey::of(cell));
    let data = wire::encode(&c);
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
    t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('seq', ?1)", [seq.to_string()]).unwrap();
    t.commit().unwrap();
    EntityId(id)
}

/// A trigger's saved state (`trigger_state.data`) and its switch-off reason, by key.
fn saved(db: &Path, key: &str) -> Option<(String, Option<String>)> {
    let c = rusqlite::Connection::open(db).unwrap();
    c.query_row("SELECT data, off FROM trigger_state WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_counter_counts_its_uses_and_tells_the_player() {
    let root = fresh("counter");
    let (built, counter) = build(&root);
    let blake3 = assemble(&root, &built, &counter);
    let db = root.join("world.db");
    let cfg = || config(&root, &[(PACK, &blake3)]);

    // the world is made once (with the pack required); the counter is put in while it is closed
    run_world(cfg()).await;
    // in reach of Ann at the origin (8 m, as use_event.rs's near prop is), in the zone of cell [2, 0, 0]
    let at = insert_prop(&db, prop(&counter, [10, 0, 2]), [2, 0, 0]);

    let (server, url) = open_world(cfg()).await;
    let mut ann = join_guest(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    send(&mut ann, &ToServer::Use { prop: at }).await;
    assert_eq!(notice(&mut ann, 5.0).await.as_deref(), Some("Opened 1 times."));
    // a second use, after the rate limit's bucket has room
    tokio::time::sleep(Duration::from_millis(300)).await;
    send(&mut ann, &ToServer::Use { prop: at }).await;
    assert_eq!(notice(&mut ann, 5.0).await.as_deref(), Some("Opened 2 times."));
    drop(ann);
    server.shutdown().await;

    let key = format!("p{PACK}/count-uses/{}", at.0);
    let (data, off) = saved(&db, &key).unwrap_or_else(|| panic!("no saved state under {key}"));
    let state: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(state["uses"].as_i64(), Some(2), "the saved state: {data}");
    assert_eq!(off, None, "the trigger was switched off");
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trigger_that_watches_the_base_crate_is_switched_off() {
    let root = fresh("base-crate");
    let (built, _counter) = build(&root);
    // the same pack, but its trigger names the base Crate
    let blake3 = assemble(&root, &built, BASE_CRATE);
    let db = root.join("world.db");
    let cfg = || config(&root, &[(PACK, &blake3)]);

    run_world(cfg()).await;
    let crate_id = insert_prop(&db, prop(BASE_CRATE, [10, 0, 2]), [2, 0, 0]);

    let (server, url) = open_world(cfg()).await;
    let mut ann = join_guest(&url, "Ann").await;
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    send(&mut ann, &ToServer::Use { prop: crate_id }).await;
    assert_eq!(notice(&mut ann, 1.0).await, None, "a switched-off trigger said something");
    drop(ann);
    server.shutdown().await;

    // switched off at load, with its reason kept; it never ran on the Crate
    let (_, off) = saved(&db, &format!("p{PACK}/count-uses")).expect("the off state is kept");
    assert_eq!(off.as_deref(), Some(NOT_ONLY_THE_PACKS));
    assert!(saved(&db, &format!("p{PACK}/count-uses/{}", crate_id.0)).is_none(), "the trigger ran on the base Crate");
    let _ = std::fs::remove_dir_all(&root);
}
