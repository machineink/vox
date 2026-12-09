//! A planet is an atlas with a listed tile (`atlas-home-1-1=Home=...`): every other tile of it
//! shares that listed world's owner, editors and currency (ADR 0008). A plain atlas with no
//! listed tile keeps each tile's own rights.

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
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([6; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![
            WorldInfo { id: "atlas-home-1-1".into(), name: "Home".into(), url: "/w/7781/ws".into(), about: String::new() },
            WorldInfo { id: "yard".into(), name: "The Yard".into(), url: "/w/7782/ws".into(), about: String::new() },
        ],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: Some(SECRET.into()),
        report_every: 0,
        instance_host: None,
        atlases: vec![("home".into(), [4, 3]), ("earth".into(), [2, 2])],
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
async fn planet_owner_and_editors_are_on_every_tile() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let cat = P::new(&base, "Cat").await;
    d.own_world("atlas-home-1-1", "Ann").unwrap();

    // the owner of the listed tile owns every tile of the planet
    assert_eq!(ask(&base, "atlas-home-3-0", Some(ann.id)).await.1["editor"], true);
    assert_eq!(ask(&base, "atlas-home-1-1", Some(ann.id)).await.1["editor"], true);
    assert_eq!(ask(&base, "atlas-home-3-0", Some(bob.id)).await.1["editor"], false);

    // an editor added on the listed tile edits every tile
    let (st, v) = ann.post("/api/worlds/editors", change("atlas-home-1-1", "Bob", true)).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["editors"], json!(["Bob"]));
    assert_eq!(ask(&base, "atlas-home-0-2", Some(bob.id)).await.1["editor"], true);
    let (st, v) = bob.get("/api/worlds/editors?world=atlas-home-0-2").await;
    assert_eq!((st, &v["editors"]), (200, &json!(["Bob"])));

    // and one added on another tile is an editor on the listed one
    let (st, v) = ann.post("/api/worlds/editors", change("atlas-home-2-2", "Cat", true)).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["editors"], json!(["Bob", "Cat"]));
    let (_, v) = ann.get("/api/worlds/editors?world=atlas-home-1-1").await;
    assert_eq!(v["editors"], json!(["Bob", "Cat"]));
    assert_eq!(ask(&base, "atlas-home-1-1", Some(cat.id)).await.1["editor"], true);

    // strangers still can't grant on any tile
    assert_eq!(bob.post("/api/worlds/editors", change("atlas-home-3-0", "Cat", false)).await.0, 403);
    assert_eq!(cat.get("/api/worlds/editors?world=atlas-home-3-0").await.0, 200);

    // revoked on one tile, revoked everywhere
    let (st, _) = ann.post("/api/worlds/editors", change("atlas-home-3-0", "Bob", false)).await;
    assert_eq!(st, 200);
    assert_eq!(ask(&base, "atlas-home-0-2", Some(bob.id)).await.1["editor"], false);
}

#[tokio::test]
async fn planet_has_one_currency_under_its_listed_name() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    d.own_world("atlas-home-1-1", "Ann").unwrap();
    d.grant("Ann", 500, "test").unwrap();
    d.grant("Bob", 500, "test").unwrap();

    // a tile's name is the planet's: the refusal names Home
    let (st, v) = bob.post("/api/feats/currency", json!({ "world": "atlas-home-2-2", "code": "HOM", "name": "Home Coin", "supply": 1000 })).await;
    assert_eq!(st, 403, "{v}");
    assert!(v["error"].as_str().unwrap_or_default().contains("Home's workspace"), "{v}");

    // the owner issues it from one tile and may not issue a second from another
    let (st, v) = ann.post("/api/feats/currency", json!({ "world": "atlas-home-2-2", "code": "HOM", "name": "Home Coin", "supply": 1000 })).await;
    assert_eq!(st, 200, "{v}");
    let (st, v) = ann.post("/api/feats/currency", json!({ "world": "atlas-home-0-0", "code": "ALT", "name": "Other Coin", "supply": 1000 })).await;
    assert_eq!(st, 409, "{v}");
    assert!(v["error"].as_str().unwrap_or_default().contains("Home has its currency already (HOM)"), "{v}");
}

#[tokio::test]
async fn plain_atlas_keeps_rights_per_tile() {
    let (d, base) = serve().await;
    let ann = P::new(&base, "Ann").await;
    let cat = P::new(&base, "Cat").await;
    d.own_world("atlas-home-1-1", "Ann").unwrap();
    d.own_world("yard", "Cat").unwrap();

    // earth has no listed tile, so its tiles are not the planet's and share nothing with it
    assert_eq!(ask(&base, "atlas-earth-0-0", Some(ann.id)).await.1["editor"], false);
    assert_eq!(ask(&base, "atlas-earth-1-1", Some(ann.id)).await.1["editor"], false);
    assert_eq!(ask(&base, "atlas-earth-0-0", Some(cat.id)).await.1["editor"], false);
    // the listed world keeps its own rights
    assert_eq!(ask(&base, "yard", Some(cat.id)).await.1["editor"], true);
    assert_eq!(ask(&base, "yard", Some(ann.id)).await.1["editor"], false);
}
