//! The content review agent's queue (ADR 0014, C6): the agent's role, its routes, findings
//! checked, moderators deciding with reasons, the cases kept, and the statement of reasons.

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
        key: auth::key_from_seed([6; 32]),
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
    std::env::temp_dir().join(format!("vox-reviews-{tag}-{}-{stamp}.db", std::process::id()))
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
}

fn answers() -> Value {
    json!({"violence": "none", "scary": "none", "crude_humour": false, "user_chat": false, "user_content": false, "scripts": false})
}

fn h32(n: u8) -> String {
    format!("{n:02x}").repeat(16)
}

fn finding(rule: &str, says: &str) -> Value {
    json!({"rule": rule, "says": says, "confidence": 0.8, "evidence": [{"kind": "position", "at": "10,4,-2"}, {"kind": "script", "at": "door.luau:12"}]})
}

#[tokio::test]
async fn the_agent_routes_releases_and_moderators_decide_with_reasons() {
    let db = db_file("routes");
    let (d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let ada = P::new(&base, "Ada").await;
    let rex = P::new(&base, "Rex").await;
    d.add_site_admin("Ada").unwrap();
    assert_eq!(ada.post("/api/admin/roles", json!({"name": "Rex", "role": "review_agent", "grant": true})).await.0, 200);
    assert_eq!(ada.put("/api/admin/settings", json!({"key": "hold_releases", "value": true})).await, 200);

    let (_, ws) = ann.post("/api/workspaces", json!({"name": "Studio"})).await;
    let (_, l) = ann.post(&format!("/api/workspaces/{}/listings", ws["urn"].as_str().unwrap()), json!({"kind": "world", "title": "Island", "visibility": "public", "answers": answers()})).await;
    let listing = l["urn"].as_str().unwrap().to_string();
    let mut urns = Vec::new();
    for n in 1..=3 {
        let (st, r) = ann.post(&format!("/api/listings/{listing}/releases"), json!({"content": h32(n)})).await;
        assert_eq!(st, 200, "{r}");
        let urn = r["urn"].as_str().unwrap().to_string();
        assert_eq!(ann.post(&format!("/api/releases/{urn}/submit"), json!({})).await.1["state"], "in_review");
        urns.push(urn);
    }

    // the queue is the agent's alone: not even a site admin's
    assert_eq!(ann.get("/api/reviews/queue").await.0, 403);
    assert_eq!(ada.get("/api/reviews/queue").await.0, 403);
    assert_eq!(ada.post("/api/reviews", json!({"item": urns[0], "checklist": "v1", "route": "clean"})).await.0, 403);
    let (st, q) = rex.get("/api/reviews/queue").await;
    assert_eq!(st, 200);
    assert_eq!(q["releases"].as_array().unwrap().len(), 3);
    assert_eq!(q["releases"][0]["listing_claims"]["rating"], "everyone");
    assert_eq!(q["releases"][0]["listing_claims"]["answers"], answers());

    // findings are checked
    let file = |item: &str, route: &str, findings: Value| json!({"item": item, "checklist": "everyone-v1", "route": route, "findings": findings});
    for bad in [
        file(&urns[1], "maybe", json!([])),
        file(&urns[1], "failed", json!([])),
        file(&urns[1], "failed", json!([{"rule": "r", "says": "s", "confidence": 1.5}])),
        file(&urns[1], "failed", json!([{"rule": "r", "says": "s", "confidence": 0.5, "evidence": [{"kind": "vibe", "at": "x"}]}])),
        json!({"item": urns[1], "checklist": "has spaces", "route": "clean"}),
    ] {
        assert_eq!(rex.post("/api/reviews", bad.clone()).await.0, 400, "{bad}");
    }

    // clean goes live, failed is held with reasons, flagged waits for a moderator
    let (st, v) = rex.post("/api/reviews", file(&urns[0], "clean", json!([]))).await;
    assert_eq!((st, v["review"]["route"].as_str()), (200, Some("clean")));
    assert_eq!(rex.post("/api/reviews", file(&urns[1], "failed", json!([finding("violence.none", "a character is hurt on screen at the gate")]))).await.0, 200);
    assert_eq!(rex.post("/api/reviews", file(&urns[2], "flagged", json!([finding("chat.unmoderated", "a sign invites players to chat elsewhere")]))).await.0, 200);
    // only what is in review is the agent's
    assert_eq!(rex.post("/api/reviews", file(&urns[0], "clean", json!([]))).await.0, 409);

    let state = |v: &Value| v["state"].as_str().map(String::from);
    assert_eq!(state(&ann.get(&format!("/api/releases/{}", urns[0])).await.1).as_deref(), Some("live"));
    let (_, failed) = ann.get(&format!("/api/releases/{}", urns[1])).await;
    assert_eq!(state(&failed).as_deref(), Some("held"));
    // the content manager reads why
    assert_eq!(failed["review"]["route"], "failed");
    assert_eq!(failed["review"]["findings"][0]["says"], "a character is hurt on screen at the gate");
    // outsiders see neither the held one nor anyone's reasons
    let out = P::anon(&base);
    assert_eq!(out.get(&format!("/api/releases/{}", urns[1])).await.0, 404);
    assert!(out.get(&format!("/api/releases/{}", urns[0])).await.1.get("review").is_none());

    // the moderators' queue shows the flag; a decision needs a reason
    let (_, mq) = ada.get("/api/admin/releases").await;
    assert_eq!(mq["releases"].as_array().unwrap().len(), 1);
    assert_eq!(mq["releases"][0]["review"]["route"], "flagged");
    let st = ada.post("/api/admin/releases/review", json!({"release": urns[2], "live": false})).await.0;
    assert!(st == 400 || st == 422, "{st}");
    assert_eq!(ada.post("/api/admin/releases/review", json!({"release": urns[2], "live": false, "reason": "no"})).await.0, 400);
    let (st, v) = ada.post("/api/admin/releases/review", json!({"release": urns[2], "live": false, "reason": "the sign sends players off the site"})).await;
    assert_eq!((st, v["state"].as_str()), (200, Some("held")));
    let (_, mine) = ann.get(&format!("/api/releases/{}", urns[2])).await;
    assert_eq!(mine["decision"]["reason"], "the sign sends players off the site");
    assert_eq!(mine["decision"]["decision"], "held");

    // the decision is kept with the agent's findings it answered: a case for the checklist
    assert_eq!(ann.get("/api/admin/review-cases").await.0, 403);
    let (st, cases) = ada.get("/api/admin/review-cases").await;
    assert_eq!(st, 200);
    let c = &cases["cases"][0];
    assert_eq!((c["item"].as_str(), c["decision"].as_str()), (Some(urns[2].as_str()), Some("held")));
    assert_eq!(c["agent"]["route"], "flagged");
    assert_eq!(c["agent"]["findings"][0]["rule"], "chat.unmoderated");
    assert!(c.get("moderator").is_none(), "cases name nobody");

    let conn = Connection::open(&db).unwrap();
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM audit_log WHERE action = 'review.file'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3);
    let _ = std::fs::remove_file(&db);
}

#[tokio::test]
async fn a_pack_review_is_kept_and_its_approval_stays_with_moderators() {
    let db = db_file("packs");
    let (d, base) = serve(db.clone()).await;
    let ada = P::new(&base, "Ada").await;
    let rex = P::new(&base, "Rex").await;
    d.add_site_admin("Ada").unwrap();
    assert_eq!(ada.post("/api/admin/roles", json!({"name": "Rex", "role": "review_agent", "grant": true})).await.0, 200);
    let hash = "ab".repeat(32);
    {
        let c = Connection::open(&db).unwrap();
        c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
        c.execute("INSERT INTO packs (blake3, id, version, owner, state, size, created) SELECT ?1, 'bricks', '1', id, 'pending', 1, 0 FROM accounts WHERE name = 'Ada'", params![hash]).unwrap();
    }
    let (_, q) = rex.get("/api/reviews/queue").await;
    let pack = q["packs"][0]["urn"].as_str().unwrap().to_string();
    let (st, _) = rex.post("/api/reviews", json!({"item": pack, "checklist": "packs-v1", "route": "flagged", "findings": [finding("asset.likeness", "a face looks like a real person")]})).await;
    assert_eq!(st, 200);
    let (_, q) = rex.get("/api/reviews/queue").await;
    assert_eq!(q["packs"][0]["review"]["route"], "flagged");
    let state: String = Connection::open(&db).unwrap().query_row("SELECT state FROM packs WHERE blake3 = ?1", params![hash], |r| r.get(0)).unwrap();
    assert_eq!(state, "pending", "approving is the moderators'");
    // something that isn't a release or a pack isn't the agent's
    let (_, ws) = ada.post("/api/workspaces", json!({"name": "Studio"})).await;
    assert_eq!(rex.post("/api/reviews", json!({"item": ws["urn"], "checklist": "v1", "route": "clean"})).await.0, 404);
    let _ = std::fs::remove_file(&db);
}
