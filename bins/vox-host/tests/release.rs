//! Releases (vox.directory C4): a world's snapshot pinned by its root, outliving the world's own
//! snapshots, and a session started from it under its own name.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use vox_core::{
    ChunkKey, World,
    wire::{self, PROTOCOL, ToClient, ToServer},
    world::Bounds,
};
use vox_format::{DirStore, Snapshots, Zone, ZoneKey, zone_of};
use vox_host::{Host, Instances, Options, Spec};
use vox_server::Config;

const LEVEL: &str = r#"{ "world": { "sky": "void" }, "boxes": [ { "block": "grass", "from": [-4, -1, -4], "to": [4, -1, 4] } ] }"#;
const SECRET: &str = "s3cret";

async fn post(addr: &str, path: &str, secret: Option<&str>, body: serde_json::Value) -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let body = body.to_string();
    let auth = secret.map_or(String::new(), |s| format!("Authorization: Bearer {s}\r\n"));
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!("POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    let code = out.get(9..12).and_then(|c| c.parse().ok()).unwrap_or(0);
    (code, out.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default())
}

async fn welcomed_by(url: &str) -> String {
    let (mut ws, _) = connect_async(url).await.unwrap();
    let hello = ToServer::Hello { protocol: PROTOCOL, name: "Sam".into(), avatar: vec![], token: None, resume: None };
    ws.send(Message::Binary(wire::encode(&hello).into())).await.unwrap();
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("timed out").unwrap().unwrap();
        if let Message::Binary(b) = m
            && let ToClient::Welcome { world, .. } = wire::decode(&b).unwrap()
        {
            return world;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pinned_release_starts_sessions_after_the_world_lets_it_go() {
    let dir = std::env::temp_dir().join(format!("vox-host-release-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (snaps_dir, releases) = (dir.join("yard.db.snapshots"), dir.join("releases"));
    // the world's snapshot as its builder left it: a stone pillar its seed doesn't have
    let snaps = Snapshots::new(DirStore::new(&snaps_dir));
    let mut built = World::new(Bounds::default(), 3);
    for y in 0..4 {
        built.set([2, y, 2], 2);
    }
    let z = zone_of(ChunkKey::of([2, 0, 2]));
    let keys: Vec<ChunkKey> = built.keys().into_iter().filter(|k| zone_of(*k) == z).collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let pillar = snaps.take(None, &[Zone::from_chunks(z, 2, keys.iter().map(|k| (*k, built.chunk(*k).unwrap())))], now, 1, 2).unwrap();
    let root = pillar.root.hex();
    assert_eq!(z, ZoneKey { x: 0, z: 0 });

    let mut cfg = Config::new(dir.join("yard.db"), ["grass", "stone"].map(String::from).to_vec());
    cfg.name = "yard".into();
    cfg.seed = Some(LEVEL.into());
    cfg.snapshots = Some(snaps_dir.clone());
    cfg.max_players = 6;
    let base = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    let instances = Instances { base, templates: dir.join("dungeons"), secret: SECRET.into(), idle: Duration::from_secs(60), most: 2, players: 8, releases: Some(releases.clone()) };
    // a session left by a host that stopped is cleared on start
    std::fs::create_dir_all(releases.join(".running/old.1")).unwrap();
    let spec = Spec { id: "yard".into(), aliases: vec!["7781".into()], cfg, keep: true };
    let host = Host::start(vec![spec], Options { idle: None, instances: Some(instances), ..Default::default() }).await.unwrap();
    assert!(!releases.join(".running/old.1").exists());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let router = host.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    // only the directory pins; a world it hasn't, a root that isn't one, a snapshot it never took
    let pin = |root: Option<&str>| serde_json::json!({ "world": "yard", "root": root });
    assert_eq!(post(&addr, "/api/host/release", None, pin(Some(&root))).await.0, 401);
    assert_eq!(post(&addr, "/api/host/release", Some(SECRET), serde_json::json!({ "world": "orbit" })).await.0, 404);
    assert_eq!(post(&addr, "/api/host/release", Some(SECRET), pin(Some("xyz"))).await.0, 400);
    assert_eq!(post(&addr, "/api/host/release", Some(SECRET), pin(Some(&"0".repeat(32)))).await.0, 404);
    // pinned by its root (by the world's old port too), twice is no harm
    for world in ["yard", "7781"] {
        let (code, body) = post(&addr, "/api/host/release", Some(SECRET), serde_json::json!({ "world": world, "root": root })).await;
        assert_eq!(code, 200, "{body}");
        let said: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!((said["world"].as_str(), said["root"].as_str(), said["snapshot"].as_str()), (Some("yard"), Some(root.as_str()), Some(pillar.id.as_str())));
    }
    // without a root: whatever the world's latest is
    assert_eq!(post(&addr, "/api/host/release", Some(SECRET), pin(None)).await.0, 200);

    // the world lets its snapshots go (a week on); the pin is what's left
    host.shutdown().await;
    std::fs::remove_dir_all(&snaps_dir).unwrap();
    let mut cfg = Config::new(dir.join("yard.db"), ["grass", "stone"].map(String::from).to_vec());
    cfg.name = "yard".into();
    cfg.seed = Some(LEVEL.into());
    cfg.max_players = 6;
    let base = Config::new(":memory:", ["grass", "stone"].map(String::from).to_vec());
    let instances = Instances { base, templates: dir.join("dungeons"), secret: SECRET.into(), idle: Duration::from_secs(1), most: 2, players: 8, releases: Some(releases.clone()) };
    let spec = Spec { id: "yard".into(), aliases: vec![], cfg, keep: true };
    let host = Host::start(vec![spec], Options { idle: None, instances: Some(instances), ..Default::default() }).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let router = host.router();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    // a world with no snapshots of its own can't be pinned now
    assert_eq!(post(&addr, "/api/host/release", Some(SECRET), pin(None)).await.0, 404);

    // a session: a release not pinned, a world not here, both or neither of template and release
    let session = |id: &str, world: &str, release: &str| serde_json::json!({ "id": id, "world": world, "release": release, "minutes": 60, "players": 50 });
    assert_eq!(post(&addr, "/api/host/instance", Some(SECRET), session("yard-s0", "yard", &"0".repeat(32))).await.0, 404);
    assert_eq!(post(&addr, "/api/host/instance", Some(SECRET), session("yard-s0", "orbit", &root)).await.0, 404);
    let both = serde_json::json!({ "id": "yard-s0", "template": "crypt", "world": "yard", "release": root, "minutes": 60 });
    assert_eq!(post(&addr, "/api/host/instance", Some(SECRET), both).await.0, 400);
    assert_eq!(post(&addr, "/api/host/instance", Some(SECRET), serde_json::json!({ "id": "yard-s0", "minutes": 60 })).await.0, 400);
    assert!(!host.ids().contains(&"yard-s0".to_string()));
    // made from the pin, under its own name
    let (code, body) = post(&addr, "/api/host/instance", Some(SECRET), session("yard-s1", "yard", &root)).await;
    assert_eq!(code, 200, "{body}");
    assert!(body.contains(r#""made":true"#));
    assert_eq!(welcomed_by(&format!("ws://{addr}/w/yard-s1/ws")).await, "yard-s1");
    // it is the pillar: the session's own store holds the seeded world it left on start, and then
    // the pinned world (its root) restored over it
    let running: Vec<_> = std::fs::read_dir(releases.join(".running")).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(running.len(), 1);
    let own = Snapshots::new(DirStore::new(&running[0]));
    let roots: Vec<_> = own.list().unwrap().into_iter().map(|m| m.root.hex()).collect();
    assert_eq!(roots.last(), Some(&root), "{roots:?}");
    assert!(roots.iter().any(|r| *r != root), "the seeded world was left first: {roots:?}");
    // empty for a while, it goes, and its own copy with it; the pin stays
    let mut gone = false;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if !host.ids().contains(&"yard-s1".to_string()) && !running[0].exists() {
            gone = true;
            break;
        }
    }
    assert!(gone, "an empty session should go, with its own snapshots");
    host.shutdown().await;
    assert!(Snapshots::new(DirStore::new(releases.join("yard"))).with_root(&pillar.root).unwrap().is_some());
    let _ = std::fs::remove_dir_all(dir);
}
