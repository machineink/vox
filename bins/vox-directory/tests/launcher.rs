//! The desktop launcher's sign-in over real HTTP: a browser's one-time code, the PKCE exchange for
//! a device credential, the launch token that credential is traded for, and the devices an
//! account can see and revoke.

use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

/// A PKCE verifier: 43 to 128 letters, digits, `. _ ~ -`.
const VERIFIER: &str = "launcher-test.verifier_0123456789-ABCDEFGHIJKLMNOPQRSTUVWXYZ~";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn serve() -> (Directory, String) {
    serve_at(":memory:".into()).await
}

async fn serve_at(db: PathBuf) -> (Directory, String) {
    let cfg = Config {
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

/// The challenge a launcher sends for `verifier`: base64url of its SHA-256.
fn challenge(verifier: &str) -> String {
    B64.encode(Sha256::digest(verifier.as_bytes()).as_slice())
}

/// Signs `c` up as `name` and gives it a character (a token needs one).
async fn signed_up_with_character(base: &str, c: &reqwest::Client, name: &str) {
    let (st, v) = post(c, format!("{base}/api/signup"), json!({"name": name, "password": "correct horse"})).await;
    assert_eq!(st, 200, "{v}");
    let cat: Value = c.get(format!("{base}/api/catalogue")).send().await.unwrap().json().await.unwrap();
    let model = cat["characters"][3]["model"].as_str().unwrap().to_string();
    let r = c.put(format!("{base}/api/character")).json(&json!({"model": model, "wear": ["cowboy", "shades"]})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
}

/// The one-time code the signed-in browser `c` asks for.
async fn code(base: &str, c: &reqwest::Client, verifier: &str) -> String {
    let (st, v) = post(c, format!("{base}/api/launcher/code"), json!({"challenge": challenge(verifier), "device": "Sam's laptop"})).await;
    assert_eq!(st, 200, "{v}");
    v["code"].as_str().unwrap().to_string()
}

/// The launcher's exchange: it holds no cookies.
async fn exchange(base: &str, code: &str, verifier: &str) -> (u16, Value) {
    post(&reqwest::Client::new(), format!("{base}/api/launcher/session"), json!({"code": code, "verifier": verifier})).await
}

/// The launcher's start: its credential for a launch token.
async fn trade(base: &str, cred: &str) -> (u16, Value) {
    let r = reqwest::Client::new()
        .post(format!("{base}/api/launcher/token"))
        .header("authorization", format!("Bearer {cred}"))
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// Signs `c` in and the launcher in with it: the device's credential.
async fn signed_in_launcher(base: &str, c: &reqwest::Client, verifier: &str) -> String {
    let code = code(base, c, verifier).await;
    let (st, v) = exchange(base, &code, verifier).await;
    assert_eq!(st, 200, "{v}");
    v["credential"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn sign_in_once_then_trade_the_credential_for_a_token() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let (st, v) = post(&c, format!("{base}/api/launcher/code"), json!({"challenge": challenge(VERIFIER), "device": "Sam's laptop"})).await;
    assert_eq!(st, 200, "{v}");
    assert!(v["expires"].as_u64().unwrap() > now());
    let code = v["code"].as_str().unwrap().to_string();
    // the code and the verifier make a device credential, named for the account
    let (st, v) = exchange(&base, &code, VERIFIER).await;
    assert_eq!(st, 200, "{v}");
    let cred = v["credential"].as_str().unwrap().to_string();
    assert!(cred.starts_with("vl1_"));
    assert_eq!(v["name"], "alice");
    // the credential trades for a launch token that names the account
    let (st, v) = trade(&base, &cred).await;
    assert_eq!(st, 200, "{v}");
    let claims = auth::peek(v["token"].as_str().unwrap()).unwrap();
    assert_eq!(claims.name, "alice");
    // the devices list shows it
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["name"], "Sam's laptop");
    let id = list[0]["id"].as_i64().unwrap();
    // another account's browser can't revoke it (the answer is the same, nothing goes)
    let bob = client();
    signed_up_with_character(&base, &bob, "bob").await;
    assert_eq!(post(&bob, format!("{base}/api/launcher/revoke"), json!({"id": id})).await, (200, json!({"ok": true})));
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    // revoke it: the credential no longer trades
    assert_eq!(post(&c, format!("{base}/api/launcher/revoke"), json!({"id": id})).await, (200, json!({"ok": true})));
    assert_eq!(trade(&base, &cred).await.0, 401);
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn a_wrong_verifier_uses_up_the_code() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let code = code(&base, &c, VERIFIER).await;
    let wrong = "a".repeat(50);
    assert_eq!(exchange(&base, &code, &wrong).await.0, 400);
    // the right verifier now finds the code gone
    assert_eq!(exchange(&base, &code, VERIFIER).await.0, 400);
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn a_code_needs_a_signed_in_browser_and_a_sane_request() {
    let (_d, base) = serve().await;
    let body = json!({"challenge": challenge(VERIFIER), "device": "laptop"});
    // no session
    assert_eq!(post(&client(), format!("{base}/api/launcher/code"), body.clone()).await.0, 401);
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let url = format!("{base}/api/launcher/code");
    // challenges are exactly 43 base64url characters
    for bad in ["x".repeat(42), "x".repeat(44), format!("{}+", "x".repeat(42))] {
        assert_eq!(post(&c, url.clone(), json!({"challenge": bad, "device": "laptop"})).await.0, 400);
    }
    // devices are 1 to 64 characters once trimmed
    assert_eq!(post(&c, url.clone(), json!({"challenge": challenge(VERIFIER), "device": "  \t "})).await.0, 400);
    assert_eq!(post(&c, url.clone(), json!({"challenge": challenge(VERIFIER), "device": "x".repeat(65)})).await.0, 400);
    // a short verifier is refused (and would use the code up)
    assert_eq!(post(&c, format!("{base}/api/launcher/session"), json!({"code": "x", "verifier": "short"})).await.0, 400);
    assert_eq!(post(&c, url, body).await.0, 200);
}

#[tokio::test]
async fn signing_out_forgets_the_device() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    assert_eq!(trade(&base, &cred).await.0, 200);
    let r = reqwest::Client::new()
        .post(format!("{base}/api/launcher/signout"))
        .header("authorization", format!("Bearer {cred}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.json::<Value>().await.unwrap(), json!({"ok": true}));
    assert_eq!(trade(&base, &cred).await.0, 401);
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn the_21st_device_is_refused() {
    let path = std::env::temp_dir().join(format!("vox-launcher-test-{}-{}.db", std::process::id(), now()));
    let (_dir, base) = serve_at(path.clone()).await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    // twenty devices already signed in: put them in directly, as the directory would have
    // (20 code requests per window would be refused at the 21st, so HTTP can't get there)
    {
        let db = rusqlite::Connection::open(&path).unwrap();
        let account: i64 = db.query_row("SELECT id FROM accounts WHERE name = 'alice'", [], |r| r.get(0)).unwrap();
        for i in 0..20 {
            db.execute(
                "INSERT INTO launcher_devices (hash, account, name, created, used) VALUES (?1, ?2, ?3, ?4, ?4)",
                rusqlite::params![format!("old-{i}"), account, format!("old {i}"), now() as i64],
            )
            .unwrap();
        }
    }
    let code = code(&base, &c, VERIFIER).await;
    let (st, v) = exchange(&base, &code, VERIFIER).await;
    assert_eq!(st, 409, "{v}");
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 20);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// A file-backed database path for a test that edits rows directly, and its cleanup.
fn temp_db(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vox-launcher-test-{tag}-{}-{}.db", std::process::id(), now()))
}

fn remove_db(path: &std::path::Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

#[tokio::test]
async fn an_expired_code_is_refused() {
    let path = temp_db("expired");
    let (_d, base) = serve_at(path.clone()).await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let code = code(&base, &c, VERIFIER).await;
    rusqlite::Connection::open(&path).unwrap().execute("UPDATE launcher_codes SET expires = 1", []).unwrap();
    let (st, v) = exchange(&base, &code, VERIFIER).await;
    assert_eq!(st, 400, "{v}");
    assert!(v["error"].as_str().unwrap().contains("run out"), "{v}");
    remove_db(&path);
}

#[tokio::test]
async fn a_device_unused_for_180_days_is_forgotten() {
    let path = temp_db("idle");
    let (_d, base) = serve_at(path.clone()).await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    assert_eq!(trade(&base, &cred).await.0, 200);
    let old = now() as i64 - 181 * 24 * 3600;
    rusqlite::Connection::open(&path).unwrap().execute("UPDATE launcher_devices SET used = ?1", [old]).unwrap();
    assert_eq!(trade(&base, &cred).await.0, 401);
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 0);
    remove_db(&path);
}

#[tokio::test]
async fn an_account_keeps_five_pending_codes() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let mut codes = vec![];
    for _ in 0..6 {
        codes.push(code(&base, &c, VERIFIER).await);
    }
    // the sixth code pushed the first out; the newest still works
    assert_eq!(exchange(&base, &codes[0], VERIFIER).await.0, 400);
    assert_eq!(exchange(&base, &codes[5], VERIFIER).await.0, 200);
}

#[tokio::test]
async fn asking_for_codes_too_often_is_limited() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let body = json!({"challenge": challenge(VERIFIER), "device": "laptop"});
    let url = format!("{base}/api/launcher/code");
    for _ in 0..20 {
        assert_eq!(post(&c, url.clone(), body.clone()).await.0, 200);
    }
    let (st, v) = post(&c, url, body).await;
    assert_eq!(st, 429, "{v}");
}

/// The rows a table holds, read from the file by a second connection (not over HTTP).
fn rows(path: &std::path::Path, table: &str) -> i64 {
    rusqlite::Connection::open(path).unwrap().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

#[tokio::test]
async fn the_31st_exchange_from_one_address_is_refused_without_a_write() {
    let path = temp_db("session-limit");
    let (_d, base) = serve_at(path.clone()).await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    // 30 attempts with a code that isn't there: each is answered, none is limited
    for _ in 0..30 {
        assert_eq!(exchange(&base, "no-such-code", VERIFIER).await.0, 400);
    }
    // a live code for the 31st attempt to spend, if it got as far as the database
    let code = code(&base, &c, VERIFIER).await;
    let before = (rows(&path, "launcher_codes"), rows(&path, "launcher_devices"));
    let (st, v) = exchange(&base, &code, VERIFIER).await;
    assert_eq!(st, 429, "{v}");
    assert_eq!((rows(&path, "launcher_codes"), rows(&path, "launcher_devices")), before);
    // and the code is still good: the refused attempt didn't spend it
    assert_eq!(rows(&path, "launcher_codes"), 1);
    remove_db(&path);
}

#[tokio::test]
async fn the_31st_token_trade_from_one_address_is_refused_without_a_write() {
    let path = temp_db("token-limit");
    let (_d, base) = serve_at(path.clone()).await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    for _ in 0..30 {
        assert_eq!(trade(&base, &cred).await.0, 200);
    }
    // a trade writes the device's last use; set it to a value only a write would change
    rusqlite::Connection::open(&path).unwrap().execute("UPDATE launcher_devices SET used = 1", []).unwrap();
    let before = rows(&path, "launcher_devices");
    let (st, v) = trade(&base, &cred).await;
    assert_eq!(st, 429, "{v}");
    assert_eq!(rows(&path, "launcher_devices"), before);
    let used: i64 = rusqlite::Connection::open(&path).unwrap().query_row("SELECT used FROM launcher_devices", [], |r| r.get(0)).unwrap();
    assert_eq!(used, 1);
    remove_db(&path);
}

#[tokio::test]
async fn an_account_with_no_character_gets_no_launch_token() {
    let (_d, base) = serve().await;
    let c = client();
    let (st, v) = post(&c, format!("{base}/api/signup"), json!({"name": "carol", "password": "correct horse"})).await;
    assert_eq!(st, 200, "{v}");
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    let (st, v) = trade(&base, &cred).await;
    assert_eq!(st, 400, "{v}");
    assert_eq!(v["error"], "make your character first");
}

/// The device credential's requests: `GET` and `PUT` with `Authorization: Bearer`, no cookie.
async fn bearer_get(base: &str, cred: &str, path: &str) -> (u16, Value) {
    let r = reqwest::Client::new().get(format!("{base}{path}")).header("authorization", format!("Bearer {cred}")).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn bearer_post(base: &str, cred: &str, path: &str, body: Value) -> (u16, Value) {
    let r = reqwest::Client::new()
        .post(format!("{base}{path}"))
        .header("authorization", format!("Bearer {cred}"))
        .json(&body)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn launcher_credential_reads_the_allowed_routes() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let bob = client();
    signed_up_with_character(&base, &bob, "bob").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    // the account, with its character
    let (st, v) = bearer_get(&base, &cred, "/api/me").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["name"], "alice");
    assert!(v["character"].is_object());
    // the people list, and a friend request and a group made by the credential
    let (st, v) = bearer_get(&base, &cred, "/api/people").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["friends"], json!([]));
    assert_eq!(bearer_post(&base, &cred, "/api/friends", json!({"name": "bob"})).await.0, 200);
    let (_, v) = bearer_get(&base, &cred, "/api/people").await;
    assert_eq!(v["asked"], json!(["bob"]));
    assert_eq!(bearer_post(&base, &cred, "/api/crews", json!({"kind": "group", "name": "Blue Crew"})).await.0, 200);
    // the character, changed with the credential and read back with the cookie
    let cat: Value = c.get(format!("{base}/api/catalogue")).send().await.unwrap().json().await.unwrap();
    let model = cat["characters"][5]["model"].as_str().unwrap().to_string();
    let r = reqwest::Client::new()
        .put(format!("{base}/api/character"))
        .header("authorization", format!("Bearer {cred}"))
        .json(&json!({"model": model, "wear": []}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let me: Value = c.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["character"]["model"], model);
    // the devices list
    let (st, v) = bearer_get(&base, &cred, "/api/launcher/devices").await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn launcher_credential_is_refused_on_the_cookie_only_routes() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    let id = list[0]["id"].as_i64().unwrap();
    // the name, the launch token, and revoking a device take the session cookie only
    assert_eq!(bearer_post(&base, &cred, "/api/name", json!({"name": "mallory"})).await.0, 401);
    assert_eq!(bearer_post(&base, &cred, "/api/token", json!({})).await.0, 401);
    assert_eq!(bearer_post(&base, &cred, "/api/launcher/revoke", json!({"id": id})).await.0, 401);
    // nothing changed: the name is alice's and the device is still listed
    let me: Value = c.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["name"], "alice");
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    // and the cookie-less, credential-less `me` answers signed out
    let r = reqwest::Client::new().get(format!("{base}/api/me")).send().await.unwrap();
    assert_eq!(r.json::<Value>().await.unwrap()["name"], Value::Null);
}

#[tokio::test]
async fn launcher_credential_ends_when_its_device_is_revoked() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    assert_eq!(bearer_get(&base, &cred, "/api/people").await.0, 200);
    let list: Value = c.get(format!("{base}/api/launcher/devices")).send().await.unwrap().json().await.unwrap();
    let id = list[0]["id"].as_i64().unwrap();
    assert_eq!(post(&c, format!("{base}/api/launcher/revoke"), json!({"id": id})).await, (200, json!({"ok": true})));
    assert_eq!(bearer_get(&base, &cred, "/api/people").await.0, 401);
    assert_eq!(bearer_get(&base, &cred, "/api/launcher/devices").await.0, 401);
    assert_eq!(bearer_post(&base, &cred, "/api/friends", json!({"name": "bob"})).await.0, 401);
}

#[tokio::test]
async fn launcher_credential_with_the_wrong_shape_is_refused() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "alice").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    // the session cookie's value is not a credential, and neither is a credential's hash or a
    // credential with another prefix
    let hex = cred.strip_prefix("vl1_").unwrap();
    for bad in [hex.to_string(), format!("vl2_{hex}"), format!("vl1_{}", &hex[..63]), "vl1_zz".to_string()] {
        assert_eq!(bearer_get(&base, &bad, "/api/people").await.0, 401, "{bad}");
    }
    // a token from the launch flow is not a device credential either
    let (st, v) = trade(&base, &cred).await;
    assert_eq!(st, 200, "{v}");
    let token = v["token"].as_str().unwrap().to_string();
    assert_eq!(bearer_get(&base, &token, "/api/people").await.0, 401);
}

/// The launcher's pairing start: it holds no cookies.
async fn pair_start(base: &str, verifier: &str) -> Value {
    let (st, v) = post(&reqwest::Client::new(), format!("{base}/api/launcher/pair"), json!({"challenge": challenge(verifier), "device": "Steam Deck"})).await;
    assert_eq!(st, 200, "{v}");
    v
}

async fn pair_poll(base: &str, pair: &str, verifier: &str) -> (u16, Value) {
    post(&reqwest::Client::new(), format!("{base}/api/launcher/pair/poll"), json!({"pair": pair, "verifier": verifier})).await
}

#[tokio::test]
async fn a_paired_launcher_waits_then_gets_a_credential_once() {
    let (_d, base) = serve().await;
    let v = pair_start(&base, VERIFIER).await;
    let pair = v["pair"].as_str().unwrap().to_string();
    let code = v["user_code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 8);
    assert_eq!(v["path"], format!("/pair?code={code}"));
    assert!(v["expires"].as_u64().unwrap() > now());
    // waiting
    assert_eq!(pair_poll(&base, &pair, VERIFIER).await, (202, json!({"waiting": true})));
    // a browser that isn't signed in can't look or answer
    let anon = client();
    assert_eq!(post(&anon, format!("{base}/api/launcher/pair/look"), json!({"user_code": code})).await.0, 401);
    // the player, on their phone, sees the device by a code typed loosely, and allows it
    let phone = client();
    signed_up_with_character(&base, &phone, "alice").await;
    let typed = format!("{}-{}", &code[..4], &code[4..]).to_lowercase();
    let (st, v) = post(&phone, format!("{base}/api/launcher/pair/look"), json!({"user_code": typed})).await;
    assert_eq!((st, v), (200, json!({"device": "Steam Deck"})));
    let (st, v) = post(&phone, format!("{base}/api/launcher/pair/approve"), json!({"user_code": code, "allow": true})).await;
    assert_eq!(st, 200, "{v}");
    // another account can't take it over once answered
    let bob = client();
    signed_up_with_character(&base, &bob, "bob").await;
    assert_eq!(post(&bob, format!("{base}/api/launcher/pair/approve"), json!({"user_code": code, "allow": true})).await.0, 400);
    // the launcher's next poll is a credential for alice, which trades for a token
    let (st, v) = pair_poll(&base, &pair, VERIFIER).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["name"], "alice");
    let cred = v["credential"].as_str().unwrap().to_string();
    let (st, v) = trade(&base, &cred).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(auth::peek(v["token"].as_str().unwrap()).unwrap().name, "alice");
    // once only
    assert_eq!(pair_poll(&base, &pair, VERIFIER).await.0, 400);
}

#[tokio::test]
async fn a_paired_sign_in_needs_the_verifier_and_can_be_refused() {
    let (_d, base) = serve().await;
    let phone = client();
    signed_up_with_character(&base, &phone, "alice").await;
    // allowed, but polled with another verifier: refused, and the pairing is spent
    let v = pair_start(&base, VERIFIER).await;
    let (pair, code) = (v["pair"].as_str().unwrap().to_string(), v["user_code"].as_str().unwrap().to_string());
    post(&phone, format!("{base}/api/launcher/pair/approve"), json!({"user_code": code, "allow": true})).await;
    let other = "another.verifier_0123456789-ABCDEFGHIJKLMNOPQRSTUVWXYZ~abc";
    assert_eq!(pair_poll(&base, &pair, other).await.0, 400);
    assert_eq!(pair_poll(&base, &pair, VERIFIER).await.0, 400);
    // refused on the phone: the launcher's poll ends
    let v = pair_start(&base, VERIFIER).await;
    let (pair, code) = (v["pair"].as_str().unwrap().to_string(), v["user_code"].as_str().unwrap().to_string());
    let (st, _) = post(&phone, format!("{base}/api/launcher/pair/approve"), json!({"user_code": code, "allow": false})).await;
    assert_eq!(st, 200);
    assert_eq!(pair_poll(&base, &pair, VERIFIER).await.0, 400);
    // a made-up pair or code is nothing
    assert_eq!(pair_poll(&base, "00", VERIFIER).await.0, 400);
    assert_eq!(post(&phone, format!("{base}/api/launcher/pair/look"), json!({"user_code": "BCDFGHJK"})).await.0, 400);
    assert_eq!(post(&phone, format!("{base}/api/launcher/pair/look"), json!({"user_code": "nope"})).await.0, 400);
}

#[tokio::test]
async fn the_credential_reads_the_inventory_and_reaches_the_bag() {
    let (_d, base) = serve().await;
    let c = client();
    signed_up_with_character(&base, &c, "bagger").await;
    let cred = signed_in_launcher(&base, &c, VERIFIER).await;
    let r = reqwest::Client::new().get(format!("{base}/api/inventory")).header("authorization", format!("Bearer {cred}")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let v: Value = r.json().await.unwrap();
    assert!(v["items"].is_array());
    // no worlds' host here: the bag cannot be arranged, but the credential is not refused (not 401)
    let r = reqwest::Client::new()
        .put(format!("{base}/api/inventory/bag"))
        .header("authorization", format!("Bearer {cred}"))
        .json(&json!({"slots": [], "hand": null, "belt": []}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 404);
}
