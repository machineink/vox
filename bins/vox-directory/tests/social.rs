//! Signing in with Steam and Discord, against stand-ins for both.

use std::{collections::HashMap, path::PathBuf};

use axum::{
    Form, Json, Router,
    extract::Query,
    http::HeaderMap,
    routing::{get, post},
};
use reqwest::{Client, Url};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, Discord, Sites, Social, name_from};

const STEAM_ID: &str = "https://steamcommunity.com/openid/id/";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

async fn listen(app: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap() });
    format!("http://{addr}")
}

/// Steam and Discord as far as the directory sees them.
async fn sites() -> Sites {
    let steam = Router::new()
        // Steam vouches for what it signed (here: what says sig=good)
        .route(
            "/openid/login",
            post(|Form(f): Form<HashMap<String, String>>| async move {
                let ok = f.get("openid.mode").map(String::as_str) == Some("check_authentication")
                    && f.get("openid.sig").map(String::as_str) == Some("good");
                format!("ns:http://specs.openid.net/auth/2.0\nis_valid:{ok}\n")
            }),
        )
        .route(
            "/ISteamUser/GetPlayerSummaries/v2/",
            get(|Query(q): Query<HashMap<String, String>>| async move {
                let name = if q.get("steamids").map(String::as_str) == Some("76561190000000001") { "Gabe <script> Player!!" } else { "" };
                Json(json!({ "response": { "players": [{ "personaname": name }] } }))
            }),
        );
    let steam = listen(steam).await;
    let discord = Router::new()
        .route(
            "/api/oauth2/token",
            post(|h: HeaderMap, Form(f): Form<HashMap<String, String>>| async move {
                // client id "app", secret "shh"
                let basic = h.get("authorization").and_then(|v| v.to_str().ok()) == Some("Basic YXBwOnNoaA==");
                match (basic, f.get("code").map(String::as_str)) {
                    (true, Some("abc")) => (axum::http::StatusCode::OK, Json(json!({ "access_token": "tok-abc" }))),
                    (true, Some("def")) => (axum::http::StatusCode::OK, Json(json!({ "access_token": "tok-def" }))),
                    _ => (axum::http::StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_grant" }))),
                }
            }),
        )
        .route(
            "/api/users/@me",
            get(|h: HeaderMap| async move {
                match h.get("authorization").and_then(|v| v.to_str().ok()) {
                    Some("Bearer tok-abc") => Json(json!({ "id": "80351110224678912", "username": "samhill", "global_name": "Sam Hill" })),
                    Some("Bearer tok-def") => Json(json!({ "id": "80351110224678913", "username": "x", "global_name": null })),
                    _ => Json(json!({})),
                }
            }),
        );
    let discord = listen(discord).await;
    Sites {
        steam_openid: format!("{steam}/openid/login"),
        steam_api: steam,
        discord_authorize: format!("{discord}/oauth2/authorize"),
        discord_api: format!("{discord}/api"),
    }
}

async fn serve() -> (Directory, String, Sites) {
    let sites = sites().await;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let cfg = Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([6; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Social {
            public_url: base.clone(),
            steam: true,
            steam_key: Some("k".into()),
            discord: Some(Discord { client_id: "app".into(), client_secret: "shh".into() }),
            steam_tickets: None,
            sites: sites.clone(),
        },
        world_secret: None,
        report_every: 0,
        instance_host: None,
        atlases: vec![("earth".into(), [3, 2])],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base, sites)
}

/// A browser that stops at each redirect.
fn browser() -> Client {
    Client::builder().cookie_store(true).redirect(reqwest::redirect::Policy::none()).build().unwrap()
}

async fn go(c: &Client, url: &str) -> String {
    let r = c.get(url).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 303, "{url}");
    r.headers()["location"].to_str().unwrap().to_string()
}

fn param(url: &str, k: &str) -> String {
    Url::parse(url).unwrap().query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.to_string()).unwrap_or_default()
}

async fn me(c: &Client, base: &str) -> Value {
    c.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap()
}

async fn worlds(c: &Client, base: &str) -> Value {
    c.get(format!("{base}/api/worlds")).send().await.unwrap().json().await.unwrap()
}

/// Off to Steam and back as `id`, Steam's signature `sig`: where the directory sends you.
async fn via_steam(c: &Client, base: &str, sites: &Sites, id: &str, sig: &str) -> String {
    via_steam_with(c, base, sites, id, sig, "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle", &[]).await
}

/// The same, with Steam's list of what it signed and anything added to the answer.
async fn via_steam_with(c: &Client, base: &str, sites: &Sites, id: &str, sig: &str, signed: &str, extra: &[(&str, &str)]) -> String {
    let at = go(c, &format!("{base}/auth/steam")).await;
    assert!(at.starts_with(&sites.steam_openid), "{at}");
    assert_eq!(param(&at, "openid.mode"), "checkid_setup");
    assert_eq!(param(&at, "openid.realm"), format!("{base}/"));
    let back = param(&at, "openid.return_to");
    assert!(back.starts_with(&format!("{base}/auth/steam/return?state=")), "{back}");
    let claimed = format!("{STEAM_ID}{id}");
    let ret = Url::parse_with_params(
        &back,
        [
            ("openid.ns", "http://specs.openid.net/auth/2.0"),
            ("openid.mode", "id_res"),
            ("openid.op_endpoint", sites.steam_openid.as_str()),
            ("openid.claimed_id", claimed.as_str()),
            ("openid.identity", claimed.as_str()),
            ("openid.return_to", back.as_str()),
            ("openid.response_nonce", "2026-11-25T00:00:00Zabc"),
            ("openid.assoc_handle", "1234567890"),
            ("openid.signed", signed),
            ("openid.sig", sig),
        ]
        .into_iter()
        .chain(extra.iter().copied()),
    )
    .unwrap();
    go(c, ret.as_str()).await
}

async fn via_discord(c: &Client, base: &str, sites: &Sites, code: &str) -> String {
    let at = go(c, &format!("{base}/auth/discord")).await;
    assert!(at.starts_with(&sites.discord_authorize), "{at}");
    assert_eq!(param(&at, "client_id"), "app");
    assert_eq!(param(&at, "scope"), "identify");
    let back = param(&at, "redirect_uri");
    assert_eq!(back, format!("{base}/auth/discord/return"));
    let ret = Url::parse_with_params(&back, &[("code", code), ("state", param(&at, "state").as_str())]).unwrap();
    go(c, ret.as_str()).await
}

#[tokio::test]
async fn steam() {
    let (_d, base, sites) = serve().await;
    let c = browser();
    assert_eq!(me(&c, &base).await["sign_in_with"], json!(["steam", "discord"]));
    // the world list carries the same list: the edge answers a signed-out /api/me from its copy
    assert_eq!(worlds(&c, &base).await["sign_in_with"], json!(["steam", "discord"]));
    // first time: an account named after you on Steam, then make your character
    assert_eq!(via_steam(&c, &base, &sites, "76561190000000001", "good").await, "/create");
    let m = me(&c, &base).await;
    assert_eq!(m["name"], "Gabe script Player");
    assert_eq!(m["linked"], json!(["steam"]));
    // a character, then back in from another browser: same account, straight to the start page
    let r = c.put(format!("{base}/api/character")).json(&json!({"model": "models/dog.glb", "wear": []})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let c2 = browser();
    assert_eq!(via_steam(&c2, &base, &sites, "76561190000000001", "good").await, "/");
    assert_eq!(me(&c2, &base).await["name"], "Gabe script Player");
    // no Steam name to go by
    let c3 = browser();
    assert_eq!(via_steam(&c3, &base, &sites, "76561190000000002", "good").await, "/create");
    assert_eq!(me(&c3, &base).await["name"], "Steam player");
    // what Steam didn't sign
    let c4 = browser();
    assert_eq!(via_steam(&c4, &base, &sites, "76561190000000003", "forged").await, "/?error=steam");
    assert_eq!(me(&c4, &base).await["name"], Value::Null);
    // someone else's id in the answer
    let at = go(&c4, &format!("{base}/auth/steam")).await;
    let back = param(&at, "openid.return_to");
    let ret = Url::parse_with_params(
        &back,
        &[
            ("openid.ns", "http://specs.openid.net/auth/2.0"),
            ("openid.mode", "id_res"),
            ("openid.op_endpoint", "https://evil.example/openid/login"),
            ("openid.claimed_id", "https://steamcommunity.com/openid/id/76561190000000001"),
            ("openid.identity", "https://steamcommunity.com/openid/id/76561190000000001"),
            ("openid.return_to", back.as_str()),
            ("openid.sig", "good"),
        ],
    )
    .unwrap();
    assert_eq!(go(&c4, ret.as_str()).await, "/?error=steam");
    // an answer meant for another browser (no state cookie, or another state)
    let c5 = browser();
    let at = go(&c, &format!("{base}/auth/steam")).await;
    let stolen = Url::parse_with_params(&param(&at, "openid.return_to"), &[("openid.mode", "id_res")]).unwrap();
    assert_eq!(go(&c5, stolen.as_str()).await, "/?error=expired");
    go(&c5, &format!("{base}/auth/steam")).await;
    assert_eq!(go(&c5, stolen.as_str()).await, "/?error=expired");
    assert_eq!(me(&c5, &base).await["name"], Value::Null);
}

#[tokio::test]
async fn discord_and_linking() {
    let (_d, base, sites) = serve().await;
    // "Sam Hill" is taken by a password account
    let a = browser();
    let r = a.post(format!("{base}/api/signup")).json(&json!({"name": "Sam Hill", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let b = browser();
    assert_eq!(via_discord(&b, &base, &sites, "abc").await, "/create");
    let m = me(&b, &base).await;
    assert_eq!(m["name"], "Sam Hill 2");
    assert_eq!(m["linked"], json!(["discord"]));
    // a code Discord won't trade
    let c = browser();
    assert_eq!(via_discord(&c, &base, &sites, "nope").await, "/?error=discord");
    // turned down at Discord
    let at = go(&c, &format!("{base}/auth/discord")).await;
    let ret = Url::parse_with_params(&format!("{base}/auth/discord/return"), &[("error", "access_denied"), ("state", param(&at, "state").as_str())]).unwrap();
    assert_eq!(go(&c, ret.as_str()).await, "/?error=cancelled");
    // the password account adds Discord (a new Discord user) and Steam
    assert_eq!(via_discord(&a, &base, &sites, "def").await, "/create");
    assert_eq!(via_steam(&a, &base, &sites, "76561190000000009", "good").await, "/create");
    let m = me(&a, &base).await;
    assert_eq!(m["name"], "Sam Hill");
    assert_eq!(m["linked"], json!(["discord", "steam"]));
    // so Steam signs you into it from anywhere
    let d = browser();
    via_steam(&d, &base, &sites, "76561190000000009", "good").await;
    assert_eq!(me(&d, &base).await["name"], "Sam Hill");
    // and a site-made account has no password to guess
    let r = d.post(format!("{base}/api/signin")).json(&json!({"name": "Sam Hill 2", "password": ""})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
}

#[test]
fn names_from_other_sites() {
    assert_eq!(name_from("Gabe <script> Player!!", "x"), "Gabe script Player");
    assert_eq!(name_from("  ~~cool   dude~~ ", "x"), "cool dude");
    assert_eq!(name_from("ab", "Steam player"), "Steam player");
    assert_eq!(name_from("★★★", "Steam player"), "Steam player");
    assert_eq!(name_from("a very long name that goes on", "x"), "a very long name tha");
    assert_eq!(name_from("Zoë Ångström", "x"), "Zoë Ångström");
}

#[tokio::test]
async fn steam_answers_must_be_plain_and_fully_signed() {
    let (_d, base, sites) = serve().await;
    // a second claimed id after the signed one: Steam would vouch for the list, we'd read the first
    let c = browser();
    let other = format!("{STEAM_ID}76561190000000099");
    let at = via_steam_with(&c, &base, &sites, "76561190000000005", "good", "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle", &[("openid.claimed_id", other.as_str())]).await;
    assert_eq!(at, "/?error=steam");
    assert_eq!(me(&c, &base).await["name"], Value::Null);
    // a signature that doesn't cover who you are
    let c = browser();
    let at = via_steam_with(&c, &base, &sites, "76561190000000006", "good", "signed,op_endpoint,return_to,response_nonce,assoc_handle", &[]).await;
    assert_eq!(at, "/?error=steam");
    assert_eq!(me(&c, &base).await["name"], Value::Null);
}

/// With the alpha gate on (B7), a new account through Discord needs the code held across the round
/// trip; the refusal leaves no account, and the same code works on the next try.
#[tokio::test]
async fn discord_makes_a_new_account_only_with_a_held_alpha_code() {
    let (d, base, sites) = serve().await;
    let admin = browser();
    let r = admin.post(format!("{base}/api/signup")).json(&json!({"name": "Ada Admin", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    d.add_site_admin("Ada Admin").unwrap();
    let r = admin.put(format!("{base}/api/admin/settings")).json(&json!({"key": "alpha_gate", "value": true})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let issued: Value = admin.post(format!("{base}/api/alpha/codes")).json(&json!({"uses": 1})).send().await.unwrap().json().await.unwrap();
    let code = issued["code"].as_str().unwrap();

    // no code held: back to the start page saying so, and no account was made
    let b = browser();
    assert_eq!(via_discord(&b, &base, &sites, "abc").await, "/?error=alpha");
    assert_eq!(me(&b, &base).await["name"], Value::Null);

    // hold the code, then sign in: the account is made and the code is spent
    let r = b.post(format!("{base}/api/alpha/hold")).json(&json!({"code": code})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(via_discord(&b, &base, &sites, "abc").await, "/create");
    assert_eq!(me(&b, &base).await["linked"], json!(["discord"]));
    let c = browser();
    let r = c.post(format!("{base}/api/alpha/hold")).json(&json!({"code": code})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 400, "used up");
}

/// With the age gate on (B6), a new account through Discord needs a birth month held across the
/// round trip; the refusal says nothing about why and is remembered by the browser.
#[tokio::test]
async fn discord_makes_a_new_account_only_with_a_held_old_enough_birth_month() {
    let (d, base, sites) = serve().await;
    let admin = browser();
    let r = admin.post(format!("{base}/api/signup")).json(&json!({"name": "Ada Admin", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    d.add_site_admin("Ada Admin").unwrap();
    let r = admin.put(format!("{base}/api/admin/settings")).json(&json!({"key": "age_gate", "value": true})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);

    // nothing held: asked for again, and no account
    let b = browser();
    assert_eq!(via_discord(&b, &base, &sites, "abc").await, "/?error=birth");
    assert_eq!(me(&b, &base).await["name"], Value::Null);
    // an answer that is too young is refused and remembered
    let young = browser();
    let r = young.post(format!("{base}/api/age/hold")).json(&json!({"birth_month": "2200-01"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 403);
    assert_eq!(via_discord(&young, &base, &sites, "abc").await, "/?error=no");
    // an old enough one is held, and the sign-in makes the account
    let old = browser();
    let r = old.post(format!("{base}/api/age/hold")).json(&json!({"birth_month": "1980-01"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(via_discord(&old, &base, &sites, "abc").await, "/create");
    assert_eq!(me(&old, &base).await["linked"], json!(["discord"]));
}

/// Linking while signed in (B3.1): an identity that belongs to another account is refused, never
/// merged, and the last way in can't be unlinked.
#[tokio::test]
async fn an_identity_of_another_account_is_refused_and_the_last_way_in_stays() {
    let (_d, base, sites) = serve().await;
    // A signs in with Discord (no password): that is their only way in
    let a = browser();
    assert_eq!(via_discord(&a, &base, &sites, "abc").await, "/create");
    let a_name = me(&a, &base).await["name"].clone();
    // B has a password and tries to link the same Discord: refused, and B is still B
    let b = browser();
    let r = b.post(format!("{base}/api/signup")).json(&json!({"name": "Bea Bee", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(via_discord(&b, &base, &sites, "abc").await, "/?error=linked");
    let m = me(&b, &base).await;
    assert_eq!(m["name"], "Bea Bee", "the session wasn't swapped for A's");
    assert_eq!(m["linked"], json!([]));
    assert_eq!(me(&a, &base).await["name"], a_name);
    // the same through Steam: A links Steam, B tries the same Steam id; and A signing in again with their own is fine
    assert_eq!(via_steam(&a, &base, &sites, "76561190000000055", "good").await, "/create");
    assert_eq!(via_steam(&b, &base, &sites, "76561190000000055", "good").await, "/?error=linked");
    assert_eq!(me(&b, &base).await["name"], "Bea Bee");
    assert_eq!(via_steam(&a, &base, &sites, "76561190000000055", "good").await, "/create", "their own again: kept");
    assert_eq!(me(&a, &base).await["name"], a_name);
    // (A now has Steam too, so Discord can go below, and Steam 77/78 below are B's and A's second)
    let r = a.post(format!("{base}/api/identities/unlink")).json(&json!({"site": "steam"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);

    // A's only method can't go; B (with a password) may link Steam, then drop it
    let list: Value = a.get(format!("{base}/api/identities")).send().await.unwrap().json().await.unwrap();
    assert_eq!((&list["password"], &list["may_unlink"]), (&json!(false), &json!(false)));
    let r = a.post(format!("{base}/api/identities/unlink")).json(&json!({"site": "discord"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 409);
    assert_eq!(via_steam(&b, &base, &sites, "76561190000000077", "good").await, "/create");
    let r = b.post(format!("{base}/api/identities/unlink")).json(&json!({"site": "steam"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(me(&b, &base).await["linked"], json!([]));
    // not linked, and not signed in
    let r = b.post(format!("{base}/api/identities/unlink")).json(&json!({"site": "steam"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 404);
    let r = browser().post(format!("{base}/api/identities/unlink")).json(&json!({"site": "steam"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // A links Steam as well, and may then let Discord go
    assert_eq!(via_steam(&a, &base, &sites, "76561190000000078", "good").await, "/create");
    let r = a.post(format!("{base}/api/identities/unlink")).json(&json!({"site": "discord"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(me(&a, &base).await["linked"], json!(["steam"]));
    // and now Steam is the only one
    let r = a.post(format!("{base}/api/identities/unlink")).json(&json!({"site": "steam"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 409);
}
