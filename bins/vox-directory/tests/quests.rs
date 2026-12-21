//! Quest progress: the world-secret routes, compare-and-set writes and their caps.

use std::path::PathBuf;

use reqwest::Client;
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

const SECRET: &str = "world-secret";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve() -> String {
    let w = |id: &str, name: &str, port: u16| WorldInfo { id: id.into(), name: name.into(), url: format!("/w/{port}/ws"), about: String::new() };
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([7; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![w("void", "The Void", 7780), w("yard", "The Yard", 7781)],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: Some(SECRET.into()),
        report_every: 0,
        instance_host: None,
        atlases: vec![],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    base
}

/// Signs `name` up and returns its account id.
async fn account(base: &str, name: &str) -> u64 {
    let c = Client::builder().cookie_store(true).build().unwrap();
    let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    c.put(format!("{base}/api/character")).json(&json!({"model": "models/blue.glb", "wear": []})).send().await.unwrap();
    let t: Value = c.post(format!("{base}/api/token")).json(&json!({})).send().await.unwrap().json().await.unwrap();
    auth::peek(t["token"].as_str().unwrap()).unwrap().account
}

async fn put(base: &str, body: Value) -> (u16, Value) {
    let r = Client::new().put(format!("{base}/api/world/quests")).bearer_auth(SECRET).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn rows(base: &str, account: u64) -> (u16, Value) {
    let r = Client::new().get(format!("{base}/api/world/quests?account={account}")).bearer_auth(SECRET).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn quests_create_read_and_update() {
    let base = serve().await;
    let a = account(&base, "Quinn").await;
    let (s, v) = rows(&base, a).await;
    assert_eq!((s, v["rows"].as_array().unwrap().len()), (200, 0));

    let (s, v) = put(&base, json!({"account": a, "quest": "lost_hat", "state": {"step": 1}, "expect": 0})).await;
    assert_eq!((s, v["version"].as_i64()), (200, Some(1)));
    let (s, v) = put(&base, json!({"account": a, "quest": "lost_hat", "state": {"step": 2}, "expect": 1})).await;
    assert_eq!((s, v["version"].as_i64()), (200, Some(2)));
    // the whole-book row's name is allowed too
    let (s, _) = put(&base, json!({"account": a, "quest": "_book", "state": {}, "expect": 0})).await;
    assert_eq!(s, 200);

    let (s, v) = rows(&base, a).await;
    assert_eq!(s, 200);
    let list = v["rows"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    let hat = list.iter().find(|r| r["quest"] == "lost_hat").unwrap();
    assert_eq!(hat["state"], json!({"step": 2}));
    assert_eq!(hat["version"], 2);

    // another account's rows are its own
    let b = account(&base, "Robin").await;
    assert_eq!(rows(&base, b).await.1["rows"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn quests_wrong_version_is_a_409_with_the_current_row() {
    let base = serve().await;
    let a = account(&base, "Quinn").await;
    put(&base, json!({"account": a, "quest": "q", "state": {"n": 1}, "expect": 0})).await;
    // a second "first write" and a stale version both lose
    let (s, v) = put(&base, json!({"account": a, "quest": "q", "state": {"n": 9}, "expect": 0})).await;
    assert_eq!(s, 409);
    assert_eq!((v["state"].clone(), v["version"].as_i64()), (json!({"n": 1}), Some(1)));
    let (s, v) = put(&base, json!({"account": a, "quest": "q", "state": {"n": 9}, "expect": 5})).await;
    assert_eq!((s, v["version"].as_i64()), (409, Some(1)));
    // a write to a row that isn't there, expecting one
    let (s, v) = put(&base, json!({"account": a, "quest": "other", "state": {}, "expect": 1})).await;
    assert_eq!((s, v["version"].as_i64()), (409, Some(0)));
    // nothing changed
    let v = rows(&base, a).await.1;
    assert_eq!(v["rows"][0]["state"], json!({"n": 1}));
    assert_eq!(v["rows"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn quests_caps_and_bad_input() {
    let base = serve().await;
    let a = account(&base, "Quinn").await;
    // state: too long, and not an object
    let big = "x".repeat(2100);
    let (s, _) = put(&base, json!({"account": a, "quest": "q", "state": {"t": big}, "expect": 0})).await;
    assert_eq!(s, 400);
    let (s, _) = put(&base, json!({"account": a, "quest": "q", "state": [1], "expect": 0})).await;
    assert_eq!(s, 400);
    // a state just under the cap is fine
    let ok = "x".repeat(2000);
    let (s, _) = put(&base, json!({"account": a, "quest": "q", "state": {"t": ok}, "expect": 0})).await;
    assert_eq!(s, 200);
    // names
    let long = "a".repeat(200);
    for bad in ["", "Upper", "has space", "dash-ed", long.as_str()] {
        let (s, _) = put(&base, json!({"account": a, "quest": bad, "state": {}, "expect": 0})).await;
        assert_eq!(s, 400, "{bad:?}");
    }
    // the row count: a full book (every quest it can hold, and `_book`) fits, the next row is
    // refused, and an update still works. One row is taken already.
    let most = vox_core::quest::MAX_QUESTS + 1;
    for i in 0..most - 1 {
        let (s, _) = put(&base, json!({"account": a, "quest": format!("q{i}"), "state": {}, "expect": 0})).await;
        assert_eq!(s, 200, "row {i}");
    }
    let (s, _) = put(&base, json!({"account": a, "quest": "one_too_many", "state": {}, "expect": 0})).await;
    assert_eq!(s, 400);
    let (s, _) = put(&base, json!({"account": a, "quest": "q0", "state": {"n": 1}, "expect": 1})).await;
    assert_eq!(s, 200);
    // a read gives every row
    assert_eq!(rows(&base, a).await.1["rows"].as_array().unwrap().len(), most);
}

#[tokio::test]
async fn quests_unknown_account() {
    let base = serve().await;
    let (s, _) = rows(&base, 9999).await;
    assert_eq!(s, 404);
    let (s, _) = put(&base, json!({"account": 9999, "quest": "q", "state": {}, "expect": 0})).await;
    assert_eq!(s, 404);
}

#[tokio::test]
async fn quests_need_the_world_secret() {
    let base = serve().await;
    let a = account(&base, "Quinn").await;
    let body = json!({"account": a, "quest": "q", "state": {}, "expect": 0});
    let c = Client::new();
    // no secret, and a wrong one
    let r = c.put(format!("{base}/api/world/quests")).json(&body).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    let r = c.put(format!("{base}/api/world/quests")).bearer_auth("nope").json(&body).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    let r = c.get(format!("{base}/api/world/quests?account={a}")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // a signed-in player's cookie is not the secret
    let p = Client::builder().cookie_store(true).build().unwrap();
    p.post(format!("{base}/api/signup")).json(&json!({"name": "Sam", "password": "long enough"})).send().await.unwrap();
    let r = p.put(format!("{base}/api/world/quests")).json(&body).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // and the refused write left nothing behind
    assert_eq!(rows(&base, a).await.1["rows"].as_array().unwrap().len(), 0);
}
