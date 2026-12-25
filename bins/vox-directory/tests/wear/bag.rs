//! The bag in the inventory (wearable-outfits.md, section 6): `GET /api/inventory` carries the
//! host's bag, and `PUT /api/inventory/bag` passes an arrangement on, refused while the player is
//! in a world. A fake host stands in for the world host and answers only with the world secret.

use std::path::PathBuf;

use axum::{
    Json, Router,
    extract::Path,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

const SECRET: &str = "bag-test-secret";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().cookie_store(true).build().unwrap()
}

async fn serve(instance_host: Option<String>) -> (Directory, String) {
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([6; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![WorldInfo { id: "void".into(), name: "The Void".into(), url: ":7780".into(), about: String::new() }],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: Some(SECRET.into()),
        report_every: 0,
        instance_host,
        atlases: vec![("earth".into(), [3, 2])],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (d, format!("http://{addr}"))
}

/// The fake host: `GET` and `PUT /api/host/bag/{account}`, answering only with the secret.
async fn fake_host() -> String {
    let app = Router::new().route("/api/host/bag/{account}", get(fake_get).put(fake_put));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

fn authorised(h: &HeaderMap) -> bool {
    h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) == Some(format!("Bearer {SECRET}").as_str())
}

/// A fixed bag. It names its account, so a test can find the id the directory asked for.
fn bag(account: &str) -> Value {
    json!({ "account": account, "coins": 3, "slots": vec![Value::Null; 24], "hand": null, "belt": [null, null, null, null], "loose": [] })
}

async fn fake_get(Path(account): Path<String>, h: HeaderMap) -> Response {
    if !authorised(&h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(bag(&account)).into_response()
}

/// Takes a layout only when it has 24 bag slots, and refuses any other with a sentence.
async fn fake_put(Path(account): Path<String>, h: HeaderMap, Json(body): Json<Value>) -> Response {
    if !authorised(&h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if body["hand"] == "refuse-422" {
        return StatusCode::UNPROCESSABLE_ENTITY.into_response();
    }
    if body["slots"].as_array().map(Vec::len) != Some(24) {
        return (StatusCode::BAD_REQUEST, "nope").into_response();
    }
    Json(bag(&account)).into_response()
}

async fn signup(base: &str, c: &reqwest::Client, name: &str) {
    let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
}

async fn inventory(c: &reqwest::Client, base: &str) -> Value {
    let r = c.get(format!("{base}/api/inventory")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    r.json().await.unwrap()
}

async fn put_bag(c: &reqwest::Client, base: &str, body: &Value) -> (u16, Value) {
    let r = c.put(format!("{base}/api/inventory/bag")).json(body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// `account` is reported in world `void` now, as a world server reports it.
async fn report_in_world(base: &str, account: u64) -> u16 {
    let body = json!({ "world": "void", "spawn": [0, 0, 0], "level": "void", "players": [{ "account": account, "at": [1.0, 1.0, 1.0] }] });
    let r = reqwest::Client::new()
        .post(format!("{base}/api/world/report"))
        .header("authorization", format!("Bearer {SECRET}"))
        .json(&body)
        .send()
        .await
        .unwrap();
    r.status().as_u16()
}

fn full_layout() -> Value {
    json!({ "slots": vec![Value::Null; 24], "hand": null, "belt": [null, null, null, null] })
}

#[tokio::test]
async fn no_host_means_no_bag() {
    let (_d, base) = serve(None).await;
    let c = client();
    signup(&base, &c, "Bagless").await;
    let inv = inventory(&c, &base).await;
    assert!(inv.get("bag").is_some_and(|v| v.is_null()), "{inv}");
    assert!(inv["items"].is_array());
    let (st, _) = put_bag(&c, &base, &full_layout()).await;
    assert_eq!(st, 404);
}

#[tokio::test]
async fn a_host_that_cannot_answer_leaves_the_items_shown() {
    // port 9 (discard) refuses connections: the bag is null and the inventory still answers
    let (_d, base) = serve(Some("http://127.0.0.1:9".into())).await;
    let c = client();
    signup(&base, &c, "Unreached").await;
    let inv = inventory(&c, &base).await;
    assert!(inv.get("bag").is_some_and(|v| v.is_null()), "{inv}");
    assert!(inv["items"].as_array().is_some_and(|i| !i.is_empty()));
}

#[tokio::test]
async fn the_bag_comes_from_the_host_and_is_arranged_there() {
    let host = fake_host().await;
    let (_d, base) = serve(Some(host)).await;
    let c = client();
    signup(&base, &c, "Packer").await;

    let inv = inventory(&c, &base).await;
    assert_eq!(inv["bag"]["coins"], 3, "{inv}");
    let account = inv["bag"]["account"].as_str().unwrap().to_string();

    // 24 slots: the host takes it and answers with the bag
    let (st, got) = put_bag(&c, &base, &full_layout()).await;
    assert_eq!(st, 200, "{got}");
    assert_eq!(got["account"], account.as_str());

    // 3 slots: the host's sentence comes back as a 400
    let (st, got) = put_bag(&c, &base, &json!({ "slots": [null, null, null] })).await;
    assert_eq!(st, 400, "{got}");
    assert_eq!(got["error"], "nope");

    // in a world now: refused before the host is asked
    let id: u64 = account.parse().unwrap();
    assert_eq!(report_in_world(&base, id).await, 200);
    let (st, got) = put_bag(&c, &base, &full_layout()).await;
    assert_eq!(st, 409, "{got}");
    assert_eq!(got["error"], "Leave the world first: your bag is in use.");
}

/// A host that answers 422 (it cannot read the arrangement) reaches the player as a 400 with the
/// fixed sentence, not as a 502.
#[tokio::test]
async fn a_host_that_cannot_read_the_arrangement_is_a_400_to_the_player() {
    let host = fake_host().await;
    let (_d, base) = serve(Some(host)).await;
    let c = client();
    signup(&base, &c, "Unreadable").await;
    let mut layout = full_layout();
    layout["hand"] = json!("refuse-422");
    let (st, got) = put_bag(&c, &base, &layout).await;
    assert_eq!(st, 400, "{got}");
    assert_eq!(got["error"], "the bag refused that arrangement");
}
