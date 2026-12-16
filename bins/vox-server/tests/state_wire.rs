//! Per-block state over real WebSockets (docs/design/block-state.md §2): a chunk's states come
//! straight after the chunk on joining, they survive a restart, a block change clears them from
//! storage, and a snapshot restore clears them. The states are written to the database before the
//! world opens (fire, which sets them while the world runs, is a later bead).

use std::{path::Path, time::Duration};

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use vox_core::{
    state::{ChunkStates, Kind},
    wire::{self, Applied, PROTOCOL, ToClient, ToServer},
    world::ChunkKey,
};
use vox_server::{Config, Restore, Server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Grass under the spawn: chunk [0, -1, 0] holds it.
const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-8, -1, -8], "to": [8, -1, 8] } ] }"#;

/// The chunk with the grass, and a cell in it at the grass's level.
const CHUNK: ChunkKey = ChunkKey([0, -1, 0]);
const CELL: [i32; 3] = [2, -1, 2];
/// The cell's index in its chunk: y*1024 + z*32 + x, with local y 31 (the cell is at -1) and
/// local x and z 2.
const INDEX: u16 = 31 * 1024 + 2 * 32 + 2;

/// A directory of its own for one test, empty.
fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vox-state-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn config(db: &Path, snapshots: Option<&Path>) -> Config {
    let mut c = Config::new(db, ["grass", "stone"].map(String::from).to_vec());
    c.name = "test".into();
    c.seed = Some(LEVEL.into());
    c.trust_moves = true;
    c.flush_every = Duration::from_millis(200);
    c.snapshots = snapshots.map(|p| p.to_path_buf());
    c
}

/// Writes one chunk's states into the world's database, as a world saved with them has.
fn seed(db: &Path, key: ChunkKey, s: &ChunkStates) {
    let c = rusqlite::Connection::open(db).unwrap();
    c.execute_batch("CREATE TABLE IF NOT EXISTS chunk_state(x INTEGER, y INTEGER, z INTEGER, data BLOB NOT NULL, PRIMARY KEY(x, y, z));").unwrap();
    c.execute(
        "INSERT OR REPLACE INTO chunk_state(x, y, z, data) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![key.0[0], key.0[1], key.0[2], s.encode()],
    )
    .unwrap();
}

/// How many rows of the table are for chunk `key`, read after the server has closed.
fn rows(db: &Path, key: ChunkKey) -> i64 {
    let c = rusqlite::Connection::open(db).unwrap();
    c.query_row("SELECT COUNT(*) FROM chunk_state WHERE x = ?1 AND y = ?2 AND z = ?3", rusqlite::params![key.0[0], key.0[1], key.0[2]], |r| r.get(0))
        .unwrap()
}

fn one_char_state() -> ChunkStates {
    let mut s = ChunkStates::new();
    s.set(INDEX, Kind::Char, 5).unwrap();
    s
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

/// Joins as a guest and returns the socket with every message a joining player is sent, up to
/// `Ready`.
async fn join(url: &str, name: &str) -> (Ws, Vec<ToClient>) {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &ToServer::Hello { protocol: PROTOCOL, name: name.into(), avatar: vec![], token: None, resume: None }).await;
    assert!(matches!(recv(&mut ws).await, ToClient::Welcome { .. }));
    let mut out = Vec::new();
    loop {
        let m = recv(&mut ws).await;
        let ready = matches!(m, ToClient::Ready);
        out.push(m);
        if ready {
            return (ws, out);
        }
    }
}

/// The next edit this player is sent (the world's answer to its own edit).
async fn next_edit(ws: &mut Ws) -> Vec<Applied> {
    loop {
        match recv(ws).await {
            ToClient::Edits(list) => return list,
            ToClient::Refused { id, why } => panic!("edit {id} refused: {why:?}"),
            _ => {}
        }
    }
}

/// The state messages a joining player got for the chunk.
fn states_of(msgs: &[ToClient], key: ChunkKey) -> Vec<ChunkStates> {
    msgs.iter()
        .filter_map(|m| match m {
            ToClient::ChunkState { key: k, data } if *k == key => Some(ChunkStates::decode(data).unwrap()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_chunks_states_come_straight_after_it_on_joining() {
    let d = dir("join");
    let db = d.join("world.db");
    seed(&db, CHUNK, &one_char_state());
    let (server, url) = serve(config(&db, None)).await;
    let (_ws, msgs) = join(&url, "Ann").await;
    let at = msgs.iter().position(|m| matches!(m, ToClient::Chunk { key, .. } if *key == CHUNK)).expect("the chunk is sent");
    let ToClient::ChunkState { key, .. } = &msgs[at + 1] else { panic!("after the chunk: {:?}", msgs[at + 1]) };
    assert_eq!(*key, CHUNK);
    let got = states_of(&msgs, CHUNK);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].get(INDEX, Kind::Char), 5);
    // a chunk with no states gets no ChunkState
    assert_eq!(msgs.iter().filter(|m| matches!(m, ToClient::ChunkState { .. })).count(), 1);
    server.shutdown().await;
}

#[tokio::test]
async fn states_survive_a_restart_and_a_block_change_clears_their_row() {
    let d = dir("clear");
    let db = d.join("world.db");
    seed(&db, CHUNK, &one_char_state());

    // open and close: the row is still there
    let (server, _) = serve(config(&db, None)).await;
    server.shutdown().await;
    assert_eq!(rows(&db, CHUNK), 1, "the row is kept across a restart");

    // open again: the states are back for the next player
    let (server, url) = serve(config(&db, None)).await;
    let (mut ws, msgs) = join(&url, "Ann").await;
    assert_eq!(states_of(&msgs, CHUNK).first().map(|s| s.get(INDEX, Kind::Char)), Some(5));

    // a block change at the cell clears its state; the close writes the chunk, and its row goes
    send(&mut ws, &ToServer::Pose { at: [0.5, 0.0, 0.5], blob: vec![] }).await;
    send(&mut ws, &ToServer::Edit { id: 1, cell: CELL, block: 0 }).await;
    let list = next_edit(&mut ws).await;
    assert_eq!(list.len(), 1);
    server.shutdown().await;
    assert_eq!(rows(&db, CHUNK), 0, "the block change removed the state's row");

    // and the next open has none to send
    let (server, url) = serve(config(&db, None)).await;
    let (_ws, msgs) = join(&url, "Bea").await;
    assert!(states_of(&msgs, CHUNK).is_empty());
    server.shutdown().await;
}

#[tokio::test]
async fn a_snapshot_restore_clears_the_states_and_their_rows() {
    let d = dir("restore");
    let db = d.join("world.db");
    let snaps = d.join("snapshots");
    std::fs::create_dir_all(&snaps).unwrap();
    seed(&db, CHUNK, &one_char_state());

    // closing takes a snapshot to go back to (snapshots hold blocks, not states)
    let (server, _) = serve(config(&db, Some(&snaps))).await;
    server.shutdown().await;
    assert_eq!(rows(&db, CHUNK), 1);

    vox_server::restore(config(&db, Some(&snaps)), Restore::Snapshot("latest".into())).unwrap();
    assert_eq!(rows(&db, CHUNK), 0, "the restore removed the rows");

    let (server, url) = serve(config(&db, Some(&snaps))).await;
    let (_ws, msgs) = join(&url, "Ann").await;
    assert!(states_of(&msgs, CHUNK).is_empty(), "and the world has none");
    server.shutdown().await;
}
