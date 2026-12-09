//! Entitlements as plumbing (ADR 0013, C1): free by default, granted and revoked by site admins on
//! the record, scoped to one resource or not, held through a workspace, and counted for sessions.

use std::path::PathBuf;

use reqwest::Client;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A fresh database file, so a test can read a URN the API doesn't show (the listed world's).
fn fresh_db(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("vox-entitlements-{tag}-{}-{stamp}.db", std::process::id()))
}

fn config(db: PathBuf) -> Config {
    Config {
        db,
        key: auth::key_from_seed([7; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![
            WorldInfo { id: "void".into(), name: "The Void".into(), url: ":7780".into(), about: String::new() },
            WorldInfo { id: "yard".into(), name: "The Yard".into(), url: ":7781".into(), about: String::new() },
        ],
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

async fn serve(db: PathBuf) -> (Directory, String) {
    let d = Directory::open(config(db)).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base)
}

fn world_urn(db: &PathBuf, id: &str) -> String {
    Connection::open(db).unwrap().query_row("SELECT urn FROM urns WHERE kind = 'world' AND key = ?1", params![id], |r| r.get(0)).unwrap()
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
    async fn get(&self, path: &str) -> (u16, Value) {
        let r = self.c.get(format!("{}{path}", self.base)).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.c.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn put(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.c.put(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    /// Does this account hold `grant` (on `scope`)?
    async fn holds(&self, grant: &str, scope: Option<&str>) -> bool {
        let path = match scope {
            Some(s) => format!("/api/me/entitlements?grant={grant}&scope={s}"),
            None => format!("/api/me/entitlements?grant={grant}"),
        };
        let (st, v) = self.get(&path).await;
        assert_eq!(st, 200, "{v}");
        v["holds"].as_bool().unwrap()
    }
    async fn give(&self, body: Value) -> (u16, Value) {
        self.post("/api/admin/entitlements", body).await
    }
}

#[tokio::test]
async fn everything_is_free_by_default() {
    let (_d, base) = serve(fresh_db("free")).await;
    let bob = P::new(&base, "Bob").await;
    let (st, v) = bob.get("/api/me/entitlements").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v, json!({ "free": true, "sessions": 1, "grants": [] }));
    assert!(bob.holds("world.launch", None).await);
    assert!(bob.holds("world.join", Some("urn:vox:world:00000000000000000000000000")).await);
    // forking and extra sessions aren't free
    assert!(!bob.holds("world.fork", None).await);
    assert_eq!(bob.get("/api/me/entitlements?grant=world.steal").await.0, 400);
    assert_eq!(Client::new().get(format!("{base}/api/me/entitlements")).send().await.unwrap().status().as_u16(), 401);
}

#[tokio::test]
async fn site_admins_grant_and_revoke_on_the_record() {
    let db = fresh_db("grant");
    let (d, base) = serve(db.clone()).await;
    let ada = P::new(&base, "Ada").await;
    let bob = P::new(&base, "Bob").await;
    d.add_site_admin("Ada").unwrap();
    let void = world_urn(&db, "void");
    let yard = world_urn(&db, "yard");

    // content stops being free: nobody holds anything
    assert_eq!(ada.put("/api/admin/settings", json!({"key": "free_content", "value": false})).await.0, 200);
    assert!(!bob.holds("world.launch", Some(&void)).await);
    assert_eq!(bob.get("/api/me/entitlements").await.1["sessions"], 0);

    // only a site admin grants
    assert_eq!(bob.give(json!({"holder": "Bob", "grant": "world.launch"})).await.0, 403);
    // what is refused
    let soon = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 3600;
    for (body, code) in [
        (json!({"holder": "Bob", "grant": "world.steal"}), 400),
        (json!({"holder": "Nobody", "grant": "world.launch"}), 404),
        (json!({"holder": "Bob", "grant": "world.launch", "ends": 1}), 400),
        (json!({"holder": "Bob", "grant": "world.launch", "scope": "urn:vox:world:00000000000000000000000000"}), 400),
        (json!({"holder": "Bob", "grant": "sessions.concurrent"}), 400),
        (json!({"holder": "Bob", "grant": "sessions.concurrent", "scope": "0"}), 400),
        (json!({"holder": "Bob", "grant": "sessions.concurrent", "scope": "101"}), 400),
    ] {
        assert_eq!(ada.give(body.clone()).await.0, code, "{body}");
    }
    // a person's URN isn't something to launch
    let bob_urn = ada.get("/api/admin/entitlements?holder=Bob").await.1["holder"].as_str().unwrap().to_string();
    assert_eq!(ada.give(json!({"holder": "Bob", "grant": "world.launch", "scope": bob_urn})).await.0, 400);

    // a scoped grant covers its world only
    let (st, launch) = ada.give(json!({"holder": "Bob", "grant": "world.launch", "scope": void, "ends": soon})).await;
    assert_eq!(st, 200, "{launch}");
    assert_eq!(launch["holder"], bob_urn);
    assert!(bob.holds("world.launch", Some(&void)).await);
    assert!(!bob.holds("world.launch", Some(&yard)).await);
    assert!(!bob.holds("world.launch", None).await);
    // an unscoped one covers everything
    assert_eq!(ada.give(json!({"holder": bob_urn, "grant": "world.join"})).await.0, 200);
    assert!(bob.holds("world.join", Some(&yard)).await);
    // sessions: the most any grant allows
    assert_eq!(ada.give(json!({"holder": "Bob", "grant": "sessions.concurrent", "scope": "3"})).await.0, 200);
    assert_eq!(ada.give(json!({"holder": "Bob", "grant": "sessions.concurrent", "scope": "2"})).await.0, 200);
    let (_, mine) = bob.get("/api/me/entitlements").await;
    assert_eq!(mine["sessions"], 3);
    assert_eq!(mine["grants"].as_array().unwrap().len(), 4);
    assert_eq!(mine["free"], false);

    // the list, for admins and staff only
    assert_eq!(bob.get("/api/admin/entitlements?holder=Bob").await.0, 403);
    let (_, list) = ada.get("/api/admin/entitlements?holder=Bob").await;
    let grants = list["grants"].as_array().unwrap();
    assert_eq!(grants.len(), 4);
    let first = grants.last().unwrap();
    assert_eq!(first["grant"], "world.launch");
    assert_eq!(first["scope"], void);
    assert_eq!(first["source"], "admin");
    assert_eq!(first["ends"], soon);
    assert!(first["entitlement"].as_str().unwrap().starts_with("urn:vox:entitlement:"));

    // revoking ends it at once, once
    let urn = launch["entitlement"].as_str().unwrap();
    assert_eq!(bob.post("/api/admin/entitlements/revoke", json!({"entitlement": urn})).await.0, 403);
    assert_eq!(ada.post("/api/admin/entitlements/revoke", json!({"entitlement": urn})).await, (200, json!({"entitlement": urn, "revoked": true})));
    assert!(!bob.holds("world.launch", Some(&void)).await);
    assert_eq!(ada.post("/api/admin/entitlements/revoke", json!({"entitlement": urn})).await.1["revoked"], false);
    assert_eq!(ada.post("/api/admin/entitlements/revoke", json!({"entitlement": "urn:vox:entitlement:00000000000000000000000000"})).await.0, 404);
    assert_eq!(ada.post("/api/admin/entitlements/revoke", json!({"entitlement": bob_urn})).await.0, 404);
    // a revoked grant stays listed, stamped
    let (_, list) = ada.get("/api/admin/entitlements?holder=Bob").await;
    assert!(list["grants"].as_array().unwrap().last().unwrap()["revoked"].is_i64());

    // all of it is on the record
    let (_, log) = ada.get("/api/admin/audit").await;
    let actions: Vec<&str> = log["entries"].as_array().unwrap().iter().map(|e| e["action"].as_str().unwrap()).collect();
    assert_eq!(actions.iter().filter(|a| **a == "entitlement.grant").count(), 4);
    assert_eq!(actions.iter().filter(|a| **a == "entitlement.revoke").count(), 1);
}

#[tokio::test]
async fn a_workspaces_grants_hold_for_its_members() {
    let db = fresh_db("workspace");
    let (d, base) = serve(db.clone()).await;
    let ada = P::new(&base, "Ada").await;
    let bob = P::new(&base, "Bob").await;
    let cat = P::new(&base, "Cat").await;
    d.add_site_admin("Ada").unwrap();
    assert_eq!(ada.put("/api/admin/settings", json!({"key": "free_content", "value": false})).await.0, 200);
    let (st, ws) = ada.post("/api/workspaces", json!({"name": "Studio"})).await;
    assert_eq!(st, 200, "{ws}");
    let ws = ws["urn"].as_str().unwrap().to_string();
    assert_eq!(ada.post(&format!("/api/workspaces/{ws}/members"), json!({"name": "Bob", "roles": []})).await.0, 200);
    assert_eq!(ada.give(json!({"holder": ws, "grant": "world.join"})).await.0, 200);

    assert!(bob.holds("world.join", None).await);
    assert!(!cat.holds("world.join", None).await);
    // leaving the workspace leaves its grants behind
    assert_eq!(ada.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Bob"})).await.0, 200);
    assert!(!bob.holds("world.join", None).await);
}
