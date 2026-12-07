//! Third-party apps by Client ID Metadata Document (A10) and the consent step before their first
//! sign-in (A9b): the document fetched from a local metadata server, the consent page's two calls,
//! the code and tokens that follow, and the addresses and documents that are refused.

use std::collections::HashMap;
use std::path::PathBuf;

use axum::{Router, http::header, routing::get};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::{Config, Directory, OAuthClient, WorldInfo};

const ISSUER: &str = "https://vox.directory";
const RESOURCE: &str = "https://api.example.test";
const REDIRECT: &str = "https://app.example.test/callback";
const VERIFIER: &str = "cimd-test.verifier_0123456789-ABCDEFGHIJKLMNOPQRSTUVWXYZ~";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config() -> Config {
    Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([7; 32]),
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

async fn bind() -> (tokio::net::TcpListener, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    (listener, base)
}

/// A directory with the OAuth server on, one registered app, and third-party apps allowed to ask
/// for `vox:profile` (when `cimd`).
async fn serve(cimd: bool) -> (Directory, String) {
    let d = Directory::open(config()).unwrap();
    let first_party = OAuthClient {
        client_id: "first".into(),
        name: "First".into(),
        redirect_uris: vec![REDIRECT.into()],
        scopes: vec!["vox:profile".into(), "vox:play".into()],
        session: false,
    };
    d.set_oauth(ISSUER, vec![first_party], vec![RESOURCE.into()]).unwrap();
    if cimd {
        d.set_oauth_cimd(vec!["vox:profile".into()], true).unwrap();
    }
    let (listener, base) = bind().await;
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (d, base)
}

/// A third-party app's metadata server; its document at `/client.json` says `scope`. Returns the
/// client id (the document's address).
async fn app_server(scope: &str, redirect: &str) -> String {
    app_server_counted(scope, &[redirect], Default::default()).await
}

/// As [`app_server`], counting every request the metadata server gets.
async fn app_server_counted(scope: &str, redirects: &[&str], hits: std::sync::Arc<std::sync::atomic::AtomicUsize>) -> String {
    let (listener, base) = bind().await;
    let id = format!("{base}/client.json");
    let doc = json!({
        "client_id": id, "client_name": "Notes", "client_uri": "https://app.example.test/",
        "redirect_uris": redirects, "scope": scope, "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"],
    })
    .to_string();
    // a second document that names someone else's id
    let liar = json!({"client_id": "https://evil.example/client.json", "client_name": "Notes", "redirect_uris": redirects}).to_string();
    let counted = hits.clone();
    let app = Router::new()
        .route("/client.json", get(move || {
            let d = doc.clone();
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async move { ([(header::CONTENT_TYPE, "application/json")], d) }
        }))
        .route("/liar.json", get(move || { let d = liar.clone(); async move { ([(header::CONTENT_TYPE, "application/json")], d) } }));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    id
}

fn browser() -> reqwest::Client {
    reqwest::Client::builder().cookie_store(true).redirect(reqwest::redirect::Policy::none()).build().unwrap()
}

async fn signed_in(base: &str, name: &str) -> reqwest::Client {
    let c = browser();
    let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    c
}

fn query(client_id: &str, changes: &[(&str, &str)]) -> String {
    let challenge = B64.encode(Sha256::digest(VERIFIER.as_bytes()));
    let mut params: Vec<(&str, &str)> = vec![
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", REDIRECT),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("scope", "vox:profile"),
        ("state", "s-1"),
        ("resource", RESOURCE),
    ];
    for (k, v) in changes {
        params.retain(|(pk, _)| pk != k);
        if !v.is_empty() {
            params.push((k, v));
        }
    }
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(params).finish()
}

/// (status, location, the location's query, the body)
async fn authorize(c: &reqwest::Client, base: &str, q: &str) -> (u16, String, HashMap<String, String>, String) {
    let r = c.get(format!("{base}/auth/oauth/authorize?{q}")).send().await.unwrap();
    let status = r.status().as_u16();
    let location = r.headers().get("location").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    let params = url::Url::parse(&location).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default();
    (status, location, params, r.text().await.unwrap_or_default())
}

async fn consent_info(c: &reqwest::Client, base: &str, q: &str) -> (u16, Value) {
    let r = c.get(format!("{base}/api/oauth/consent?{q}")).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn consent(c: &reqwest::Client, base: &str, q: &str, allow: bool) -> (u16, Value) {
    let r = c.post(format!("{base}/api/oauth/consent")).json(&json!({"query": q, "allow": allow})).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

fn query_of(location: &str) -> HashMap<String, String> {
    url::Url::parse(location).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default()
}

async fn token(base: &str, form: &[(&str, &str)]) -> (u16, Value) {
    let r = reqwest::Client::new().post(format!("{base}/api/oauth/token")).form(form).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

fn claims(jwt: &str) -> Value {
    serde_json::from_slice(&B64.decode(jwt.split('.').nth(1).unwrap()).unwrap()).unwrap()
}

#[tokio::test]
async fn cimd_is_advertised_only_when_on() {
    for on in [false, true] {
        let (_d, base) = serve(on).await;
        let m: Value = reqwest::get(format!("{base}/.well-known/oauth-authorization-server")).await.unwrap().json().await.unwrap();
        assert_eq!(m["client_id_metadata_document_supported"], on);
    }
    // off: a URL is an unknown app, and nothing is fetched
    let (_d, base) = serve(false).await;
    let id = app_server("vox:profile", REDIRECT).await;
    let (st, _, _, body) = authorize(&signed_in(&base, "Sam").await, &base, &query(&id, &[])).await;
    assert_eq!(st, 400);
    assert!(body.contains("isn't known"), "{body}");
}

#[tokio::test]
async fn cimd_a_third_party_asks_first_then_signs_in() {
    let (_d, base) = serve(true).await;
    let id = app_server("vox:profile vox:play", REDIRECT).await;
    let c = signed_in(&base, "Sam").await;
    let q = query(&id, &[]);

    // the first time: to the consent page, with the same query
    let (st, location, _, _) = authorize(&c, &base, &q).await;
    assert_eq!(st, 303);
    assert_eq!(location, format!("/consent?{q}"));
    // prompt=none never shows a page
    let (_, _, back, _) = authorize(&c, &base, &query(&id, &[("prompt", "none")])).await;
    assert_eq!(back["error"], "consent_required");

    // the page asks who this is
    let (st, info) = consent_info(&c, &base, &q).await;
    assert_eq!(st, 200, "{info}");
    assert_eq!(info["name"], "Notes");
    assert_eq!(info["client_id"], id);
    assert_eq!(info["host"], "127.0.0.1");
    assert_eq!(info["sends_to"], "https://app.example.test");
    assert_eq!(info["scopes"], json!(["vox:profile"]));

    // allowed: the answer sends the browser to the app with its code
    let (st, answer) = consent(&c, &base, &q, true).await;
    assert_eq!(st, 200, "{answer}");
    let to = answer["redirect"].as_str().unwrap();
    assert!(to.starts_with(REDIRECT), "{to}");
    let back = query_of(to);
    assert_eq!(back["state"], "s-1");
    assert_eq!(back["iss"], ISSUER);
    let (st, v) = token(&base, &[
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", &id),
        ("code_verifier", VERIFIER),
    ])
    .await;
    assert_eq!(st, 200, "{v}");
    let got = claims(v["access_token"].as_str().unwrap());
    assert_eq!(got["client_id"], id);
    assert_eq!(got["scope"], "vox:profile");
    assert_eq!(got["aud"], RESOURCE);
    // and the refresh token works for it
    let (st, again) = token(&base, &[("grant_type", "refresh_token"), ("refresh_token", v["refresh_token"].as_str().unwrap()), ("client_id", &id)]).await;
    assert_eq!(st, 200, "{again}");

    // remembered: the next sign-in goes straight to the app
    let (st, location, back, _) = authorize(&c, &base, &q).await;
    assert_eq!(st, 303);
    assert!(location.starts_with(REDIRECT) && back.contains_key("code"), "{location}");
}

#[tokio::test]
async fn cimd_no_is_access_denied_and_remembers_nothing() {
    let (_d, base) = serve(true).await;
    let id = app_server("vox:profile", REDIRECT).await;
    let c = signed_in(&base, "Kim").await;
    let q = query(&id, &[]);
    let (st, answer) = consent(&c, &base, &q, false).await;
    assert_eq!(st, 200, "{answer}");
    let back = query_of(answer["redirect"].as_str().unwrap());
    assert_eq!(back["error"], "access_denied");
    assert_eq!(back["state"], "s-1");
    assert!(!back.contains_key("code"));
    // asked again next time
    let (_, location, _, _) = authorize(&c, &base, &q).await;
    assert!(location.starts_with("/consent?"), "{location}");
}

#[tokio::test]
async fn cimd_the_consent_calls_need_a_person_and_a_json_post() {
    let (_d, base) = serve(true).await;
    let id = app_server("vox:profile", REDIRECT).await;
    let q = query(&id, &[]);
    let nobody = browser();
    assert_eq!(consent_info(&nobody, &base, &q).await.0, 401);
    assert_eq!(consent(&nobody, &base, &q, true).await.0, 401);
    // a form post from another site can't be the person's yes
    let c = signed_in(&base, "Lee").await;
    let r = c.post(format!("{base}/api/oauth/consent")).form(&[("query", q.as_str()), ("allow", "true")]).send().await.unwrap();
    assert!(r.status().is_client_error());
    // a first-party app needs no say-so
    let (st, _) = consent_info(&c, &base, &query("first", &[])).await;
    assert_eq!(st, 400);
    let (st, _) = consent(&c, &base, &query("first", &[]), true).await;
    assert_eq!(st, 400);
}

#[tokio::test]
async fn cimd_scopes_are_cut_to_what_third_parties_may_ask_for() {
    let (_d, base) = serve(true).await;
    // the document asks for more than the operators allow
    let id = app_server("vox:profile vox:play", REDIRECT).await;
    let c = signed_in(&base, "Pat").await;
    let (st, _, back, _) = authorize(&c, &base, &query(&id, &[("scope", "vox:play")])).await;
    assert_eq!(st, 303);
    assert_eq!(back["error"], "invalid_scope");
    // nothing but what the operators allow is on the consent page, whatever the app asked
    let (_, info) = consent_info(&c, &base, &query(&id, &[("scope", "")])).await;
    assert_eq!(info["scopes"], json!(["vox:profile"]));
    // a document asking only for what isn't offered is no app here
    let id2 = app_server("vox:play", REDIRECT).await;
    let (st, _, _, body) = authorize(&c, &base, &query(&id2, &[])).await;
    assert_eq!(st, 400, "{body}");
}

#[tokio::test]
async fn cimd_addresses_and_documents_that_are_refused() {
    let (_d, base) = serve(true).await;
    let c = signed_in(&base, "Ray").await;
    let id = app_server("vox:profile", REDIRECT).await;
    let port = id.rsplit_once(':').unwrap().1.split('/').next().unwrap().to_string();
    for bad in [
        // https to an inward address: refused after the address check, not connected to
        format!("https://127.0.0.1:{port}/client.json"),
        format!("https://localhost:{port}/client.json"),
        "https://10.0.0.1/client.json".to_string(),
        "https://192.168.1.1/client.json".to_string(),
        "https://169.254.169.254/latest/meta-data".to_string(),
        "https://[::1]/client.json".to_string(),
        "https://[::ffff:10.0.0.1]/client.json".to_string(),
        // not a fetchable id at all
        "https://user@app.example.test/client.json".to_string(),
        "https://app.example.test/".to_string(),
        "https://app.example.test/client.json#x".to_string(),
        "ftp://app.example.test/client.json".to_string(),
    ] {
        let (st, _, _, body) = authorize(&c, &base, &query(&bad, &[])).await;
        assert_eq!(st, 400, "{bad}: {body}");
        assert!(body.starts_with("This sign-in link is broken"), "{bad}: {body}");
    }
    // a document that names another id, and a redirect the document doesn't list
    let liar = id.replace("client.json", "liar.json");
    let (st, _, _, body) = authorize(&c, &base, &query(&liar, &[])).await;
    assert_eq!(st, 400, "{body}");
    let (st, _, _, _) = authorize(&c, &base, &query(&id, &[("redirect_uri", "https://evil.example/cb")])).await;
    assert_eq!(st, 400);
    // an id with nothing behind it
    let (st, _, _, _) = authorize(&c, &base, &query(&id.replace("client.json", "none.json"), &[])).await;
    assert_eq!(st, 400);
}

#[tokio::test]
async fn cimd_a_third_party_is_listed_and_signed_out_of() {
    let (_d, base) = serve(true).await;
    let id = app_server("vox:profile", REDIRECT).await;
    let c = signed_in(&base, "Uma").await;
    let q = query(&id, &[]);
    consent(&c, &base, &q, true).await;
    // allowed, with no live sign-in yet: listed by the name its document gave
    let apps: Value = c.get(format!("{base}/api/me/apps")).send().await.unwrap().json().await.unwrap();
    assert_eq!(apps["apps"][0]["client_id"], id);
    assert_eq!(apps["apps"][0]["name"], "Notes");
    assert_eq!(apps["apps"][0]["scopes"], json!(["vox:profile"]));
    // taking it back: it asks again
    let r: Value = c.post(format!("{base}/api/me/apps/sign-out")).json(&json!({"client_id": id})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["signed_out"], true);
    let (_, location, _, _) = authorize(&c, &base, &q).await;
    assert!(location.starts_with("/consent?"), "{location}");
}

#[tokio::test]
async fn cimd_the_token_endpoint_fetches_nothing_and_checks_the_code_owner() {
    let (_d, base) = serve(true).await;
    let id = app_server("vox:profile", REDIRECT).await;
    let other = app_server("vox:profile", REDIRECT).await;
    let c = signed_in(&base, "Wes").await;
    let (_, answer) = consent(&c, &base, &query(&id, &[]), true).await;
    let code = query_of(answer["redirect"].as_str().unwrap())["code"].clone();
    // another app can't trade it
    let (st, v) = token(&base, &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("client_id", &other), ("code_verifier", VERIFIER)]).await;
    assert_eq!(st, 400, "{v}");
    // a URL that was never an app gets nothing, and the token endpoint never fetches its document
    let hits: std::sync::Arc<std::sync::atomic::AtomicUsize> = Default::default();
    let unread = app_server_counted("vox:profile", &[REDIRECT], hits.clone()).await;
    let (st, v) = token(&base, &[("grant_type", "authorization_code"), ("code", "x"), ("client_id", &unread), ("code_verifier", VERIFIER)]).await;
    assert_eq!(st, 400, "{v}");
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0, "the token endpoint fetched a document");
}

#[tokio::test]
async fn cimd_a_browser_app_may_read_the_token_answers_once_its_document_is_read() {
    let (_d, base) = serve(true).await;
    let id = app_server("vox:profile", "https://browser.example.test/cb").await;
    let origin = "https://browser.example.test";
    let preflight = |base: String| async move {
        let r = reqwest::Client::new()
            .request(reqwest::Method::OPTIONS, format!("{base}/api/oauth/token"))
            .header("origin", origin)
            .send()
            .await
            .unwrap();
        r.headers().get("access-control-allow-origin").map(|v| v.to_str().unwrap().to_string())
    };
    // unknown before the directory has read the document
    assert_eq!(preflight(base.clone()).await, None);
    let c = signed_in(&base, "Xia").await;
    authorize(&c, &base, &query(&id, &[("redirect_uri", "https://browser.example.test/cb")])).await;
    assert_eq!(preflight(base.clone()).await.as_deref(), Some(origin));
    // another origin still isn't
    let r = reqwest::Client::new()
        .request(reqwest::Method::OPTIONS, format!("{base}/api/oauth/token"))
        .header("origin", "https://evil.example")
        .send()
        .await
        .unwrap();
    assert!(r.headers().get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn cimd_consent_is_tied_to_where_the_app_sends_you() {
    let (_d, base) = serve(true).await;
    // the document lists two places; the person allowed the first
    let elsewhere = "https://elsewhere.example.test/cb";
    let id = app_server_counted("vox:profile", &[REDIRECT, elsewhere], Default::default()).await;
    let c = signed_in(&base, "Zed").await;
    let q = query(&id, &[]);
    consent(&c, &base, &q, true).await;
    let (_, location, back, _) = authorize(&c, &base, &q).await;
    assert!(location.starts_with(REDIRECT) && back.contains_key("code"), "{location}");
    // the same app asking to send the person elsewhere: asked again, and the page says where
    let moved = query(&id, &[("redirect_uri", elsewhere)]);
    let (_, location, _, _) = authorize(&c, &base, &moved).await;
    assert!(location.starts_with("/consent?"), "{location}");
    let (_, info) = consent_info(&c, &base, &moved).await;
    assert_eq!(info["sends_to"], "https://elsewhere.example.test");
    // allowing the new place does not keep the old (the allowing is for one place at a time)
    consent(&c, &base, &moved, true).await;
    let (_, location, _, _) = authorize(&c, &base, &q).await;
    assert!(location.starts_with("/consent?"), "{location}");
}
