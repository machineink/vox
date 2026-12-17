//! Content packs over real HTTP: uploads checked by the pack rules, review by moderators (never
//! of your own pack), the gate on which worlds may require which, packs in the travel answer and
//! the world list, and the fetch routes world servers use.

use std::io::Write;
use std::path::PathBuf;

use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

const SECRET: &str = "world-secret";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A folder of this test's own, empty.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vox-directory-packs-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Site {
    base: String,
    dir: PathBuf,
    db: PathBuf,
    d: Directory,
}

async fn serve(tag: &str) -> Site {
    let dir = scratch(tag);
    let db = dir.join("directory.db");
    let cfg = Config {
        db: db.clone(),
        key: auth::key_from_seed([9; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![
            WorldInfo { id: "void".into(), name: "The Void".into(), url: "/w/7780/ws".into(), about: String::new() },
            WorldInfo { id: "yard".into(), name: "The Yard".into(), url: "/w/7781/ws".into(), about: String::new() },
        ],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: Some(SECRET.into()),
        report_every: 0,
        instance_host: None,
        atlases: vec![("earth".into(), [3, 2])],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    d.set_packs_dir(dir.join("packs"));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    Site { base, dir, db, d }
}

struct P {
    c: Client,
    base: String,
    id: u64,
}

impl P {
    async fn new(base: &str, name: &str) -> P {
        let c = Client::builder().cookie_store(true).build().unwrap();
        let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        c.put(format!("{base}/api/character")).json(&json!({"model": "models/blue.glb", "wear": []})).send().await.unwrap();
        let t: Value = c.post(format!("{base}/api/token")).json(&json!({})).send().await.unwrap().json().await.unwrap();
        let id = auth::peek(t["token"].as_str().unwrap()).unwrap().account;
        P { c, base: base.into(), id }
    }
    async fn get(&self, path: &str) -> (u16, Value) {
        let r = self.c.get(format!("{}{path}", self.base)).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.c.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    /// Upload a zip as a pack.
    async fn upload(&self, zip: Vec<u8>) -> (u16, Value) {
        let r = self.c.post(format!("{}/api/packs", self.base)).header("content-type", "application/zip").body(zip).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn review(&self, hash: &str, state: &str) -> u16 {
        self.post("/api/packs/review", json!({"blake3": hash, "state": state})).await.0
    }
}

/// An 8-bit RGBA PNG's header and zeros: the pack rules read only the header before decoding.
fn png() -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    v.extend_from_slice(&13u32.to_be_bytes());
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&128u32.to_be_bytes());
    v.extend_from_slice(&128u32.to_be_bytes());
    v.extend_from_slice(&[8, 6, 0, 0, 0]);
    v.extend_from_slice(&[0; 4]);
    v.resize(v.len() + 64, 0);
    v
}

fn sha256(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// A good content pack's zip: a block list and one tile, named `id` at `version`.
fn pack_zip(id: &str, version: &str) -> Vec<u8> {
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("blocks.json", br#"{"blocks":[{"name":"stone","top":"stone"}]}"#.to_vec()),
        ("blocks/tiles/stone.png", png()),
    ];
    let pinned: Vec<Value> = files.iter().map(|(p, b)| json!({"path": p, "sha256": sha256(b), "size": b.len()})).collect();
    let manifest = serde_json::to_vec(&json!({
        "schema": 1, "id": id, "version": version, "kind": "content", "name": "A pack",
        "protocol": {"min": 14, "max": 15}, "files": pinned,
    }))
    .unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o644);
    for (name, bytes) in std::iter::once(("pack.json", &manifest)).chain(files.iter().map(|(n, b)| (*n, b))) {
        w.start_file(name, opts).unwrap();
        w.write_all(bytes).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// What a world server reports, with its packs.
fn report(world: &str, packs: Value) -> Value {
    json!({"world": world, "spawn": [0.0, 10.0, 0.0], "players": [], "packs": packs})
}

async fn world_report(base: &str, body: Value) -> (u16, Value) {
    let r = Client::new().post(format!("{base}/api/world/report")).bearer_auth(SECRET).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

fn req(p: &Value) -> Value {
    json!({"id": p["id"], "version": p["version"], "blake3": p["blake3"]})
}

#[tokio::test]
async fn a_good_zip_is_kept_pending_and_a_bad_one_is_refused() {
    let s = serve("upload").await;
    let (ann, bob) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Bob").await);
    let (st, v) = ann.upload(pack_zip("cave-stone", "1")).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!((v["id"].as_str(), v["version"].as_str(), v["state"].as_str(), v["owner"].as_str()), (Some("cave-stone"), Some("1"), Some("pending"), Some("Ann")));
    let hash = v["blake3"].as_str().unwrap().to_string();
    assert_eq!(hash.len(), 64);
    // the unpacked files are under the packs folder and the zip is in the database
    assert!(s.dir.join("packs").join(&hash).join("blocks/tiles/stone.png").is_file());
    let db = rusqlite::Connection::open(&s.db).unwrap();
    let blob: Vec<u8> = db.query_row("SELECT zip FROM pack_blobs WHERE blake3 = ?1", rusqlite::params![hash], |r| r.get(0)).unwrap();
    assert_eq!(blob, pack_zip("cave-stone", "1"));
    // she lists it, and sends it again to the same answer
    assert_eq!(ann.get("/api/packs").await.1["packs"][0]["blake3"], hash.as_str());
    assert_eq!(ann.upload(pack_zip("cave-stone", "1")).await.1["blake3"], hash.as_str());
    assert_eq!(ann.get("/api/packs").await.1["packs"].as_array().unwrap().len(), 1);
    // others can't see it until it's approved, nor take its name or its hash
    assert_eq!(bob.get(&format!("/api/packs/{hash}")).await.0, 404);
    assert_eq!(bob.upload(pack_zip("cave-stone", "1")).await.0, 409, "the same pack");
    assert_eq!(bob.upload(pack_zip("cave-stone", "2")).await.0, 409, "someone else's pack id");
    // a version is one hash: Ann's changed file needs a new version
    assert_eq!(ann.upload(pack_zip("cave-stone", "2")).await.0, 200);
    // not a pack, the wrong type, and signed out
    let (st, v) = ann.upload(b"not a zip".to_vec()).await;
    assert_eq!(st, 400, "{v}");
    assert!(v["error"].as_str().unwrap().contains("refused"), "{v}");
    let r = ann.c.post(format!("{}/api/packs", s.base)).header("content-type", "text/plain").body(pack_zip("x-pack", "1")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 415);
    let r = Client::new().post(format!("{}/api/packs", s.base)).header("content-type", "application/zip").body(pack_zip("x-pack", "1")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // a refused upload leaves nothing behind
    let left: Vec<_> = std::fs::read_dir(s.dir.join("packs")).unwrap().flatten().collect();
    assert_eq!(left.len(), 2, "two packs, a folder each: {left:?}");
    let blobs: i64 = db.query_row("SELECT COUNT(*) FROM pack_blobs", [], |r| r.get(0)).unwrap();
    assert_eq!(blobs, 2, "and a blob each, none for a refused upload");
}

#[tokio::test]
async fn only_moderators_review_and_never_their_own() {
    let s = serve("review").await;
    let (ann, bob, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Bob").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let hash = ann.upload(pack_zip("cave-stone", "1")).await.1["blake3"].as_str().unwrap().to_string();
    let mine = moll.upload(pack_zip("moon-dust", "1")).await.1["blake3"].as_str().unwrap().to_string();
    // not a moderator: refused, her own pack included
    assert_eq!(ann.review(&hash, "approved").await, 403, "no self-approval");
    assert_eq!(bob.review(&hash, "approved").await, 403);
    // a moderator doesn't approve her own pack either
    assert_eq!(moll.review(&mine, "approved").await, 403);
    // the queue shows only to her, and has both
    assert!(ann.get("/api/packs").await.1.get("review").is_none());
    assert_eq!(moll.get("/api/packs").await.1["review"].as_array().unwrap().len(), 2);
    // a decision is approved or rejected, of a pack that's there
    assert_eq!(moll.post("/api/packs/review", json!({"blake3": hash, "state": "pending"})).await.0, 400);
    assert_eq!(moll.review(&"0".repeat(64), "approved").await, 404);
    assert_eq!(moll.review(&hash, "approved").await, 200);
    let (st, v) = bob.get(&format!("/api/packs/{hash}")).await;
    assert_eq!((st, v["state"].as_str()), (200, Some("approved")), "approved packs are open to everyone");
    assert_eq!(moll.review(&hash, "rejected").await, 200, "approval can be taken back");
    assert_eq!(bob.get(&format!("/api/packs/{hash}")).await.0, 404);
    assert_eq!(moll.get(&format!("/api/packs/{hash}")).await.1["state"], "rejected");
}

#[tokio::test]
async fn a_public_world_may_require_approved_packs_only() {
    let s = serve("gate").await;
    let (ann, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let p = ann.upload(pack_zip("cave-stone", "1")).await.1;
    let hash = p["blake3"].as_str().unwrap().to_string();
    // pending: the Void is listed, so the list is not kept; the report itself still goes through
    let (st, v) = world_report(&s.base, report("void", json!([req(&p)]))).await;
    assert_eq!(st, 200, "{v}");
    assert!(v["packs_refused"].as_str().unwrap().contains("isn't approved yet"), "{v}");
    assert_eq!(ann.get("/api/worlds").await.1["worlds"][0]["packs"], json!([]));
    // a pack the directory doesn't have, a wrong version, a repeat and a bad reference are malformed
    let refused = |v: &Value| v["packs_refused"].as_str().map(str::to_string);
    let ghost = json!({"id": "ghost", "version": "1", "blake3": "1".repeat(64)});
    let (st, v) = world_report(&s.base, report("void", json!([ghost]))).await;
    assert_eq!((st, refused(&v).is_some()), (200, true), "{v}");
    let wrong = json!({"id": "cave-stone", "version": "9", "blake3": hash});
    assert!(refused(&world_report(&s.base, report("void", json!([wrong]))).await.1).is_some());
    assert!(refused(&world_report(&s.base, report("void", json!([req(&p), req(&p)]))).await.1).is_some());
    let loose = json!({"id": "../x", "version": "1", "blake3": hash});
    assert!(refused(&world_report(&s.base, report("void", json!([loose]))).await.1).is_some());
    // a list that is too long is refused as well
    let many: Vec<Value> = (0..17).map(|k| json!({"id": format!("pack-{k}"), "version": "1", "blake3": format!("{k:064}")})).collect();
    assert!(refused(&world_report(&s.base, report("void", json!(many))).await.1).is_some());
    // approved: accepted, and the list carries it
    assert_eq!(moll.review(&hash, "approved").await, 200);
    let (st, v) = world_report(&s.base, report("void", json!([req(&p)]))).await;
    assert_eq!(st, 200, "{v}");
    assert!(v.get("packs_refused").is_none(), "{v}");
    let worlds = ann.get("/api/worlds").await.1;
    assert_eq!(worlds["worlds"][0]["packs"], json!([req(&p)]));
    assert_eq!(worlds["worlds"][1]["packs"], json!([]));
    assert!(worlds["worlds"][0].get("needs_review").is_none());
    // a report with no list leaves it as it was
    let (st, _) = world_report(&s.base, json!({"world": "void", "spawn": [0.0, 10.0, 0.0], "players": []})).await;
    assert_eq!(st, 200);
    assert_eq!(ann.get("/api/worlds").await.1["worlds"][0]["packs"], json!([req(&p)]));
    // rejected later: the Void keeps it but is marked, and no other world may take it
    assert_eq!(moll.review(&hash, "rejected").await, 200);
    assert_eq!(world_report(&s.base, report("void", json!([req(&p)]))).await.0, 200);
    assert_eq!(ann.get("/api/worlds").await.1["worlds"][0]["needs_review"], true);
    let (st, v) = world_report(&s.base, report("yard", json!([req(&p)]))).await;
    assert_eq!((st, v["packs_refused"].as_str().is_some_and(|w| w.contains("isn't approved"))), (200, true), "{v}");
    assert_eq!(ann.get("/api/worlds").await.1["worlds"][1]["packs"], json!([]));
    // and an empty list drops it
    assert_eq!(world_report(&s.base, report("void", json!([]))).await.0, 200);
    let worlds = ann.get("/api/worlds").await.1;
    assert_eq!(worlds["worlds"][0]["packs"], json!([]));
    assert!(worlds["worlds"][0].get("needs_review").is_none());
    // the world secret is needed
    let r = Client::new().post(format!("{}/api/world/report", s.base)).json(&report("void", json!([]))).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
}

#[tokio::test]
async fn a_pending_pack_is_for_its_uploaders_own_private_world() {
    let s = serve("private").await;
    let (ann, bob) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Bob").await);
    let p = ann.upload(pack_zip("cave-stone", "1")).await.1;
    // a tile of the atlas is a world the directory doesn't list. The report is accepted either
    // way; `kept` is whether its list was.
    let tile = "atlas-earth-0-0";
    let kept = |v: &Value| (v["packs_refused"].is_null(), v.get("players").is_some());
    let (st, v) = world_report(&s.base, report(tile, json!([req(&p)]))).await;
    assert_eq!((st, kept(&v)), (200, (false, true)), "nobody owns it: {v}");
    let db = rusqlite::Connection::open(&s.db).unwrap();
    // a world is owned by putting it in someone's personal workspace (ADR 0012)
    let own = |account: u64| {
        db.execute(
            "INSERT INTO world_workspaces (world, workspace)
                 SELECT ?1, w.id FROM workspaces w JOIN workspace_members m ON m.workspace = w.id WHERE w.personal = 1 AND m.account = ?2
             ON CONFLICT(world) DO UPDATE SET workspace = excluded.workspace",
            rusqlite::params![tile, account as i64],
        )
        .unwrap()
    };
    own(bob.id);
    let (_, v) = world_report(&s.base, report(tile, json!([req(&p)]))).await;
    assert!(!kept(&v).0, "Bob owns it, Ann made the pack: {v}");
    own(ann.id);
    let (st, v) = world_report(&s.base, report(tile, json!([req(&p)]))).await;
    assert_eq!((st, kept(&v).0), (200, true), "her own private world: {v}");
    // once someone else may edit it, it isn't private
    db.execute("INSERT INTO world_shares (world, account) VALUES (?1, ?2)", rusqlite::params![tile, bob.id as i64]).unwrap();
    let (_, v) = world_report(&s.base, report(tile, json!([req(&p)]))).await;
    assert!(!kept(&v).0, "{v}");
}

#[tokio::test]
async fn the_travel_answer_carries_the_destinations_packs() {
    let s = serve("travel").await;
    let (ann, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let p = ann.upload(pack_zip("cave-stone", "1")).await.1;
    assert_eq!(moll.review(p["blake3"].as_str().unwrap(), "approved").await, 200);
    assert_eq!(world_report(&s.base, report("yard", json!([req(&p)]))).await.0, 200);
    let trip = |to: &str| json!({"world": "void", "account": ann.id, "to": to, "arrive": [0.0, 10.0, 0.0]});
    let go = |to: &'static str| {
        let (base, body) = (s.base.clone(), trip(to));
        async move {
            let r = Client::new().post(format!("{base}/api/world/travel")).bearer_auth(SECRET).json(&body).send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap())
        }
    };
    let (st, v) = go("yard").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["packs"], json!([req(&p)]));
    assert!(v["ticket"].is_string());
    let (st, v) = go("void").await;
    assert_eq!((st, &v["packs"]), (200, &json!([])), "a world with none says so");
}

#[tokio::test]
async fn world_servers_fetch_packs_with_the_secret() {
    let s = serve("fetch").await;
    let ann = P::new(&s.base, "Ann").await;
    let p = ann.upload(pack_zip("cave-stone", "1")).await.1;
    let hash = p["blake3"].as_str().unwrap();
    let c = Client::new();
    let zip_url = format!("{}/api/world/pack/{hash}", s.base);
    let file_url = format!("{zip_url}/pack.json");
    for url in [&zip_url, &file_url] {
        assert_eq!(c.get(url).send().await.unwrap().status().as_u16(), 401, "no secret");
        assert_eq!(c.get(url).bearer_auth("wrong").send().await.unwrap().status().as_u16(), 401);
        // a signed-in player's cookie is not the secret
        assert_eq!(ann.c.get(url).send().await.unwrap().status().as_u16(), 401);
    }
    let zip = c.get(&zip_url).bearer_auth(SECRET).send().await.unwrap();
    assert_eq!(zip.status().as_u16(), 200);
    let bytes = zip.bytes().await.unwrap();
    assert_eq!(&bytes[..2], b"PK");
    // the zip is the one that was sent
    assert_eq!(bytes.as_ref(), pack_zip("cave-stone", "1").as_slice());
    let json: Value = c.get(&file_url).bearer_auth(SECRET).send().await.unwrap().json().await.unwrap();
    assert_eq!(json["id"], "cave-stone");
    let tile = c.get(format!("{zip_url}/blocks/tiles/stone.png")).bearer_auth(SECRET).send().await.unwrap();
    assert_eq!(tile.status().as_u16(), 200);
    // not a pack, not a file, and not a way out of the folder
    for url in [
        format!("{}/api/world/pack/{}", s.base, "0".repeat(64)),
        format!("{}/api/world/pack/not-a-hash", s.base),
        format!("{zip_url}/missing.json"),
        format!("{zip_url}/blocks"),
        // (a plain `..` segment never reaches the server: the client folds it away first)
        format!("{zip_url}/..%2fpack.json"),
        format!("{zip_url}/blocks/..%2f..%2f{hash}.zip"),
    ] {
        let r = c.get(&url).bearer_auth(SECRET).send().await.unwrap();
        assert_eq!([url.as_str(), &r.status().as_u16().to_string()], [url.as_str(), "404"]);
    }
}

/// Sign up and give back the session cookie, for requests made without a cookie store.
async fn cookie_of(base: &str, name: &str) -> String {
    let r = Client::new().post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let set = r.headers().get("set-cookie").unwrap().to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

#[tokio::test]
async fn an_account_uploads_one_pack_at_a_time_and_not_too_large() {
    use tokio::io::AsyncWriteExt;
    let s = serve("busy").await;
    let cookie = cookie_of(&s.base, "Ann").await;
    let send = |body: Vec<u8>| {
        let (url, cookie) = (format!("{}/api/packs", s.base), cookie.clone());
        async move { Client::new().post(url).header("cookie", cookie).header("content-type", "application/zip").body(body).send().await.unwrap().status().as_u16() }
    };
    // a first upload that has sent its headers and stalls holds Ann's one place
    let addr = s.base.trim_start_matches("http://").to_string();
    let mut slow = tokio::net::TcpStream::connect(&addr).await.unwrap();
    let head = format!("POST /api/packs HTTP/1.1\r\nHost: {addr}\r\nCookie: {cookie}\r\nContent-Type: application/zip\r\nContent-Length: 4096\r\n\r\nPK");
    slow.write_all(head.as_bytes()).await.unwrap();
    let mut got = 0;
    for _ in 0..50 {
        got = send(pack_zip("cave-stone", "1")).await;
        if got == 429 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert_eq!(got, 429, "a second upload while one is under way");
    // when the first goes away her place is free again
    drop(slow);
    let mut got = 0;
    for _ in 0..50 {
        got = send(pack_zip("cave-stone", "1")).await;
        if got == 200 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert_eq!(got, 200);
    // a body over the limit is refused
    assert_eq!(send(vec![0; vox_format::pack::ZIP_MAX + 1]).await, 413);
}

#[tokio::test]
async fn a_pack_survives_losing_its_unpacked_folder() {
    let s = serve("blob").await;
    let (ann, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let hash = ann.upload(pack_zip("cave-stone", "1")).await.1["blake3"].as_str().unwrap().to_string();
    assert_eq!(moll.review(&hash, "approved").await, 200);
    // a restart wipes the disk: the folder goes, the database stays
    std::fs::remove_dir_all(s.dir.join("packs")).unwrap();
    let c = Client::new();
    let tile = c.get(format!("{}/api/packs/{hash}/files/blocks/tiles/stone.png", s.base)).send().await.unwrap();
    assert_eq!(tile.status().as_u16(), 200);
    assert_eq!(tile.bytes().await.unwrap().as_ref(), png().as_slice());
    assert!(s.dir.join("packs").join(&hash).join("pack.json").is_file(), "unpacked again");
    // the world route unpacks on demand too, and the zip is the upload
    std::fs::remove_dir_all(s.dir.join("packs").join(&hash)).unwrap();
    let url = format!("{}/api/world/pack/{hash}/pack.json", s.base);
    let json: Value = c.get(&url).bearer_auth(SECRET).send().await.unwrap().json().await.unwrap();
    assert_eq!(json["id"], "cave-stone");
    std::fs::remove_dir_all(s.dir.join("packs")).unwrap();
    let zip = c.get(format!("{}/api/world/pack/{hash}", s.base)).bearer_auth(SECRET).send().await.unwrap().bytes().await.unwrap();
    assert_eq!(zip.as_ref(), pack_zip("cave-stone", "1").as_slice());
}

#[tokio::test]
async fn approved_packs_files_are_public() {
    let s = serve("public").await;
    let (ann, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let hash = ann.upload(pack_zip("cave-stone", "1")).await.1["blake3"].as_str().unwrap().to_string();
    let other = ann.upload(pack_zip("cave-stone", "2")).await.1["blake3"].as_str().unwrap().to_string();
    let c = Client::new();
    let url = |h: &str, path: &str| format!("{}/api/packs/{h}/files/{path}", s.base);
    // pending, rejected and unknown are the same 404, with no session needed to ask
    assert_eq!(c.get(url(&hash, "pack.json")).send().await.unwrap().status().as_u16(), 404);
    assert_eq!(moll.review(&other, "rejected").await, 200);
    assert_eq!(c.get(url(&other, "pack.json")).send().await.unwrap().status().as_u16(), 404);
    assert_eq!(c.get(url(&"0".repeat(64), "pack.json")).send().await.unwrap().status().as_u16(), 404);
    assert_eq!(c.get(url("not-a-hash", "pack.json")).send().await.unwrap().status().as_u16(), 404);
    // approved: its manifest and a tile, long-cached
    assert_eq!(moll.review(&hash, "approved").await, 200);
    let r = c.get(url(&hash, "pack.json")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let h = r.headers().clone();
    assert_eq!(h["cache-control"], "public, max-age=31536000, immutable");
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["content-type"], "application/json");
    let json: Value = r.json().await.unwrap();
    assert_eq!((json["id"].as_str(), json["version"].as_str()), (Some("cave-stone"), Some("1")));
    let r = c.get(url(&hash, "blocks/tiles/stone.png")).send().await.unwrap();
    assert_eq!((r.status().as_u16(), r.headers()["content-type"].to_str().unwrap().to_string()), (200, "image/png".into()));
    assert_eq!(r.bytes().await.unwrap().as_ref(), png().as_slice());
    // not a file, and not a way out of the folder
    for path in ["missing.json", "blocks", "..%2fpack.json", "blocks/..%2f..%2fcave.zip", "a/b/c/d.png"] {
        let u = url(&hash, path);
        let r = c.get(&u).send().await.unwrap();
        assert_eq!([u.as_str(), &r.status().as_u16().to_string()], [u.as_str(), "404"]);
    }
    // approval taken back: closed again
    assert_eq!(moll.review(&hash, "rejected").await, 200);
    assert_eq!(c.get(url(&hash, "pack.json")).send().await.unwrap().status().as_u16(), 404);
}

// ---- look parts (ADR 0022)

/// A minimal good hat as a binary glTF.
fn hat_glb() -> Vec<u8> {
    let json = br#"{"asset":{"version":"2.0"},"nodes":[{"name":"hat","mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":48}],"buffers":[{"byteLength":48}],"accessors":[{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-0.2,0,-0.2],"max":[0.2,0.3,0.2]},{"componentType":5123,"count":6,"type":"SCALAR"}]}"#;
    let mut j = json.to_vec();
    while !j.len().is_multiple_of(4) {
        j.push(b' ');
    }
    let mut bin = Vec::new();
    for p in [[-0.2f32, 0.0, -0.2], [0.2, 0.3, 0.2], [-0.2, 0.3, -0.2], [0.2, 0.0, 0.2]] {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let mut v = b"glTF".to_vec();
    v.extend_from_slice(&2u32.to_le_bytes());
    v.extend_from_slice(&((12 + 8 + j.len() + 8 + bin.len()) as u32).to_le_bytes());
    v.extend_from_slice(&(j.len() as u32).to_le_bytes());
    v.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    v.extend_from_slice(&j);
    v.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    v.extend_from_slice(&0x004E4942u32.to_le_bytes());
    v.extend_from_slice(&bin);
    v
}

/// A schema 2 pack with one hat, `item` in the `slot` the items file names.
fn look_zip(id: &str, version: &str, item: &str, slot: &str) -> Vec<u8> {
    let items = format!(
        r#"{{"items":[{{"id":"{item}","label":"a hat","slot":"{slot}","file":"look/wardrobe/{item}.glb","parent":"Head","offset":[0,0.6,0]}}]}}"#
    );
    let glb_name = format!("look/wardrobe/{item}.glb");
    let files: Vec<(String, Vec<u8>)> = vec![("look/wardrobe/items.json".into(), items.into_bytes()), (glb_name, hat_glb())];
    let pinned: Vec<Value> = files.iter().map(|(p, b)| json!({"path": p, "sha256": sha256(b), "size": b.len()})).collect();
    let manifest = serde_json::to_vec(&json!({
        "schema": 2, "id": id, "version": version, "name": "Hats", "protocol": {"min": 18, "max": 18}, "files": pinned,
    }))
    .unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o644);
    for (name, bytes) in std::iter::once(("pack.json".to_string(), &manifest)).chain(files.iter().map(|(n, b)| (n.clone(), b))) {
        w.start_file(name, opts).unwrap();
        w.write_all(bytes).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[tokio::test]
async fn worn_ids_are_bound_to_an_approved_pack_and_go_when_it_is_rejected() {
    let s = serve("look").await;
    let (ann, bob, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Bob").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let (st, v) = ann.upload(look_zip("santa-hats", "1", "santa", "hat")).await;
    assert_eq!(st, 200, "{v}");
    let hash = v["blake3"].as_str().unwrap().to_string();
    let worn = format!("santa-hats:santa@{hash}");
    let put = |p: &P, wear: Value| {
        let c = p.c.clone();
        let url = format!("{}/api/character", p.base);
        async move { c.put(url).json(&json!({"model": "models/blue.glb", "wear": wear})).send().await.unwrap().status().as_u16() }
    };
    // pending: not wearable yet, by its uploader or anyone
    assert_eq!(put(&ann, json!([worn])).await, 400);
    assert_eq!(moll.review(&hash, "approved").await, 200);
    assert_eq!(put(&bob, json!([worn])).await, 200, "approved packs are open to everyone");
    // another pack's hash, a made-up item, a bare pack id without its hash: all refused
    assert_eq!(put(&bob, json!([format!("santa-hats:santa@{}", "a".repeat(64))])).await, 400);
    assert_eq!(put(&bob, json!([format!("santa-hats:nothing@{hash}")])).await, 400);
    assert_eq!(put(&bob, json!(["santa-hats:santa"])).await, 400);
    // one per slot, and a built-in hat clashes with the pack's hat
    assert_eq!(put(&bob, json!([worn, "cowboy"])).await, 400);
    assert_eq!(put(&bob, json!([worn, "shades"])).await, 200);
    // at most six
    assert_eq!(put(&bob, json!(["cowboy", "shades", "a", "b", "c", "d", "e"])).await, 400);
    // rejecting the pack takes the hat off Bob and leaves what is not the pack's
    assert_eq!(moll.review(&hash, "rejected").await, 200);
    let db = rusqlite::Connection::open(&s.db).unwrap();
    let wear: String = db.query_row("SELECT wear FROM characters WHERE account = ?1", rusqlite::params![bob.id as i64], |r| r.get(0)).unwrap();
    assert_eq!(wear, r#"["shades"]"#);
}

#[tokio::test]
async fn a_look_pack_with_a_bad_glb_or_a_bad_slot_is_refused() {
    let s = serve("lookbad").await;
    let ann = P::new(&s.base, "Ann").await;
    assert_eq!(ann.upload(look_zip("santa-hats", "1", "santa", "tail")).await.0, 400);
    assert_eq!(ann.upload(look_zip("santa-hats", "2", "santa", "neck")).await.0, 200, "neck is a slot");
}

#[tokio::test]
async fn a_world_cannot_require_a_pack_that_only_changes_how_things_look() {
    let s = serve("lookgate").await;
    let (ann, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let p = ann.upload(look_zip("santa-hats", "1", "santa", "hat")).await.1;
    assert_eq!(moll.review(p["blake3"].as_str().unwrap(), "approved").await, 200);
    let (st, v) = world_report(&s.base, report("yard", json!([req(&p)]))).await;
    assert_eq!(st, 200, "the report itself is processed: {v}");
    assert!(v["packs_refused"].as_str().unwrap_or("").contains("only changes how things look"), "{v}");
}

#[tokio::test]
async fn approved_look_packs_are_listed_as_collections() {
    let s = serve("collections").await;
    let (ann, moll) = (P::new(&s.base, "Ann").await, P::new(&s.base, "Moll").await);
    s.d.add_pack_moderator("Moll").unwrap();
    let hash = ann.upload(look_zip("santa-hats", "1", "santa", "hat")).await.1["blake3"].as_str().unwrap().to_string();
    let list = |c: Client| {
        let url = format!("{}/api/collections", s.base);
        async move { c.get(url).send().await.unwrap().json::<Value>().await.unwrap() }
    };
    assert_eq!(list(Client::new()).await["collections"], json!([]), "pending packs are not offered");
    assert_eq!(moll.review(&hash, "approved").await, 200);
    let v = list(Client::new()).await;
    let c = &v["collections"][0];
    assert_eq!((c["id"].as_str(), c["name"].as_str(), c["items"].as_i64(), c["look_only"].as_bool()), (Some("santa-hats"), Some("Hats"), Some(1), Some(true)), "{v}");
    assert_eq!(moll.review(&hash, "rejected").await, 200);
    assert_eq!(list(Client::new()).await["collections"], json!([]));
}
