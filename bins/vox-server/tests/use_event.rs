//! `ToServer::Use`: a player who uses a prop within reach raises a `use` event for each trigger
//! watching that prop. A use from further off than `edit::REACH` does nothing, and a player's
//! uses are held to a rate of their own (4 a second, a burst of 4).

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rusqlite::OptionalExtension;
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    ChunkKey,
    entity::{Component, EntityId, Prop},
    trigger::{On, Trigger, Watch},
    wire::{self, PROTOCOL, ToServer},
};
use vox_server::{Config, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A floor and a spawn, nothing else.
const LEVEL: &str = r#"{ "world": { "sky": "void" },
  "boxes": [ { "block": "grass", "from": [-16, -1, -16], "to": [16, -1, 16] } ] }"#;

/// Counts its calls in the trigger's state: `uses`.
const USE_SRC: &str = "function on_use(ev, ctx)\n  ctx.state.uses = (ctx.state.uses or 0) + 1\nend\n";

async fn send(ws: &mut Ws, m: &ToServer) {
    ws.send(Message::Binary(wire::encode(m).into())).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn use_raises_events_in_reach_and_is_rate_limited() {
    let dir = std::env::temp_dir().join(format!("vox-server-use-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("use.db").to_str().unwrap().to_string();
    let config = || {
        let mut cfg = Config::new(&db, ["grass", "stone"].map(String::from).to_vec());
        cfg.name = "use-test".into();
        cfg.seed = Some(LEVEL.into());
        cfg.trust_moves = true;
        cfg.snapshot_every = Duration::from_secs(3600);
        cfg
    };

    // the world is made once; the props, the script and the triggers are put in while it is
    // closed, as the objective test puts its entity in
    run_world(config()).await;
    let hash = vox_format::script::hash(USE_SRC.as_bytes()).0;
    {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute("INSERT OR IGNORE INTO scripts(hash, source) VALUES (?1, ?2)", rusqlite::params![hash.to_vec(), USE_SRC.as_bytes()]).unwrap();
    }
    // a prop 2 blocks off (in reach) and one 40 blocks off (10 m, past the 8 m reach); a trigger on each
    let near = insert_entity(&db, &Component::Prop(prop([10, 0, 2])), [2, 0, 0]);
    let far = insert_entity(&db, &Component::Prop(prop([200, 0, 2])), [40, 0, 0]);
    let t_near = insert_entity(&db, &Component::Trigger(trigger("near", near, hash)), [0, 0, 0]);
    let t_far = insert_entity(&db, &Component::Trigger(trigger("far", far, hash)), [0, 0, 0]);

    let (server, url) = open_world(config()).await;
    let mut ann = join_guest(&url, "Ann").await;
    // Ann stands by the origin, so the near prop is in reach and the far one is not
    send(&mut ann, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;

    // the far prop: nothing happens
    send(&mut ann, &ToServer::Use { prop: far }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    // the near prop: one use, then ten at once. The bucket holds 4, so 4 of the 11 count
    send(&mut ann, &ToServer::Use { prop: near }).await;
    for _ in 0..10 {
        send(&mut ann, &ToServer::Use { prop: near }).await;
    }
    tokio::time::sleep(Duration::from_millis(1100)).await;
    // a second on, the bucket has refilled to its 4: four more count, and two more do not
    for _ in 0..6 {
        send(&mut ann, &ToServer::Use { prop: near }).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    drop(ann);
    server.shutdown().await;

    // 4, then 4 after a second; one more if the burst took over 250 ms and the bucket refilled
    let near = uses_of(&db, t_near);
    assert!(matches!(near, Some(8) | Some(9)), "the near prop's uses: {near:?}");
    assert_eq!(uses_of(&db, t_far), None, "a use from out of reach ran a trigger");
    let _ = std::fs::remove_dir_all(&dir);
}

fn prop(at: [i32; 3]) -> Prop {
    Prop { prop: [7; 16], at, yaw: 0, variant: 0, state: 0, channel: None, text: None, owner: None }
}

fn trigger(name: &str, prop: EntityId, script: [u8; 16]) -> Trigger {
    Trigger {
        name: name.into(),
        watch: Watch::Prop { prop },
        on: vec![On::Use],
        script,
        func: "on_use".into(),
        params: "{}".into(),
        owner: None,
        enabled: true,
        off: None,
    }
}

/// Adds one entity row while the world is closed (with its edit), the way the world would, and
/// returns its id. `cell` is where it sits, for its zone.
fn insert_entity(db: &str, c: &Component, cell: [i32; 3]) -> EntityId {
    let mut conn = rusqlite::Connection::open(db).unwrap();
    let id: u32 = conn.query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM entities", [], |r| r.get(0)).unwrap();
    let seq: i64 = conn.query_row("SELECT value FROM meta WHERE key = 'seq'", [], |r| r.get::<_, String>(0)).unwrap().parse::<i64>().unwrap() + 1;
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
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
    t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('seq', ?1)", [seq.to_string()]).unwrap();
    t.commit().unwrap();
    EntityId(id)
}

/// How many uses a trigger counted in its saved state (`ctx.state.uses`); None when it has no
/// saved state, which is what a trigger that never ran has.
fn uses_of(db: &str, trigger: EntityId) -> Option<i64> {
    let c = rusqlite::Connection::open(db).unwrap();
    let data: Option<String> = c
        .query_row("SELECT data FROM trigger_state WHERE key = ?1", [format!("e{}", trigger.0)], |r| r.get(0))
        .optional()
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&data?).unwrap();
    v["uses"].as_i64()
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

async fn join_guest(url: &str, name: &str) -> Ws {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap().unwrap().unwrap();
        if let Message::Binary(b) = m
            && matches!(wire::decode(&b).unwrap(), vox_core::wire::ToClient::Ready)
        {
            return ws;
        }
    }
}
