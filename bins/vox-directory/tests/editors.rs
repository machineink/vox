//! World editors over real HTTP: the owner shares and unshares, others are refused, the list is
//! capped, and a world server asks (with the world secret) who may make advanced edits. Worlds
//! belong to workspaces (ADR 0012, B9.3): a team's builders edit, its admins share, its owners
//! move the world and issue its currency; the old owners and editors are folded in once.

use std::path::PathBuf;

use reqwest::Client;
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

const SECRET: &str = "world-secret";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve() -> (Directory, String) {
    serve_with(false).await
}

/// `behind_proxy`: sign-ups are counted per `cf-connecting-ip`, so a test can make many accounts.
async fn serve_with(behind_proxy: bool) -> (Directory, String) {
    serve_at(":memory:".into(), behind_proxy).await
}

async fn serve_at(db: PathBuf, behind_proxy: bool) -> (Directory, String) {
    let cfg = Config {
        db,
        key: auth::key_from_seed([5; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![WorldInfo { id: "yard".into(), name: "The Yard".into(), url: "/w/7781/ws".into(), about: String::new() }],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy,
        social: Default::default(),
        world_secret: Some(SECRET.into()),
        report_every: 0,
        instance_host: None,
        atlases: vec![("earth".into(), [3, 2])],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base)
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
}

/// The world server's question: may `account` make advanced edits in `world`?
async fn ask(base: &str, world: &str, account: Option<u64>) -> (u16, Value) {
    let mut url = format!("{base}/api/world/{world}/editor");
    if let Some(a) = account {
        url += &format!("?account={a}");
    }
    let r = Client::new().get(url).bearer_auth(SECRET).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

fn change(world: &str, name: &str, grant: bool) -> Value {
    json!({ "world": world, "name": name, "grant": grant })
}

#[tokio::test]
async fn editors_owner_grants_and_revokes() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    d.own_world("yard", "Ann").unwrap();

    let (st, v) = ann.post("/api/worlds/editors", change("yard", "Bob", true)).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["editors"], json!(["Bob"]));
    // granting again is harmless
    let (st, v) = ann.post("/api/worlds/editors", change("yard", "bob", true)).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["editors"], json!(["Bob"]));

    let (st, v) = ann.get("/api/worlds/editors?world=yard").await;
    assert_eq!((st, &v["editors"]), (200, &json!(["Bob"])));
    // an editor sees the list too
    assert_eq!(bob.get("/api/worlds/editors?world=yard").await.0, 200);

    let (st, v) = ann.post("/api/worlds/editors", change("yard", "Bob", false)).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["editors"], json!([]));
    // revoked: no longer sees the list, and no longer may edit
    assert_eq!(bob.get("/api/worlds/editors?world=yard").await.0, 403);
    assert_eq!(ask(&base, "yard", Some(bob.id)).await.1["editor"], false);
}

#[tokio::test]
async fn editors_non_owner_is_refused() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let cat = P::new(&base, "Cat").await;
    d.own_world("yard", "Ann").unwrap();
    ann.post("/api/worlds/editors", change("yard", "Bob", true)).await;

    // an editor can't add editors, nor can anyone else
    assert_eq!(bob.post("/api/worlds/editors", change("yard", "Cat", true)).await.0, 403);
    assert_eq!(cat.post("/api/worlds/editors", change("yard", "Cat", true)).await.0, 403);
    // strangers don't see who edits
    assert_eq!(cat.get("/api/worlds/editors?world=yard").await.0, 403);
    // the owner can't add themself: they already may edit
    assert_eq!(ann.post("/api/worlds/editors", change("yard", "Ann", true)).await.0, 400);
    // signed out: nothing
    let anon = Client::new();
    let r = anon.post(format!("{base}/api/worlds/editors")).json(&change("yard", "Cat", true)).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // unknown names and worlds
    assert_eq!(ann.post("/api/worlds/editors", change("yard", "Nobody", true)).await.0, 404);
    assert_eq!(ann.post("/api/worlds/editors", change("nowhere", "Bob", true)).await.0, 400);
    // a form (not JSON) is refused like the other writes
    let r = ann.c.post(format!("{base}/api/worlds/editors")).body("world=yard&name=Cat&grant=true").send().await.unwrap();
    assert!(r.status().is_client_error());
}

#[tokio::test]
async fn editors_cap_is_thirty_two() {
    let (d, base) = serve_with(true).await;
    let ann = P::new(&base, "Ann").await;
    d.own_world("yard", "Ann").unwrap();
    // 33 accounts to name (the 33rd is the one refused); each signs up from its own address,
    // since sign-ups are limited per visitor
    for i in 0..33 {
        let r = Client::new()
            .post(format!("{base}/api/signup"))
            .header("cf-connecting-ip", format!("10.0.0.{i}"))
            .json(&json!({"name": format!("Ed{i}"), "password": "long enough"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
    }
    for i in 0..32 {
        let (st, v) = ann.post("/api/worlds/editors", change("yard", &format!("Ed{i}"), true)).await;
        assert_eq!(st, 200, "{v}");
    }
    // re-granting someone already listed doesn't count against the cap
    assert_eq!(ann.post("/api/worlds/editors", change("yard", "Ed0", true)).await.0, 200);
    // the 33rd is refused
    let (st, v) = ann.post("/api/worlds/editors", change("yard", "Ed32", true)).await;
    assert_eq!(st, 400, "{v}");
}

#[tokio::test]
async fn editors_world_secret_check() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let cat = P::new(&base, "Cat").await;
    d.own_world("yard", "Ann").unwrap();
    ann.post("/api/worlds/editors", change("yard", "Bob", true)).await;

    assert_eq!(ask(&base, "yard", Some(ann.id)).await.1["editor"], true);
    assert_eq!(ask(&base, "yard", Some(bob.id)).await.1["editor"], true);
    assert_eq!(ask(&base, "yard", Some(cat.id)).await.1["editor"], false);
    // a guest may edit nothing
    assert_eq!(ask(&base, "yard", None).await.1["editor"], false);
    // unknown world: 404
    assert_eq!(ask(&base, "nowhere", Some(ann.id)).await.0, 404);

    // refused without the world secret, with a wrong one, or with a player's cookie
    let url = format!("{base}/api/world/yard/editor?account={}", ann.id);
    assert_eq!(Client::new().get(&url).send().await.unwrap().status().as_u16(), 401);
    assert_eq!(Client::new().get(&url).bearer_auth("wrong").send().await.unwrap().status().as_u16(), 401);
    assert_eq!(ann.c.get(&url).send().await.unwrap().status().as_u16(), 401);
}

async fn rules(base: &str, world: &str) -> Value {
    Client::new().get(format!("{base}/api/world/{world}/rules")).bearer_auth(SECRET).send().await.unwrap().json().await.unwrap()
}

#[tokio::test]
async fn editors_rules_include_owner_and_editors() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    // no owner yet: the rules say so
    assert!(rules(&base, "yard").await["owner"].is_null());
    d.own_world("yard", "Ann").unwrap();
    let r = rules(&base, "yard").await;
    assert_eq!((r["owner"].as_u64(), &r["editors"]), (Some(ann.id), &json!([])));

    ann.post("/api/worlds/editors", change("yard", "Bob", true)).await;
    let r = rules(&base, "yard").await;
    assert_eq!((r["owner"].as_u64(), &r["editors"]), (Some(ann.id), &json!([bob.id])));
}

/// A team's workspace: `ann` makes it and adds members with roles; returns its URN.
async fn team(ann: &P, members: &[(&str, &[&str])]) -> String {
    let (st, v) = ann.post("/api/workspaces", json!({"name": "The Crew"})).await;
    assert_eq!(st, 200, "{v}");
    let ws = v["urn"].as_str().unwrap().to_string();
    for (name, roles) in members {
        let (st, v) = ann.post(&format!("/api/workspaces/{ws}/members"), json!({"name": name, "roles": roles})).await;
        assert_eq!(st, 200, "{v}");
    }
    ws
}

#[tokio::test]
async fn a_teams_builders_edit_its_admins_share_and_its_owners_move() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let cat = P::new(&base, "Cat").await;
    let dan = P::new(&base, "Dan").await;
    d.own_world("yard", "Ann").unwrap();
    let ws = team(&ann, &[("Bob", &["builder"]), ("Cat", &["admin"])]).await;
    let mv = |to: &str| json!({"world": "yard", "workspace": to});

    // only an owner of the world's workspace moves it, and only to a workspace they own
    assert_eq!(bob.post("/api/worlds/workspace", mv(&ws)).await.0, 403);
    let (_, bobs) = bob.post("/api/workspaces", json!({"name": "Bob's lot"})).await;
    assert_eq!(ann.post("/api/worlds/workspace", mv(bobs["urn"].as_str().unwrap())).await.0, 404);
    assert_eq!(ask(&base, "yard", Some(bob.id)).await.1["editor"], false, "not yet the team's");
    let (st, v) = ann.post("/api/worlds/workspace", mv(&ws)).await;
    assert_eq!(st, 200, "{v}");

    // the builder edits; the admin (no builder role) doesn't, but shares; a share edits
    assert_eq!(ask(&base, "yard", Some(bob.id)).await.1["editor"], true);
    assert_eq!(ask(&base, "yard", Some(cat.id)).await.1["editor"], false);
    assert_eq!(bob.post("/api/worlds/editors", change("yard", "Dan", true)).await.0, 403, "a builder doesn't share");
    let (st, v) = cat.post("/api/worlds/editors", change("yard", "Dan", true)).await;
    assert_eq!((st, &v["editors"]), (200, &json!(["Dan"])), "{v}");
    assert_eq!(ask(&base, "yard", Some(dan.id)).await.1["editor"], true);
    assert_eq!(cat.post("/api/worlds/editors", change("yard", "Bob", true)).await.0, 400, "Bob edits through the workspace");
    // the list: members see the workspace, a share holder only the names
    let (st, v) = bob.get("/api/worlds/editors?world=yard").await;
    assert_eq!((st, v["workspace"].as_str()), (200, Some(ws.as_str())));
    let (st, v) = dan.get("/api/worlds/editors?world=yard").await;
    assert_eq!((st, &v["workspace"]), (200, &Value::Null));
    // the admin can't move it, and only an owner issues its currency
    assert_eq!(cat.post("/api/worlds/workspace", mv(&ws)).await.0, 403);
    let coin = json!({"world": "yard", "code": "YRD", "name": "Yard bits", "supply": 1000});
    assert_eq!(bob.post("/api/feats/currency", coin.clone()).await.0, 403);
    d.grant("Ann", 1000, "test").unwrap();
    let (st, v) = ann.post("/api/feats/currency", coin).await;
    assert_eq!(st, 200, "{v}");
    // the world is listed as Ann's (she owns its workspace), not Bob's
    let owned = |v: &Value| v["owned_worlds"].as_array().map(|a| a.iter().any(|w| w["world"] == "yard"));
    assert_eq!(owned(&ann.get("/api/feats").await.1), Some(true));
    assert_eq!(owned(&bob.get("/api/feats").await.1), Some(false));

    // the rules: no single owner, the editors are everyone who may edit
    let r = rules(&base, "yard").await;
    let mut want = vec![ann.id, bob.id, dan.id];
    want.sort_unstable();
    assert_eq!((&r["owner"], &r["editors"]), (&Value::Null, &json!(want)));
    // a builder removed from the workspace stops editing at once
    assert_eq!(ann.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Bob"})).await.0, 200);
    assert_eq!(ask(&base, "yard", Some(bob.id)).await.1["editor"], false);
}

#[tokio::test]
async fn the_old_owners_and_editors_are_folded_in_once() {
    let dir = std::env::temp_dir().join(format!("vox-directory-editors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("directory.db");
    let (ann_id, bob_id, cat_id) = {
        let (_d, base) = serve_at(path.clone(), false).await;
        (P::new(&base, "Ann").await.id, P::new(&base, "Bob").await.id, P::new(&base, "Cat").await.id)
    };
    // as a directory from before workspaces had it: Ann owns the yard, Bob edits it
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(&format!(
            "DELETE FROM counters WHERE name = 'worlds_in_workspaces'; DELETE FROM world_workspaces; DELETE FROM world_shares;
             INSERT INTO world_owners VALUES ('yard', {ann_id}); INSERT INTO world_editors VALUES ('yard', {bob_id});"
        ))
        .unwrap();
    }
    let (_d, base) = serve_at(path.clone(), false).await;
    assert_eq!(ask(&base, "yard", Some(ann_id)).await.1["editor"], true);
    assert_eq!(ask(&base, "yard", Some(bob_id)).await.1["editor"], true);
    assert_eq!(ask(&base, "yard", Some(cat_id)).await.1["editor"], false);
    let r = rules(&base, "yard").await;
    assert_eq!((r["owner"].as_u64(), &r["editors"]), (Some(ann_id), &json!([bob_id])));
    // once: a share taken away isn't put back by the old table on the next start
    rusqlite::Connection::open(&path).unwrap().execute("DELETE FROM world_shares", []).unwrap();
    let (_d, base) = serve_at(path, false).await;
    assert_eq!(ask(&base, "yard", Some(bob_id)).await.1["editor"], false);
    let _ = std::fs::remove_dir_all(&dir);
}
