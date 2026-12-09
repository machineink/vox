//! The OAuth 2.1 authorization server over real HTTP (ADR 0015): the metadata and key, the
//! authorization code with PKCE, the access token's claims and signature, refresh tokens used
//! once with reuse revoking the family, revocation, and the requests it refuses.

use std::collections::HashMap;
use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::{Config, Directory, OAuthClient, OAuthKey, WorldInfo};

const ISSUER: &str = "https://vox.directory";
const RESOURCE: &str = "https://api.example.test";
const CLIENT: &str = "test-app";
const REDIRECT: &str = "https://app.example.test/callback";
const NATIVE_REDIRECT: &str = "test.example.app:/callback";
const VERIFIER: &str = "oauth-test.verifier_0123456789-ABCDEFGHIJKLMNOPQRSTUVWXYZ~";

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

async fn listen(d: &Directory) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

fn test_app() -> OAuthClient {
    OAuthClient {
        client_id: CLIENT.into(),
        name: "Test app".into(),
        redirect_uris: vec![REDIRECT.into(), NATIVE_REDIRECT.into()],
        scopes: vec!["vox:profile".into(), "vox:play".into()],
        session: false,
    }
}

const SITE: &str = "test-site";
const SITE_ORIGIN: &str = "https://site.example.test";
const SITE_REDIRECT: &str = "https://site.example.test/auth/return";

/// A first-party site that signs in for a session cookie, not tokens.
fn test_site() -> OAuthClient {
    OAuthClient {
        client_id: SITE.into(),
        name: "Test site".into(),
        redirect_uris: vec![SITE_REDIRECT.into()],
        scopes: vec![],
        session: true,
    }
}

async fn serve() -> (Directory, String) {
    let d = Directory::open(config()).unwrap();
    d.set_oauth(ISSUER, vec![test_app()], vec![RESOURCE.into()]).unwrap();
    let base = listen(&d).await;
    (d, base)
}

/// A directory signing with `keys` (the same directory seed as the others).
async fn serve_keys(keys: &[OAuthKey]) -> (Directory, String) {
    let d = Directory::open(config()).unwrap();
    d.set_oauth_keys(ISSUER, vec![test_app()], vec![RESOURCE.into()], keys).unwrap();
    let base = listen(&d).await;
    (d, base)
}

/// A browser: keeps cookies, and doesn't follow redirects, so the test sees where it is sent.
fn browser() -> reqwest::Client {
    reqwest::Client::builder().cookie_store(true).redirect(reqwest::redirect::Policy::none()).build().unwrap()
}

fn challenge(verifier: &str) -> String {
    B64.encode(Sha256::digest(verifier.as_bytes()))
}

fn local_base(base: &str) -> url::Url {
    let url = url::Url::parse(base).unwrap();
    assert!(matches!(url.scheme(), "http" | "https"));
    let host = url.host_str().unwrap_or_default();
    assert!(matches!(host, "localhost" | "127.0.0.1" | "::1"));
    url
}

async fn signed_in(base: &str, name: &str) -> reqwest::Client {
    let c = browser();
    let endpoint = local_base(base).join("/api/signup").unwrap();
    let r = c.post(endpoint).json(&json!({"name": name, "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    c
}

/// The authorize request's query, with `changes` replacing (or, with an empty value, dropping)
/// the usual parameters.
fn query(changes: &[(&str, &str)]) -> String {
    let c = challenge(VERIFIER);
    let mut params: Vec<(&str, &str)> = vec![
        ("response_type", "code"),
        ("client_id", CLIENT),
        ("redirect_uri", REDIRECT),
        ("code_challenge", &c),
        ("code_challenge_method", "S256"),
        ("scope", "vox:profile"),
        ("state", "s-123"),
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

/// Where an authorize request sends the browser, and that address's query.
async fn authorize(c: &reqwest::Client, base: &str, q: &str) -> (u16, String, HashMap<String, String>) {
    let mut endpoint = local_base(base).join("/auth/oauth/authorize").unwrap();
    // The query is already encoded, and some tests send it malformed on purpose.
    endpoint.set_query(Some(q));
    let r = c.get(endpoint).send().await.unwrap();
    let status = r.status().as_u16();
    let location = r.headers().get("location").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    let params = url::Url::parse(&location)
        .map(|u| u.query_pairs().into_owned().collect())
        .unwrap_or_default();
    (status, location, params)
}

async fn token(base: &str, form: &[(&str, &str)]) -> (u16, Value) {
    let endpoint = local_base(base).join("/api/oauth/token").unwrap();
    let r = reqwest::Client::new().post(endpoint).form(form).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// A signed-in browser's code, traded for tokens.
async fn signed_in_tokens(base: &str, name: &str) -> Value {
    let c = signed_in(base, name).await;
    let (_, _, back) = authorize(&c, base, &query(&[])).await;
    let (st, v) = token(base, &[
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", CLIENT),
        ("code_verifier", VERIFIER),
    ])
    .await;
    assert_eq!(st, 200, "{v}");
    v
}

/// The access token's header and claims, after checking its signature with the published key.
async fn check_jwt(base: &str, jwt: &str) -> (Value, Value) {
    let keys: Value = reqwest::get(format!("{base}/api/oauth/jwks")).await.unwrap().json().await.unwrap();
    let key = &keys["keys"][0];
    let x: [u8; 32] = B64.decode(key["x"].as_str().unwrap()).unwrap().try_into().unwrap();
    let vk = VerifyingKey::from_bytes(&x).unwrap();
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3);
    let sig = Signature::from_slice(&B64.decode(parts[2]).unwrap()).unwrap();
    vk.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).expect("signed by the published key");
    let header: Value = serde_json::from_slice(&B64.decode(parts[0]).unwrap()).unwrap();
    let claims: Value = serde_json::from_slice(&B64.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(header["kid"], key["kid"]);
    (header, claims)
}

#[tokio::test]
async fn off_until_set() {
    let d = Directory::open(config()).unwrap();
    let base = listen(&d).await;
    for path in ["/.well-known/oauth-authorization-server", "/api/oauth/jwks", "/auth/oauth/authorize"] {
        assert_eq!(reqwest::get(format!("{base}{path}")).await.unwrap().status().as_u16(), 404, "{path}");
    }
}

#[tokio::test]
async fn bad_settings_are_refused() {
    let d = Directory::open(config()).unwrap();
    let app = |redirect: &str, scope: &str| OAuthClient {
        client_id: CLIENT.into(),
        name: "App".into(),
        redirect_uris: vec![redirect.into()],
        scopes: vec![scope.into()],
        session: false,
    };
    assert!(d.set_oauth("http://vox.directory", vec![], vec![RESOURCE.into()]).is_err(), "plain http issuer");
    assert!(d.set_oauth(ISSUER, vec![], vec![]).is_err(), "no resource");
    assert!(d.set_oauth(ISSUER, vec![app("http://app.example/cb", "a")], vec![RESOURCE.into()]).is_err(), "plain http redirect");
    assert!(d.set_oauth(ISSUER, vec![app("myapp:/cb", "a")], vec![RESOURCE.into()]).is_err(), "bare private scheme");
    assert!(d.set_oauth(ISSUER, vec![app(REDIRECT, "two words")], vec![RESOURCE.into()]).is_err(), "bad scope");
    assert!(d.set_oauth(ISSUER, vec![app(REDIRECT, "a"), app(REDIRECT, "a")], vec![RESOURCE.into()]).is_err(), "same id twice");
    let native_site = OAuthClient { redirect_uris: vec![NATIVE_REDIRECT.into()], ..test_site() };
    assert!(d.set_oauth(ISSUER, vec![native_site], vec![RESOURCE.into()]).is_err(), "session client with a native redirect");
    assert!(d.set_oauth(ISSUER, vec![test_site()], vec![RESOURCE.into()]).is_ok(), "session clients may list no scopes");
    assert!(d.set_oauth(ISSUER, vec![OAuthClient { session: false, ..test_site() }], vec![RESOURCE.into()]).is_err(), "other apps list scopes");
}

#[tokio::test]
async fn metadata_and_key() {
    let (_d, base) = serve().await;
    let m: Value = reqwest::get(format!("{base}/.well-known/oauth-authorization-server")).await.unwrap().json().await.unwrap();
    assert_eq!(m["issuer"], ISSUER);
    assert_eq!(m["token_endpoint"], format!("{ISSUER}/api/oauth/token"));
    assert_eq!(m["authorization_endpoint"], format!("{ISSUER}/auth/oauth/authorize"));
    assert_eq!(m["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(m["grant_types_supported"], json!(["authorization_code", "refresh_token"]));
    assert_eq!(m["authorization_response_iss_parameter_supported"], true);
    assert_eq!(m["scopes_supported"], json!(["vox:play", "vox:profile"]));
    let k: Value = reqwest::get(format!("{base}/api/oauth/jwks")).await.unwrap().json().await.unwrap();
    assert_eq!(k["keys"][0]["kty"], "OKP");
    assert_eq!(k["keys"][0]["crv"], "Ed25519");
    // not the key player tokens are signed with
    let player = reqwest::get(format!("{base}/api/key")).await.unwrap().text().await.unwrap();
    let x = B64.decode(k["keys"][0]["x"].as_str().unwrap()).unwrap();
    let hex: String = x.iter().map(|b| format!("{b:02x}")).collect();
    assert!(!player.contains(&hex));
}

#[tokio::test]
async fn code_for_tokens() {
    let (_d, base) = serve().await;
    let c = signed_in(&base, "Sam Hill").await;
    let (st, location, back) = authorize(&c, &base, &query(&[])).await;
    assert_eq!(st, 303);
    assert!(location.starts_with(REDIRECT), "{location}");
    assert_eq!(back["state"], "s-123");
    assert_eq!(back["iss"], ISSUER);
    assert_eq!(back["code"].len(), 64);
    let (st, v) = token(&base, &[
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", CLIENT),
        ("code_verifier", VERIFIER),
        ("resource", RESOURCE),
    ])
    .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["token_type"], "Bearer");
    assert_eq!(v["expires_in"], 600);
    assert_eq!(v["scope"], "vox:profile");
    assert!(v["refresh_token"].as_str().unwrap().starts_with("vr1_"));
    let (header, claims) = check_jwt(&base, v["access_token"].as_str().unwrap()).await;
    assert_eq!(header["alg"], "EdDSA");
    assert_eq!(header["typ"], "at+jwt");
    assert_eq!(claims["iss"], ISSUER);
    assert_eq!(claims["aud"], RESOURCE);
    assert_eq!(claims["client_id"], CLIENT);
    assert_eq!(claims["scope"], "vox:profile");
    assert_eq!(claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(), 600);
    let sub = claims["sub"].as_str().unwrap();
    assert!(sub.starts_with("urn:vox:user:") && sub.len() == "urn:vox:user:".len() + 26, "{sub}");
    assert!(!sub.contains("Sam"), "the subject is never the name");

    // what an API does with it: vox-oauth checks it against the published keys
    let jwks = reqwest::get(format!("{base}/api/oauth/jwks")).await.unwrap().text().await.unwrap();
    let jwks = vox_oauth::Jwks::parse(&jwks).unwrap();
    let access = v["access_token"].as_str().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let api = vox_oauth::Checker::new(ISSUER, RESOURCE);
    let got = api.check(&jwks, access, now, Some("vox:profile")).unwrap();
    assert_eq!(got.sub, sub);
    assert_eq!(got.client_id.as_deref(), Some(CLIENT));
    assert_eq!(api.check(&jwks, access, now, Some("vox:admin")), Err(vox_oauth::Refused::Scope));
    assert_eq!(vox_oauth::Checker::new(ISSUER, "https://other.example").check(&jwks, access, now, None), Err(vox_oauth::Refused::Audience));
    assert_eq!(api.check(&jwks, access, now + 600 + vox_oauth::LEEWAY + 1, None), Err(vox_oauth::Refused::Expired));
    let mut tampered = access.to_string();
    let last = tampered.pop().unwrap();
    tampered.push(if last == 'A' { 'Q' } else { 'A' });
    assert!(api.check(&jwks, &tampered, now, None).is_err());

    // the same account gets the same subject the next time
    let (_, _, again) = authorize(&c, &base, &query(&[])).await;
    let (_, v) = token(&base, &[
        ("grant_type", "authorization_code"),
        ("code", &again["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", CLIENT),
        ("code_verifier", VERIFIER),
    ])
    .await;
    let (_, claims2) = check_jwt(&base, v["access_token"].as_str().unwrap()).await;
    assert_eq!(claims2["sub"], claims["sub"]);
    assert_ne!(claims2["jti"], claims["jti"]);
}

#[tokio::test]
async fn token_answers_are_never_cached() {
    // RFC 6749 section 5.1, on a success and on an error
    let (_d, base) = serve().await;
    let c = signed_in(&base, "Cal").await;
    let (_, _, back) = authorize(&c, &base, &query(&[])).await;
    for form in [
        vec![("grant_type", "authorization_code"), ("code", back["code"].as_str()), ("redirect_uri", REDIRECT), ("client_id", CLIENT), ("code_verifier", VERIFIER)],
        vec![("grant_type", "authorization_code"), ("code", "nope"), ("client_id", CLIENT)],
        vec![("grant_type", "password")],
    ] {
        let r = reqwest::Client::new().post(format!("{base}/api/oauth/token")).form(&form).send().await.unwrap();
        assert_eq!(r.headers()["cache-control"], "no-store", "{form:?}");
        assert_eq!(r.headers()["pragma"], "no-cache");
    }
}

#[tokio::test]
async fn native_apps_and_no_scope() {
    let (_d, base) = serve().await;
    let c = signed_in(&base, "Kim").await;
    let (st, location, back) = authorize(&c, &base, &query(&[("redirect_uri", NATIVE_REDIRECT), ("scope", "")])).await;
    assert_eq!(st, 303);
    assert!(location.starts_with(NATIVE_REDIRECT), "{location}");
    let (st, v) = token(&base, &[
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", NATIVE_REDIRECT),
        ("client_id", CLIENT),
        ("code_verifier", VERIFIER),
    ])
    .await;
    assert_eq!(st, 200, "{v}");
    // no scope asked for: all the app's scopes
    assert_eq!(v["scope"], "vox:profile vox:play");
}

#[tokio::test]
async fn codes_are_checked_and_used_once() {
    let (_d, base) = serve().await;
    let c = signed_in(&base, "Ade").await;
    let code_for = |q: String| {
        let c = c.clone();
        let base = base.clone();
        async move { authorize(&c, &base, &q).await.2["code"].clone() }
    };
    let trade = |code: String, verifier: &'static str, redirect: &'static str, client: &'static str| {
        let base = base.clone();
        async move {
            token(&base, &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", redirect),
                ("client_id", client),
                ("code_verifier", verifier),
            ])
            .await
        }
    };
    let wrong = "a-different-verifier-that-is-long-enough-to-pass-0123456789";
    let code = code_for(query(&[])).await;
    let (st, v) = trade(code.clone(), wrong, REDIRECT, CLIENT).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_grant")));
    // the failure spent it
    let (st, _) = trade(code, VERIFIER, REDIRECT, CLIENT).await;
    assert_eq!(st, 400);

    let code = code_for(query(&[])).await;
    let (st, v) = trade(code.clone(), VERIFIER, NATIVE_REDIRECT, CLIENT).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_grant")), "another redirect URI");

    let code = code_for(query(&[])).await;
    let (st, v) = trade(code, VERIFIER, REDIRECT, "someone-else").await;
    assert_eq!((st, v["error"].as_str()), (401, Some("invalid_client")));

    // a code used twice: the second use fails, and the tokens the first made stop working
    let code = code_for(query(&[])).await;
    let (st, first) = trade(code.clone(), VERIFIER, REDIRECT, CLIENT).await;
    assert_eq!(st, 200);
    let (st, v) = trade(code, VERIFIER, REDIRECT, CLIENT).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_grant")));
    let (st, _) = token(&base, &[("grant_type", "refresh_token"), ("refresh_token", first["refresh_token"].as_str().unwrap()), ("client_id", CLIENT)]).await;
    assert_eq!(st, 400, "the replay revoked the first sign-in");

    let (st, v) = token(&base, &[("grant_type", "password"), ("client_id", CLIENT)]).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("unsupported_grant_type")));
    // JSON isn't a form
    let r = reqwest::Client::new().post(format!("{base}/api/oauth/token")).json(&json!({"grant_type": "refresh_token"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 400);
}

#[tokio::test]
async fn refresh_tokens_rotate_and_reuse_revokes() {
    let (_d, base) = serve().await;
    let first = signed_in_tokens(&base, "Rue").await;
    let refresh = |t: String, extra: Vec<(&'static str, &'static str)>| {
        let base = base.clone();
        async move {
            let mut form = vec![("grant_type", "refresh_token"), ("refresh_token", t.as_str()), ("client_id", CLIENT)];
            form.extend(extra);
            token(&base, &form).await
        }
    };
    let r1 = first["refresh_token"].as_str().unwrap().to_string();
    let (st, second) = refresh(r1.clone(), vec![]).await;
    assert_eq!(st, 200, "{second}");
    let r2 = second["refresh_token"].as_str().unwrap().to_string();
    assert_ne!(r1, r2);
    let (_, claims) = check_jwt(&base, second["access_token"].as_str().unwrap()).await;
    assert_eq!(claims["scope"], "vox:profile");

    // the spent one comes back: refused, and the newest goes too
    let (st, v) = refresh(r1, vec![]).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_grant")));
    let (st, _) = refresh(r2, vec![]).await;
    assert_eq!(st, 400, "the whole family is revoked");
}

#[tokio::test]
async fn refresh_scope_only_narrows() {
    let (_d, base) = serve().await;
    let c = signed_in(&base, "Jo Two").await;
    let (_, _, back) = authorize(&c, &base, &query(&[("scope", "vox:profile vox:play")])).await;
    let (_, v) = token(&base, &[
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", CLIENT),
        ("code_verifier", VERIFIER),
    ])
    .await;
    assert_eq!(v["scope"], "vox:profile vox:play");
    let rt = v["refresh_token"].as_str().unwrap();
    let (st, narrowed) = token(&base, &[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", CLIENT), ("scope", "vox:play")]).await;
    assert_eq!(st, 200, "{narrowed}");
    assert_eq!(narrowed["scope"], "vox:play");
    let rt = narrowed["refresh_token"].as_str().unwrap();
    let (st, v) = token(&base, &[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", CLIENT), ("scope", "vox:profile")]).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_scope")));
}

#[tokio::test]
async fn revoking_signs_the_app_out() {
    let (_d, base) = serve().await;
    let t = signed_in_tokens(&base, "Mika").await;
    let rt = t["refresh_token"].as_str().unwrap();
    let r = reqwest::Client::new().post(format!("{base}/api/oauth/revoke")).form(&[("token", rt), ("client_id", CLIENT)]).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let (st, _) = token(&base, &[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", CLIENT)]).await;
    assert_eq!(st, 400);
    // an unknown token gets the same answer
    let r = reqwest::Client::new().post(format!("{base}/api/oauth/revoke")).form(&[("token", "vr1_nothing"), ("client_id", CLIENT)]).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
}

#[tokio::test]
async fn signed_out_browsers_go_to_the_sign_in_page() {
    let (_d, base) = serve().await;
    let q = query(&[]);
    let (st, location, _) = authorize(&browser(), &base, &q).await;
    assert_eq!(st, 303);
    assert_eq!(location, format!("/oauth?{q}"));
    // an app asking not to show anything gets an error instead
    let (st, location, back) = authorize(&browser(), &base, &query(&[("prompt", "none")])).await;
    assert_eq!(st, 303);
    assert!(location.starts_with(REDIRECT));
    assert_eq!(back["error"], "login_required");
    assert_eq!(back["state"], "s-123");
}

#[tokio::test]
async fn bad_requests() {
    let (_d, base) = serve().await;
    let c = signed_in(&base, "Pat").await;
    // the app or its redirect can't be trusted: shown here, never sent on
    for q in [
        query(&[("client_id", "nobody")]),
        query(&[("redirect_uri", "https://evil.example/callback")]),
        query(&[("redirect_uri", "")]),
        format!("{}&client_id={CLIENT}", query(&[])),
    ] {
        let (st, location, _) = authorize(&c, &base, &q).await;
        assert_eq!((st, location.as_str()), (400, ""), "{q}");
    }
    // the rest go back to the app with an error
    for (changes, error) in [
        (vec![("response_type", "token")], "unsupported_response_type"),
        (vec![("code_challenge_method", "plain")], "invalid_request"),
        (vec![("code_challenge", "")], "invalid_request"),
        (vec![("code_challenge", "short")], "invalid_request"),
        (vec![("scope", "vox:admin")], "invalid_scope"),
        (vec![("resource", "")], "invalid_target"),
        (vec![("resource", "https://other.example.test")], "invalid_target"),
    ] {
        let (st, location, back) = authorize(&c, &base, &query(&changes)).await;
        assert_eq!(st, 303, "{changes:?}");
        assert!(location.starts_with(REDIRECT));
        assert_eq!(back.get("error").map(String::as_str), Some(error), "{changes:?}");
        assert!(!back.contains_key("code"));
    }
    let two = format!("{}&resource=https%3A%2F%2Fother.example.test", query(&[]));
    let (_, _, back) = authorize(&c, &base, &two).await;
    assert_eq!(back["error"], "invalid_target");
}

#[tokio::test]
async fn browser_apps_may_read_the_answers() {
    let (_d, base) = serve().await;
    let send = |origin: &'static str| {
        let base = base.clone();
        async move {
            reqwest::Client::new()
                .post(format!("{base}/api/oauth/token"))
                .header("origin", origin)
                .form(&[("grant_type", "refresh_token"), ("refresh_token", "vr1_x"), ("client_id", CLIENT)])
                .send()
                .await
                .unwrap()
        }
    };
    let r = send("https://app.example.test").await;
    assert_eq!(r.headers().get("access-control-allow-origin").unwrap(), "https://app.example.test");
    let r = send("https://evil.example").await;
    assert!(r.headers().get("access-control-allow-origin").is_none());
    // the preflight, which some browsers send even for a form POST
    for path in ["/api/oauth/token", "/api/oauth/revoke"] {
        let ask = |origin: &'static str| {
            let base = base.clone();
            async move {
                reqwest::Client::new()
                    .request(reqwest::Method::OPTIONS, format!("{base}{path}"))
                    .header("origin", origin)
                    .header("access-control-request-method", "POST")
                    .header("access-control-request-headers", "content-type")
                    .send()
                    .await
                    .unwrap()
            }
        };
        let r = ask("https://app.example.test").await;
        assert_eq!(r.status().as_u16(), 204);
        assert_eq!(r.headers().get("access-control-allow-origin").unwrap(), "https://app.example.test");
        assert_eq!(r.headers().get("access-control-allow-methods").unwrap(), "POST");
        assert!(r.headers().get("access-control-allow-headers").unwrap().to_str().unwrap().eq_ignore_ascii_case("content-type"));
        assert!(r.headers().get("access-control-allow-credentials").is_none());
        let r = ask("https://evil.example").await;
        assert!(r.headers().get("access-control-allow-origin").is_none());
        assert!(r.headers().get("access-control-allow-methods").is_none());
    }
}

/// Signs in, authorizes and trades the code: the access token.
async fn an_access_token(base: &str, name: &str) -> String {
    let c = signed_in(base, name).await;
    let (_, _, back) = authorize(&c, base, &query(&[])).await;
    let (st, v) = token(base, &[
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", CLIENT),
        ("code_verifier", VERIFIER),
    ])
    .await;
    assert_eq!(st, 200, "{v}");
    v["access_token"].as_str().unwrap().to_string()
}

async fn jwks_of(base: &str) -> vox_oauth::Jwks {
    vox_oauth::Jwks::parse(&reqwest::get(format!("{base}/api/oauth/jwks")).await.unwrap().text().await.unwrap()).unwrap()
}

fn kid_of(jwt: &str) -> String {
    let header: Value = serde_json::from_slice(&B64.decode(jwt.split('.').next().unwrap()).unwrap()).unwrap();
    header["kid"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn keys_rotate_and_old_tokens_pass_until_their_key_leaves() {
    let new = OAuthKey::Given([42; 32]);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let api = vox_oauth::Checker::new(ISSUER, RESOURCE);

    // before: the derived key alone (what set_oauth uses)
    let (_a, before) = serve().await;
    let old_token = an_access_token(&before, "Old Key").await;
    assert_eq!(jwks_of(&before).await.len(), 1);

    // step 1: the new key published, the old one still signing
    let (_b, step1) = serve_keys(&[OAuthKey::Seed, new]).await;
    let jwks1 = jwks_of(&step1).await;
    assert_eq!(jwks1.len(), 2);
    let t1 = an_access_token(&step1, "Step One").await;
    assert_eq!(kid_of(&t1), kid_of(&old_token), "the first key listed signs");
    assert!(api.check(&jwks1, &old_token, now, None).is_ok());

    // step 2: the new key signs, the old one still published
    let (_c, step2) = serve_keys(&[new, OAuthKey::Seed]).await;
    let jwks2 = jwks_of(&step2).await;
    let t2 = an_access_token(&step2, "Step Two").await;
    assert_ne!(kid_of(&t2), kid_of(&old_token));
    assert!(api.check(&jwks2, &old_token, now, None).is_ok(), "old tokens pass while their key is listed");
    assert!(api.check(&jwks2, &t2, now, None).is_ok());

    // step 3: the old key gone
    let (_d, step3) = serve_keys(&[new]).await;
    let jwks3 = jwks_of(&step3).await;
    assert_eq!(jwks3.len(), 1);
    assert_eq!(api.check(&jwks3, &old_token, now, None), Err(vox_oauth::Refused::UnknownKey));
    assert!(api.check(&jwks3, &t2, now, None).is_ok());
}

#[test]
fn signing_key_lists() {
    let hex = "2a".repeat(32);
    assert_eq!(OAuthKey::parse_list(&format!("seed\n{hex}")).unwrap(), vec![OAuthKey::Seed, OAuthKey::Given([42; 32])]);
    assert_eq!(OAuthKey::parse_list(&format!("  {hex}  seed ")).unwrap(), vec![OAuthKey::Given([42; 32]), OAuthKey::Seed]);
    // a bad key is named by place, and its text is never in the error
    let bad = format!("{hex} {}zz", "ab".repeat(31));
    let e = OAuthKey::parse_list(&bad).unwrap_err();
    assert!(e.contains("key 2") && !e.contains("abab"), "{e}");
    assert!(OAuthKey::parse_list(&"2a".repeat(31)).is_err());
    assert!(OAuthKey::parse_list(&format!("{hex}00")).is_err());
    assert!(OAuthKey::parse_list(&"é".repeat(32)).is_err());

    let d = Directory::open(config()).unwrap();
    let set = |keys: &[OAuthKey]| d.set_oauth_keys(ISSUER, vec![test_app()], vec![RESOURCE.into()], keys);
    assert!(set(&[]).is_err(), "no key");
    assert!(set(&[OAuthKey::Seed, OAuthKey::Seed]).is_err(), "one key twice");
    assert!(set(&[OAuthKey::Given([1; 32]), OAuthKey::Given([2; 32]), OAuthKey::Given([3; 32]), OAuthKey::Given([4; 32]), OAuthKey::Seed]).is_err(), "too many");
}

async fn serve_site() -> (Directory, String) {
    let d = Directory::open(config()).unwrap();
    d.set_oauth(ISSUER, vec![test_app(), test_site()], vec![RESOURCE.into()]).unwrap();
    let base = listen(&d).await;
    (d, base)
}

/// The site's authorize query: no resource, no scope.
fn site_query() -> String {
    query(&[("client_id", SITE), ("redirect_uri", SITE_REDIRECT), ("scope", ""), ("resource", "")])
}

/// The site's return page posting the code, from `origin`; the answer's status and cookie.
async fn trade(c: &reqwest::Client, base: &str, origin: Option<&str>, form: &[(&str, &str)]) -> (u16, Option<String>, Value) {
    let endpoint = local_base(base).join("/api/oauth/session").unwrap();
    let mut r = c.post(endpoint).form(form);
    if let Some(o) = origin {
        r = r.header("origin", o);
    }
    let r = r.send().await.unwrap();
    let status = r.status().as_u16();
    let cookie = r.headers().get("set-cookie").map(|v| v.to_str().unwrap().to_string());
    (status, cookie, r.json().await.unwrap_or(Value::Null))
}

fn site_form(code: &str) -> Vec<(&'static str, String)> {
    vec![
        ("code", code.to_string()),
        ("client_id", SITE.into()),
        ("redirect_uri", SITE_REDIRECT.into()),
        ("code_verifier", VERIFIER.into()),
    ]
}

fn pairs<'a>(f: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    f.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

#[tokio::test]
async fn a_site_signs_in_for_a_session() {
    let (_d, base) = serve_site().await;
    let m: Value = reqwest::get(format!("{base}/.well-known/oauth-authorization-server")).await.unwrap().json().await.unwrap();
    assert_eq!(m["scopes_supported"], json!(["vox:play", "vox:profile"]), "the site's scopes aren't an API's");
    // the site's pages learn where to send their visitors, signed out and in
    let through = json!([{ "authorize": format!("{ISSUER}/auth/oauth/authorize"), "client_id": SITE, "redirect_uri": SITE_REDIRECT }]);
    let me: Value = reqwest::get(format!("{base}/api/me")).await.unwrap().json().await.unwrap();
    assert_eq!(me["sign_in_through"], through);
    let worlds: Value = reqwest::get(format!("{base}/api/worlds")).await.unwrap().json().await.unwrap();
    assert_eq!(worlds["sign_in_through"], through);
    let c = signed_in(&base, "Sam Hill").await;
    let (st, location, back) = authorize(&c, &base, &site_query()).await;
    assert_eq!(st, 303);
    assert!(location.starts_with(SITE_REDIRECT), "{location}");
    assert_eq!(back["state"], "s-123");
    // the site's page, another browser here: no cookie yet
    let site = browser();
    let me: Value = site.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["name"], Value::Null);
    let form = site_form(&back["code"]);
    let (st, cookie, v) = trade(&site, &base, Some(SITE_ORIGIN), &pairs(&form)).await;
    assert_eq!(st, 204, "{v}");
    let cookie = cookie.expect("a session cookie");
    assert!(cookie.starts_with("vox_session="), "{cookie}");
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"), "{cookie}");
    assert!(!cookie.contains("Domain="), "host-only: {cookie}");
    let me: Value = site.get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["name"], "Sam Hill", "{me}");
    // used once
    let (st, cookie, v) = trade(&browser(), &base, Some(SITE_ORIGIN), &pairs(&form)).await;
    assert_eq!((st, cookie.is_none(), v["error"].as_str()), (400, true, Some("invalid_grant")), "{v}");
}

#[tokio::test]
async fn a_site_code_only_trades_from_its_own_page() {
    let (_d, base) = serve_site().await;
    let c = signed_in(&base, "Sam Hill").await;
    for origin in [None, Some("https://evil.example.test"), Some("https://site.example.test:8443"), Some("http://site.example.test")] {
        let (_, _, back) = authorize(&c, &base, &site_query()).await;
        let form = site_form(&back["code"]);
        let (st, cookie, v) = trade(&browser(), &base, origin, &pairs(&form)).await;
        assert_eq!((st, cookie.is_none()), (403, true), "{origin:?}: {v}");
        // the refusal didn't spend it
        let (st, _, v) = trade(&browser(), &base, Some(SITE_ORIGIN), &pairs(&form)).await;
        assert_eq!(st, 204, "{origin:?}: {v}");
    }
    // a wrong verifier spends it
    let (_, _, back) = authorize(&c, &base, &site_query()).await;
    let mut form = site_form(&back["code"]);
    form[3].1 = format!("{VERIFIER}x");
    let (st, _, v) = trade(&browser(), &base, Some(SITE_ORIGIN), &pairs(&form)).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_grant")), "{v}");
    form[3].1 = VERIFIER.into();
    let (st, _, _) = trade(&browser(), &base, Some(SITE_ORIGIN), &pairs(&form)).await;
    assert_eq!(st, 400);
}

#[tokio::test]
async fn sessions_and_tokens_stay_apart() {
    let (_d, base) = serve_site().await;
    let c = signed_in(&base, "Sam Hill").await;
    // the site names no resource, and asks for no scope
    let (_, _, back) = authorize(&c, &base, &query(&[("client_id", SITE), ("redirect_uri", SITE_REDIRECT), ("scope", "")])).await;
    assert_eq!(back["error"], "invalid_target");
    let (_, _, back) = authorize(&c, &base, &query(&[("client_id", SITE), ("redirect_uri", SITE_REDIRECT), ("resource", "")])).await;
    assert_eq!(back["error"], "invalid_scope");
    // its code is no good for tokens
    let (_, _, back) = authorize(&c, &base, &site_query()).await;
    let (st, v) = token(&base, &[
        ("grant_type", "authorization_code"),
        ("code", &back["code"]),
        ("redirect_uri", SITE_REDIRECT),
        ("client_id", SITE),
        ("code_verifier", VERIFIER),
    ])
    .await;
    assert_eq!((st, v["error"].as_str()), (400, Some("unauthorized_client")), "{v}");
    // an app's code is no good for a session, whoever says it is theirs
    let (_, _, back) = authorize(&c, &base, &query(&[])).await;
    let app = [("code", back["code"].as_str()), ("client_id", CLIENT), ("redirect_uri", REDIRECT), ("code_verifier", VERIFIER)];
    let (st, _, v) = trade(&browser(), &base, Some("https://app.example.test"), &app).await;
    assert_eq!((st, v["error"].as_str()), (401, Some("invalid_client")), "{v}");
    let mut as_site = app;
    as_site[1].1 = SITE;
    as_site[2].1 = SITE_REDIRECT;
    let (st, cookie, v) = trade(&browser(), &base, Some(SITE_ORIGIN), &as_site).await;
    assert_eq!((st, cookie.is_none(), v["error"].as_str()), (400, true, Some("invalid_grant")), "{v}");
}

#[tokio::test]
async fn the_apps_page_lists_and_signs_out_apps() {
    let (_d, base) = serve().await;
    let c = signed_in(&base, "Sam Hill").await;
    let apps = |c: reqwest::Client| {
        let base = base.clone();
        async move {
            let r = c.get(format!("{base}/api/me/apps")).send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap_or(Value::Null))
        }
    };
    assert_eq!(apps(c.clone()).await, (200, json!({ "apps": [] })));
    // two sign-ins of the same app: one entry, every scope either holds
    let mut refresh = vec![];
    for scope in ["vox:profile", "vox:play"] {
        let (_, _, back) = authorize(&c, &base, &query(&[("scope", scope)])).await;
        let (st, v) = token(&base, &[
            ("grant_type", "authorization_code"),
            ("code", &back["code"]),
            ("redirect_uri", REDIRECT),
            ("client_id", CLIENT),
            ("code_verifier", VERIFIER),
        ])
        .await;
        assert_eq!(st, 200, "{v}");
        refresh.push(v["refresh_token"].as_str().unwrap().to_string());
    }
    let (st, v) = apps(c.clone()).await;
    assert_eq!(st, 200);
    let list = v["apps"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{v}");
    assert_eq!(list[0]["client_id"], CLIENT);
    assert_eq!(list[0]["name"], "Test app");
    assert_eq!(list[0]["scopes"], json!(["vox:play", "vox:profile"]));
    assert!(list[0]["since"].as_i64().unwrap() > 1_700_000_000);
    // someone else sees none of it, and nobody signed out sees anything
    assert_eq!(apps(signed_in(&base, "Other One").await).await, (200, json!({ "apps": [] })));
    assert_eq!(apps(browser()).await.0, 401);
    // a code handed out but not yet traded goes too
    let (_, _, pending) = authorize(&c, &base, &query(&[])).await;
    // signing out takes JSON, from the account only
    let out = local_base(&base).join("/api/me/apps/sign-out").unwrap();
    let r = c.post(out.clone()).body(format!("{{\"client_id\":\"{CLIENT}\"}}")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 415);
    let r = browser().post(out.clone()).json(&json!({ "client_id": CLIENT })).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    let r = c.post(out.clone()).json(&json!({ "client_id": CLIENT })).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(r.json::<Value>().await.unwrap(), json!({ "signed_out": true }));
    assert_eq!(apps(c.clone()).await, (200, json!({ "apps": [] })));
    for rt in &refresh {
        let (st, v) = token(&base, &[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", CLIENT)]).await;
        assert_eq!((st, v["error"].as_str()), (400, Some("invalid_grant")), "{v}");
    }
    let (st, v) = token(&base, &[
        ("grant_type", "authorization_code"),
        ("code", &pending["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", CLIENT),
        ("code_verifier", VERIFIER),
    ])
    .await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_grant")), "{v}");
    let r = c.post(out).json(&json!({ "client_id": CLIENT })).send().await.unwrap();
    assert_eq!(r.json::<Value>().await.unwrap(), json!({ "signed_out": false }));
}

// Token introspection (RFC 7662, task A7): each API asks with its own secret.

const OTHER: &str = "https://other-api.example.test";
const SECRET: &str = "introspect-secret-for-the-test-api";
const OTHER_SECRET: &str = "introspect-secret-for-the-other-api";

fn sha_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A directory for two APIs, both allowed to introspect.
async fn serve_introspect() -> (Directory, String) {
    let d = Directory::open(config()).unwrap();
    d.set_oauth(ISSUER, vec![test_app()], vec![RESOURCE.into(), OTHER.into()]).unwrap();
    let list = json!({ RESOURCE: sha_hex(SECRET), OTHER: sha_hex(OTHER_SECRET) }).to_string();
    assert_eq!(d.set_oauth_introspect(&list), Ok(2));
    let base = listen(&d).await;
    (d, base)
}

async fn introspect(base: &str, secret: Option<&str>, form: &[(&str, &str)]) -> (u16, Value) {
    let endpoint = local_base(base).join("/api/oauth/introspect").unwrap();
    let mut r = reqwest::Client::new().post(endpoint).form(form);
    if let Some(s) = secret {
        r = r.bearer_auth(s);
    }
    let r = r.send().await.unwrap();
    assert_eq!(r.headers().get("cache-control").map(|v| v.to_str().unwrap()), Some("no-store"));
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn introspection_is_off_until_its_apis_are_listed() {
    let (_d, base) = serve().await;
    let meta: Value = reqwest::get(format!("{base}/.well-known/oauth-authorization-server")).await.unwrap().json().await.unwrap();
    assert!(meta.get("introspection_endpoint").is_none(), "{meta}");
    let r = reqwest::Client::new().post(format!("{base}/api/oauth/introspect")).bearer_auth(SECRET).form(&[("token", "x")]).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 404);
    let (_d, base) = serve_introspect().await;
    let meta: Value = reqwest::get(format!("{base}/.well-known/oauth-authorization-server")).await.unwrap().json().await.unwrap();
    assert_eq!(meta["introspection_endpoint"], format!("{ISSUER}/api/oauth/introspect"));
}

#[test]
fn introspection_lists_are_checked() {
    let off = Directory::open(config()).unwrap();
    assert!(off.set_oauth_introspect(&json!({ RESOURCE: sha_hex(SECRET) }).to_string()).is_err());
    let d = Directory::open(config()).unwrap();
    d.set_oauth(ISSUER, vec![test_app()], vec![RESOURCE.into(), OTHER.into()]).unwrap();
    let h = sha_hex(SECRET);
    for (bad, says) in [
        ("[]".to_string(), "not an object"),
        ("{}".to_string(), "name 1 to"),
        (json!({ "https://unknown.example.test": h }).to_string(), "entry 1: not one of the resources"),
        (json!({ RESOURCE: "abc" }).to_string(), "entry 1: the secret's SHA-256"),
        (json!({ RESOURCE: format!("{}zz", &h[..62]) }).to_string(), "entry 1: the secret's SHA-256"),
        (json!({ RESOURCE: h, OTHER: h }).to_string(), "entry 2: every API needs its own secret"),
    ] {
        let e = d.set_oauth_introspect(&bad).unwrap_err();
        assert!(e.contains(says), "{bad}: {e}");
        // a hash is never echoed back
        assert!(!e.contains(&h), "{e}");
    }
}

#[tokio::test]
async fn introspection_says_whether_a_token_is_live() {
    let (_d, base) = serve_introspect().await;
    let t = signed_in_tokens(&base, "Ines").await;
    let at = t["access_token"].as_str().unwrap();
    let rt = t["refresh_token"].as_str().unwrap();
    // the API it is for learns what it says
    let (st, v) = introspect(&base, Some(SECRET), &[("token", at)]).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["active"], true);
    assert_eq!(v["token_type"], "Bearer");
    assert_eq!(v["client_id"], CLIENT);
    assert_eq!(v["scope"], "vox:profile");
    assert_eq!(v["aud"], RESOURCE);
    assert_eq!(v["iss"], ISSUER);
    assert!(v["sub"].as_str().unwrap().starts_with("urn:vox:user:"), "{v}");
    assert!(v["exp"].as_u64().unwrap() > v["iat"].as_u64().unwrap());
    assert!(v["jti"].is_string());
    // another API learns nothing, the same as for a token that never was
    assert_eq!(introspect(&base, Some(OTHER_SECRET), &[("token", at)]).await, (200, json!({ "active": false })));
    assert_eq!(introspect(&base, Some(SECRET), &[("token", "not.a.token")]).await, (200, json!({ "active": false })));
    // one signature character changed (well inside it, so not the padding bits)
    let mut forged: Vec<char> = at.chars().collect();
    let i = forged.len() - 10;
    forged[i] = if forged[i] == 'A' { 'B' } else { 'A' };
    let forged: String = forged.into_iter().collect();
    assert_eq!(introspect(&base, Some(SECRET), &[("token", &forged)]).await, (200, json!({ "active": false })));
    // without the API's secret, nothing
    for secret in [None, Some("wrong"), Some(at)] {
        let (st, v) = introspect(&base, secret, &[("token", at)]).await;
        assert_eq!((st, v["error"].as_str()), (401, Some("invalid_client")), "{v}");
    }
    let (st, v) = introspect(&base, Some(SECRET), &[]).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_request")), "{v}");
    // a refresh keeps the sign-in, so its earlier token stays live too
    let (st, v) = token(&base, &[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", CLIENT)]).await;
    assert_eq!(st, 200, "{v}");
    let at2 = v["access_token"].as_str().unwrap();
    let rt2 = v["refresh_token"].as_str().unwrap();
    assert_eq!(introspect(&base, Some(SECRET), &[("token", at)]).await.1["active"], true);
    // a second sign-in of the same app lives on its own
    let other = signed_in_tokens(&base, "Ines Two").await;
    // revoking the refresh token ends that sign-in's tokens at once, and only those
    let r = reqwest::Client::new().post(format!("{base}/api/oauth/revoke")).form(&[("token", rt2), ("client_id", CLIENT)]).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    for a in [at, at2] {
        assert_eq!(introspect(&base, Some(SECRET), &[("token", a)]).await, (200, json!({ "active": false })));
    }
    assert_eq!(introspect(&base, Some(SECRET), &[("token", other["access_token"].as_str().unwrap())]).await.1["active"], true);
}

#[tokio::test]
async fn signing_an_app_out_ends_its_tokens_for_introspection() {
    let (_d, base) = serve_introspect().await;
    let c = signed_in(&base, "Jo March").await;
    let mut tokens = vec![];
    for _ in 0..2 {
        let (_, _, back) = authorize(&c, &base, &query(&[])).await;
        let (st, v) = token(&base, &[
            ("grant_type", "authorization_code"),
            ("code", &back["code"]),
            ("redirect_uri", REDIRECT),
            ("client_id", CLIENT),
            ("code_verifier", VERIFIER),
        ])
        .await;
        assert_eq!(st, 200, "{v}");
        tokens.push(v["access_token"].as_str().unwrap().to_string());
    }
    for a in &tokens {
        assert_eq!(introspect(&base, Some(SECRET), &[("token", a)]).await.1["active"], true);
    }
    let r = c.post(format!("{base}/api/me/apps/sign-out")).json(&json!({ "client_id": CLIENT })).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    for a in &tokens {
        assert_eq!(introspect(&base, Some(SECRET), &[("token", a)]).await, (200, json!({ "active": false })));
    }
}
