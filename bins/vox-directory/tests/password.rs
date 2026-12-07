//! `POST /api/password` over real HTTP: an account with no password (made through Steam or Discord)
//! sets one, an account with one changes it with the current one, the old password stops working,
//! the device credential is refused, and the tries are limited. The stored value is a hash.

use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

/// A PKCE verifier: 43 to 128 letters, digits, `. _ ~ -`.
const VERIFIER: &str = "password-test.verifier_0123456789-ABCDEFGHIJKLMNOPQRSTUVWXYZ~";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve() -> (Directory, String) {
    serve_at(":memory:".into()).await
}

async fn serve_at(db: PathBuf) -> (Directory, String) {
    let cfg = Config {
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

fn client() -> reqwest::Client {
    reqwest::Client::builder().cookie_store(true).build().unwrap()
}

async fn post(c: &reqwest::Client, url: String, body: Value) -> (u16, Value) {
    let r = c.post(url).json(&body).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// A file-backed database path for a test that edits rows directly, and its cleanup.
fn temp_db(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vox-password-test-{tag}-{}-{}.db", std::process::id(), now()))
}

fn remove_db(path: &std::path::Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// Signs `c` up as `name` with `password`.
async fn signed_up(base: &str, c: &reqwest::Client, name: &str, password: &str) {
    let (st, v) = post(c, format!("{base}/api/signup"), json!({"name": name, "password": password})).await;
    assert_eq!(st, 200, "{v}");
}

/// Signs in as `name` with `password` from a fresh client (no cookie from before).
async fn signin(base: &str, name: &str, password: &str) -> u16 {
    post(&client(), format!("{base}/api/signin"), json!({"name": name, "password": password})).await.0
}

/// The launcher's device credential for a browser `c` that is signed in.
async fn device_credential(base: &str, c: &reqwest::Client) -> String {
    let challenge = B64.encode(Sha256::digest(VERIFIER.as_bytes()).as_slice());
    let (st, v) = post(c, format!("{base}/api/launcher/code"), json!({"challenge": challenge, "device": "Sam's laptop"})).await;
    assert_eq!(st, 200, "{v}");
    let code = v["code"].as_str().unwrap().to_string();
    let (st, v) = post(&reqwest::Client::new(), format!("{base}/api/launcher/session"), json!({"code": code, "verifier": VERIFIER})).await;
    assert_eq!(st, 200, "{v}");
    v["credential"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn an_account_with_no_password_sets_one_and_it_is_stored_as_a_hash() {
    let path = temp_db("set");
    let (_d, base) = serve_at(path.clone()).await;
    let c = client();
    signed_up(&base, &c, "alice", "correct horse").await;
    // an account made through Steam or Discord has an empty password: make alice one of those
    rusqlite::Connection::open(&path).unwrap().execute("UPDATE accounts SET pass = '' WHERE name = 'alice'", []).unwrap();
    assert_eq!(signin(&base, "alice", "correct horse").await, 401);
    let (st, v) = post(&c, format!("{base}/api/password"), json!({"password": "a new password"})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(signin(&base, "alice", "a new password").await, 200);
    let stored: String = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT pass FROM accounts WHERE name = 'alice'", [], |r| r.get(0))
        .unwrap();
    assert!(stored.starts_with("$argon2"), "the password is stored as an Argon2 hash");
    assert!(!stored.contains("a new password"));
    remove_db(&path);
}

#[tokio::test]
async fn a_change_needs_the_current_password_and_the_old_one_stops_working() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up(&base, &c, "bella", "correct horse").await;
    // no current password: refused, and nothing changes
    let (st, _) = post(&c, format!("{base}/api/password"), json!({"password": "a new password"})).await;
    assert_eq!(st, 400);
    // a wrong current password: refused
    let (st, _) = post(&c, format!("{base}/api/password"), json!({"current": "wrong one", "password": "a new password"})).await;
    assert_eq!(st, 401);
    assert_eq!(signin(&base, "bella", "correct horse").await, 200);
    // the right one: changed; the old password no longer signs in, the new one does
    let (st, v) = post(&c, format!("{base}/api/password"), json!({"current": "correct horse", "password": "a new password"})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(signin(&base, "bella", "correct horse").await, 401);
    assert_eq!(signin(&base, "bella", "a new password").await, 200);
}

/// The name `/api/me` gives for `c`'s session, or null when it is signed out.
async fn me_name(base: &str, c: &reqwest::Client) -> Value {
    let v: Value = c.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    v["name"].clone()
}

#[tokio::test]
async fn a_change_signs_out_the_other_sessions_and_keeps_this_one() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up(&base, &c, "fred", "correct horse").await;
    // a second browser, signed in to the same account
    let other = client();
    let (st, v) = post(&other, format!("{base}/api/signin"), json!({"name": "fred", "password": "correct horse"})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(me_name(&base, &other).await, json!("fred"));
    // this browser changes the password: the other session is signed out, this one still works
    let (st, v) = post(&c, format!("{base}/api/password"), json!({"current": "correct horse", "password": "a new password"})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(me_name(&base, &c).await, json!("fred"));
    assert_eq!(me_name(&base, &other).await, Value::Null);
    let (st, _) = post(&other, format!("{base}/api/password"), json!({"current": "a new password", "password": "another password"})).await;
    assert_eq!(st, 401);
}

#[tokio::test]
async fn a_new_password_has_the_same_length_limits_as_sign_up() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up(&base, &c, "cleo", "correct horse").await;
    let (st, _) = post(&c, format!("{base}/api/password"), json!({"current": "correct horse", "password": "short"})).await;
    assert_eq!(st, 400);
    let long = "x".repeat(129);
    let (st, _) = post(&c, format!("{base}/api/password"), json!({"current": "correct horse", "password": long})).await;
    assert_eq!(st, 400);
    assert_eq!(signin(&base, "cleo", "correct horse").await, 200);
}

#[tokio::test]
async fn the_device_credential_and_a_form_are_refused_and_nothing_changes() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up(&base, &c, "dana", "correct horse").await;
    let cred = device_credential(&base, &c).await;
    // a launcher's credential is not enough: the password takes the session cookie only
    let r = reqwest::Client::new()
        .post(format!("{base}/api/password"))
        .header("authorization", format!("Bearer {cred}"))
        .json(&json!({"current": "correct horse", "password": "stolen password"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // no cookie at all: refused
    let r = reqwest::Client::new().post(format!("{base}/api/password")).json(&json!({"current": "correct horse", "password": "stolen password"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // a form, which a browser on another site could send: refused (JSON only)
    let r = c
        .post(format!("{base}/api/password"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body("current=correct+horse&password=stolen+password")
        .send()
        .await
        .unwrap();
    assert!(r.status().is_client_error());
    assert_eq!(signin(&base, "dana", "stolen password").await, 401);
    assert_eq!(signin(&base, "dana", "correct horse").await, 200);
}

#[tokio::test]
async fn password_tries_are_limited() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up(&base, &c, "eve", "correct horse").await;
    let mut first = 0;
    let mut last = 0;
    for i in 0..12 {
        let (st, _) = post(&c, format!("{base}/api/password"), json!({"current": "guessing", "password": "a new password"})).await;
        if i == 0 {
            first = st;
        }
        last = st;
    }
    assert_eq!(first, 401);
    assert_eq!(last, 429);
    // once refused, the right current password is refused too until the window passes
    let (st, _) = post(&c, format!("{base}/api/password"), json!({"current": "correct horse", "password": "a new password"})).await;
    assert_eq!(st, 429);
}
