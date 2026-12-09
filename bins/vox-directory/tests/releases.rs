//! Releases (ADR 0012, 0013, 0014; C3): numbering, immutability once submitted, the rating floor
//! from a world's packs, the hold setting and the moderators' decision, and a non-content-manager
//! refused.

use std::path::PathBuf;

use reqwest::Client;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config(db: PathBuf) -> Config {
    Config {
        db,
        key: auth::key_from_seed([5; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![WorldInfo { id: "void".into(), name: "The Void".into(), url: ":7780".into(), about: String::new() }],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: None,
        report_every: 0,
        instance_host: None,
        atlases: vec![],
        reports: None,
        release: None,
    }
}

fn db_file(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("vox-releases-{tag}-{}-{stamp}.db", std::process::id()))
}

async fn serve(db: PathBuf) -> (Directory, String) {
    let d = Directory::open(config(db)).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.clone().router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base)
}

struct P {
    c: Client,
    base: String,
}

impl P {
    async fn new(base: &str, name: &str) -> P {
        let c = Client::builder().cookie_store(true).build().unwrap();
        let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        P { c, base: base.into() }
    }
    fn anon(base: &str) -> P {
        P { c: Client::new(), base: base.into() }
    }
    async fn get(&self, path: &str) -> (u16, Value) {
        let r = self.c.get(format!("{}{path}", self.base)).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.c.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn put(&self, path: &str, body: Value) -> u16 {
        self.c.put(format!("{}{path}", self.base)).json(&body).send().await.unwrap().status().as_u16()
    }
    /// The numbers of the releases this viewer sees of a listing, newest first.
    async fn numbers(&self, listing: &str) -> Vec<i64> {
        let (st, v) = self.get(&format!("/api/listings/{listing}/releases")).await;
        assert_eq!(st, 200, "{v}");
        v["releases"].as_array().unwrap().iter().map(|r| r["number"].as_i64().unwrap()).collect()
    }
}

fn answers(violence: &str) -> Value {
    json!({"violence": violence, "scary": "none", "crude_humour": false, "user_chat": false, "user_content": false, "scripts": false})
}

/// A 32-digit hash: a snapshot or a structure version.
fn h32(n: u8) -> String {
    format!("{n:02x}").repeat(16)
}

/// A 64-digit hash: a pack.
fn h64(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

async fn workspace(p: &P, name: &str) -> String {
    let (st, v) = p.post("/api/workspaces", json!({"name": name})).await;
    assert_eq!(st, 200, "{v}");
    v["urn"].as_str().unwrap().to_string()
}

async fn listing(p: &P, ws: &str, kind: &str, title: &str, violence: &str) -> String {
    let (st, v) = p.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": kind, "title": title, "visibility": "public", "answers": answers(violence)})).await;
    assert_eq!(st, 200, "{v}");
    v["urn"].as_str().unwrap().to_string()
}

async fn draft(p: &P, listing: &str, body: Value) -> Value {
    let (st, v) = p.post(&format!("/api/listings/{listing}/releases"), body).await;
    assert_eq!(st, 200, "{v}");
    v
}

/// An approved pack uploaded by `owner`.
fn approve_pack(db: &PathBuf, hash: &str, owner: &str) {
    let c = Connection::open(db).unwrap();
    c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    c.execute("INSERT INTO packs (blake3, id, version, owner, state, size, created) SELECT ?1, 'test', '1', id, 'approved', 1, 0 FROM accounts WHERE name = ?2", params![hash, owner]).unwrap();
}

#[tokio::test]
async fn releases_are_numbered_and_never_change_once_submitted() {
    let db = db_file("numbering");
    let (_d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let out = P::anon(&base);
    let ws = workspace(&ann, "Studio").await;
    let world = listing(&ann, &ws, "world", "Island", "none").await;

    let one = draft(&ann, &world, json!({"content": h32(1)})).await;
    assert_eq!((one["number"].as_i64(), one["state"].as_str()), (Some(1), Some("draft")));
    let one_urn = one["urn"].as_str().unwrap().to_string();
    // a draft changes
    let (st, v) = ann.post(&format!("/api/releases/{one_urn}"), json!({"content": h32(2)})).await;
    assert_eq!((st, v["content"].as_str()), (200, Some(h32(2).as_str())));
    let two = draft(&ann, &world, json!({"content": h32(3)})).await;
    assert_eq!(two["number"], 2);

    // submitted with the setting off: live at once
    let (st, v) = ann.post(&format!("/api/releases/{one_urn}/submit"), json!({})).await;
    assert_eq!((st, v["state"].as_str()), (200, Some("live")));
    // and then it never changes, through the API or underneath it
    assert_eq!(ann.post(&format!("/api/releases/{one_urn}"), json!({"content": h32(9)})).await.0, 409);
    assert_eq!(ann.post(&format!("/api/releases/{one_urn}/submit"), json!({})).await.0, 409);
    let c = Connection::open(&db).unwrap();
    c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let id: i64 = c.query_row("SELECT key FROM urns WHERE urn = ?1", params![one_urn], |r| r.get::<_, String>(0)).unwrap().parse().unwrap();
    assert!(c.execute("UPDATE releases SET content = ?1 WHERE id = ?2", params![h32(9), id]).is_err());
    assert!(c.execute("UPDATE releases SET rating = '18_plus' WHERE id = ?1", params![id]).is_err());

    // a withdrawn number is never given again
    let two_urn = two["urn"].as_str().unwrap();
    assert_eq!(ann.post(&format!("/api/releases/{two_urn}/withdraw"), json!({})).await.1["state"], "withdrawn");
    assert_eq!(ann.post(&format!("/api/releases/{two_urn}/withdraw"), json!({})).await.0, 409);
    assert_eq!(draft(&ann, &world, json!({"content": h32(4)})).await["number"], 3);

    // the members see every one; everyone else the live one
    assert_eq!(ann.numbers(&world).await, vec![3, 2, 1]);
    assert_eq!(out.numbers(&world).await, vec![1]);
    assert_eq!(out.get(&format!("/api/releases/{two_urn}")).await.0, 404);
    let (st, card) = out.get(&format!("/urn/{one_urn}")).await;
    assert_eq!((st, card["number"].as_i64()), (200, Some(1)));

    // content is checked against the listing's kind
    assert_eq!(ann.post(&format!("/api/listings/{world}/releases"), json!({"content": "nope"})).await.0, 400);
    assert_eq!(ann.post(&format!("/api/listings/{world}/releases"), json!({"content": h64(1)})).await.0, 400);
    let pack = listing(&ann, &ws, "pack", "Bricks", "none").await;
    assert_eq!(ann.post(&format!("/api/listings/{pack}/releases"), json!({"content": h64(7)})).await.0, 400, "not approved");
    assert_eq!(ann.post(&format!("/api/listings/{pack}/releases"), json!({"content": h64(7), "packs": [h64(8)]})).await.0, 400, "only worlds name packs");
    // a structure release is a version of one of the workspace's structures
    let (st, v) = ann.post("/api/structures", json!({"name": "House", "version": h32(5), "workspace": ws})).await;
    assert_eq!(st, 200, "{v}");
    let house = listing(&ann, &ws, "structure", "House", "none").await;
    draft(&ann, &house, json!({"content": h32(5)})).await;
    assert_eq!(ann.post(&format!("/api/listings/{house}/releases"), json!({"content": h32(6)})).await.0, 400);
    let _ = std::fs::remove_file(&db);
}

#[tokio::test]
async fn a_world_is_rated_at_least_as_its_packs() {
    let db = db_file("floor");
    let (_d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let out = P::anon(&base);
    let ws = workspace(&ann, "Studio").await;

    // a pack rated 16+ for realistic violence, released
    let pack_hash = h64(3);
    approve_pack(&db, &pack_hash, "Ann");
    // someone else's approved pack isn't this workspace's to release
    P::new(&base, "Eve").await;
    approve_pack(&db, &h64(5), "Eve");
    let pack = listing(&ann, &ws, "pack", "Swords", "realistic").await;
    assert_eq!(ann.post(&format!("/api/listings/{pack}/releases"), json!({"content": h64(5)})).await.0, 400);
    let p = draft(&ann, &pack, json!({"content": pack_hash})).await;
    let (_, p) = ann.post(&format!("/api/releases/{}/submit", p["urn"].as_str().unwrap()), json!({})).await;
    assert_eq!((p["state"].as_str(), p["rating"].as_str()), (Some("live"), Some("16_plus")));

    // a world everyone may see, until it uses that pack
    let world = listing(&ann, &ws, "world", "Arena", "none").await;
    let plain = draft(&ann, &world, json!({"content": h32(1)})).await;
    assert_eq!(plain["rating"], "everyone");
    let w = draft(&ann, &world, json!({"content": h32(2), "packs": [pack_hash, h64(4)]})).await;
    assert_eq!(w["rating"], "16_plus", "a pack with no live release adds nothing; this one adds 16+");
    assert!(w["descriptors"].as_array().unwrap().contains(&json!("violence")));
    let w_urn = w["urn"].as_str().unwrap().to_string();
    assert_eq!(ann.post(&format!("/api/releases/{w_urn}/submit"), json!({})).await.1["rating"], "16_plus");
    // signed out sees everyone only: the release is hidden though its listing isn't
    assert_eq!(out.get(&format!("/api/listings/{world}")).await.0, 200);
    assert_eq!(out.get(&format!("/api/releases/{w_urn}")).await.0, 404);
    assert!(out.numbers(&world).await.is_empty());

    // rated as released: a later change to the listing's answers leaves it alone
    let (st, v) = ann.post(&format!("/api/listings/{world}"), json!({"answers": answers("graphic")})).await;
    assert_eq!((st, v["rating"].as_str()), (200, Some("18_plus")));
    assert_eq!(ann.get(&format!("/api/releases/{w_urn}")).await.1["rating"], "16_plus");
    let _ = std::fs::remove_file(&db);
}

#[tokio::test]
async fn with_the_hold_setting_on_releases_wait_for_a_moderator() {
    let db = db_file("hold");
    let (d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let ada = P::new(&base, "Ada").await;
    d.add_site_admin("Ada").unwrap();
    let out = P::anon(&base);
    assert_eq!(ada.put("/api/admin/settings", json!({"key": "hold_releases", "value": true})).await, 200);

    let ws = workspace(&ann, "Studio").await;
    let world = listing(&ann, &ws, "world", "Island", "none").await;
    let r = draft(&ann, &world, json!({"content": h32(1)})).await;
    let urn = r["urn"].as_str().unwrap().to_string();
    let (_, v) = ann.post(&format!("/api/releases/{urn}/submit"), json!({})).await;
    assert_eq!(v["state"], "in_review");
    assert!(out.numbers(&world).await.is_empty());

    // the queue is the moderators'
    assert_eq!(ann.get("/api/admin/releases").await.0, 403);
    assert_eq!(ann.post("/api/admin/releases/review", json!({"release": urn, "live": true, "reason": "looks fine"})).await.0, 403);
    let (st, q) = ada.get("/api/admin/releases").await;
    assert_eq!(st, 200);
    assert_eq!(q["releases"][0]["urn"], urn.as_str());

    let (_, v) = ada.post("/api/admin/releases/review", json!({"release": urn, "live": true, "reason": "looks fine"})).await;
    assert_eq!(v["state"], "live");
    assert_eq!(out.numbers(&world).await, vec![1]);
    // a moderator may hold a live one; it is gone from view, not deleted
    let (_, v) = ada.post("/api/admin/releases/review", json!({"release": urn, "live": false, "reason": "needs a look"})).await;
    assert_eq!(v["state"], "held");
    assert!(out.numbers(&world).await.is_empty());
    assert_eq!(ada.get("/api/admin/releases?state=held").await.1["releases"][0]["urn"], urn.as_str());
    // a draft isn't the moderators' to decide
    let d2 = draft(&ann, &world, json!({"content": h32(2)})).await;
    assert_eq!(ada.post("/api/admin/releases/review", json!({"release": d2["urn"], "live": true, "reason": "looks fine"})).await.0, 409);

    let c = Connection::open(&db).unwrap();
    let n: i64 = c.query_row("SELECT COUNT(*) FROM audit_log WHERE action LIKE 'release.%'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 5, "create, submit, live, held, create");
    let _ = std::fs::remove_file(&db);
}

#[tokio::test]
async fn only_a_content_manager_releases() {
    let db = db_file("roles");
    let (_d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let dee = P::new(&base, "Dee").await;
    let ws = workspace(&ann, "Studio").await;
    assert_eq!(ann.post(&format!("/api/workspaces/{ws}/members"), json!({"name": "Bob", "roles": ["builder", "admin"]})).await.0, 200);
    let world = listing(&ann, &ws, "world", "Island", "none").await;
    let r = draft(&ann, &world, json!({"content": h32(1)})).await;
    let urn = r["urn"].as_str().unwrap();

    // a builder and admin: sees the draft, releases nothing
    assert_eq!(bob.numbers(&world).await, vec![1]);
    assert_eq!(bob.post(&format!("/api/listings/{world}/releases"), json!({"content": h32(2)})).await.0, 403);
    assert_eq!(bob.post(&format!("/api/releases/{urn}"), json!({"content": h32(2)})).await.0, 403);
    assert_eq!(bob.post(&format!("/api/releases/{urn}/submit"), json!({})).await.0, 403);
    assert_eq!(bob.post(&format!("/api/releases/{urn}/withdraw"), json!({})).await.0, 403);
    // a stranger: nothing is there
    assert_eq!(dee.get(&format!("/api/releases/{urn}")).await.0, 404);
    assert_eq!(dee.post(&format!("/api/releases/{urn}/submit"), json!({})).await.0, 404);
    assert_eq!(dee.post(&format!("/api/listings/{world}/releases"), json!({"content": h32(2)})).await.0, 404);
    // given the content manager role, the same person releases alone
    assert_eq!(ann.post(&format!("/api/workspaces/{ws}/members"), json!({"name": "Bob", "roles": ["builder", "content_manager"]})).await.0, 200);
    assert_eq!(bob.post(&format!("/api/releases/{urn}/submit"), json!({})).await.1["state"], "live");
    let _ = std::fs::remove_file(&db);
}
