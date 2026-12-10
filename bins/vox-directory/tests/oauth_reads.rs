//! Reads for the APIs that act for a person (C7a, `oauth/reads.rs`): the vox MCP server sends its
//! own secret and the person's token back to the directory, and gets that person's account,
//! workspaces and the listings they may see, within the token's scopes and only while its sign-in
//! is live.

use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::{Config, Directory, OAuthClient, WorldInfo};

const ISSUER: &str = "https://vox.directory";
const MCP: &str = "https://mcp.example.test/mcp";
const OTHER: &str = "https://other-api.example.test";
const SECRET: &str = "the-mcp-servers-own-secret";
const OTHER_SECRET: &str = "the-other-apis-own-secret";
const CLIENT: &str = "test-agent";
const REDIRECT: &str = "https://agent.example.test/callback";
const VERIFIER: &str = "reads-test.verifier_0123456789-ABCDEFGHIJKLMNOPQRSTUVWXYZ~";
const ALL: &str = "vox:profile vox:workspaces.read vox:listings.read";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config() -> Config {
    Config {
        db: ":memory:".into(),
        key: auth::key_from_seed([9; 32]),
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

fn sha_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A directory for the MCP server and one other API; `reads` lists their secrets.
async fn serve(reads: bool) -> String {
    let d = Directory::open(config()).unwrap();
    let agent = OAuthClient {
        client_id: CLIENT.into(),
        name: "Test agent".into(),
        redirect_uris: vec![REDIRECT.into()],
        scopes: ALL.split(' ').map(String::from).collect(),
        session: false,
    };
    d.set_oauth(ISSUER, vec![agent], vec![MCP.into(), OTHER.into()]).unwrap();
    if reads {
        assert_eq!(d.set_oauth_introspect(&json!({ MCP: sha_hex(SECRET), OTHER: sha_hex(OTHER_SECRET) }).to_string()), Ok(2));
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    base
}

async fn person(base: &str, name: &str) -> Client {
    let c = Client::builder().cookie_store(true).redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    c
}

/// The person's tokens for the MCP server, with `scope`.
async fn tokens(c: &Client, base: &str, scope: &str) -> Value {
    let challenge = B64.encode(Sha256::digest(VERIFIER.as_bytes()));
    let r = c
        .get(format!("{base}/auth/oauth/authorize"))
        .query(&[
            ("response_type", "code"),
            ("client_id", CLIENT),
            ("redirect_uri", REDIRECT),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("scope", scope),
            ("state", "s"),
            ("resource", MCP),
        ])
        .send()
        .await
        .unwrap();
    let to = url::Url::parse(r.headers()["location"].to_str().unwrap()).unwrap();
    let code = to.query_pairs().find(|(k, _)| k == "code").unwrap().1.into_owned();
    let r = Client::new()
        .post(format!("{base}/api/oauth/token"))
        .form(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("client_id", CLIENT), ("code_verifier", VERIFIER)])
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    r.json().await.unwrap()
}

async fn read(base: &str, secret: &str, what: &str, form: &[(&str, &str)]) -> (u16, Value) {
    let r = Client::new().post(format!("{base}/api/oauth/reads/{what}")).bearer_auth(secret).form(form).send().await.unwrap();
    assert_eq!(r.headers().get("cache-control").map(|v| v.to_str().unwrap()), Some("no-store"));
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn post(c: &Client, url: String, body: Value) -> Value {
    let r = c.post(url).json(&body).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    r.json().await.unwrap()
}

#[tokio::test]
async fn reads_answer_for_the_tokens_person_alone() {
    let base = serve(true).await;
    let ann = person(&base, "Ann").await;
    let bea = person(&base, "Bea").await;
    let ws = post(&ann, format!("{base}/api/workspaces"), json!({"name": "Studio"})).await["urn"].as_str().unwrap().to_string();
    let mild = json!({"violence": "none", "scary": "none", "crude_humour": false, "user_chat": false, "user_content": false, "scripts": false});
    let mut shared = String::new();
    for (title, visibility) in [("Inside", "internal"), ("Shared", "private"), ("Open", "public")] {
        let v = post(&ann, format!("{base}/api/workspaces/{ws}/listings"), json!({"kind": "world", "title": title, "summary": "a place", "visibility": visibility, "answers": mild})).await;
        if visibility == "private" {
            shared = v["urn"].as_str().unwrap().to_string();
        }
    }
    post(&ann, format!("{base}/api/listings/{shared}/shares"), json!({"name": "Bea", "share": true})).await;

    let t = tokens(&bea, &base, ALL).await;
    let at = t["access_token"].as_str().unwrap();
    let (st, me) = read(&base, SECRET, "me", &[("token", at)]).await;
    assert_eq!(st, 200, "{me}");
    assert_eq!(me["name"], "Bea");
    assert!(me["urn"].as_str().unwrap().starts_with("urn:vox:user:"), "{me}");
    // Bea is in her own workspace only; Ann's token shows Ann's
    let (st, w) = read(&base, SECRET, "workspaces", &[("token", at)]).await;
    assert_eq!(st, 200, "{w}");
    assert!(w["workspaces"].as_array().unwrap().iter().all(|w| w["urn"] != ws.as_str()), "{w}");
    let ann_t = tokens(&ann, &base, ALL).await;
    let (_, w) = read(&base, SECRET, "workspaces", &[("token", ann_t["access_token"].as_str().unwrap())]).await;
    let studio = w["workspaces"].as_array().unwrap().iter().find(|w| w["urn"] == ws.as_str()).unwrap().clone();
    assert!(studio["roles"].as_array().unwrap().contains(&json!("owner")), "{studio}");
    // the listings Bea may see: the public one and the one shared with her, never the internal one
    let (st, l) = read(&base, SECRET, "listings", &[("token", at)]).await;
    assert_eq!(st, 200, "{l}");
    let mut titles: Vec<&str> = l["listings"].as_array().unwrap().iter().map(|l| l["title"].as_str().unwrap()).collect();
    titles.sort();
    assert_eq!(titles, ["Open", "Shared"]);
    let (_, l) = read(&base, SECRET, "listings", &[("token", at), ("limit", "1"), ("kind", "world")]).await;
    assert_eq!(l["listings"].as_array().unwrap().len(), 1);
    let (st, v) = read(&base, SECRET, "listings", &[("token", at), ("kind", "planet")]).await;
    assert_eq!(st, 400, "{v}");
    let (st, v) = read(&base, SECRET, "listings", &[("token", at), ("limit", "-1")]).await;
    assert_eq!(st, 400, "{v}");

    // another API's secret opens nothing: the token isn't for it
    assert_eq!(read(&base, OTHER_SECRET, "me", &[("token", at)]).await, (401, json!({"error": "invalid_token"})));
    // no secret, or the token itself as one: refused before anything is read
    for secret in ["wrong", at] {
        let (st, v) = read(&base, secret, "me", &[("token", at)]).await;
        assert_eq!((st, v["error"].as_str()), (401, Some("invalid_client")), "{v}");
    }
    let (st, v) = read(&base, SECRET, "everything", &[("token", at)]).await;
    assert_eq!(st, 404, "{v}");
    let (st, v) = read(&base, SECRET, "me", &[]).await;
    assert_eq!((st, v["error"].as_str()), (400, Some("invalid_request")), "{v}");
}

#[tokio::test]
async fn reads_keep_to_the_tokens_scopes_and_sign_in() {
    let base = serve(true).await;
    let cy = person(&base, "Cyd").await;
    let t = tokens(&cy, &base, "vox:profile").await;
    let at = t["access_token"].as_str().unwrap();
    assert_eq!(read(&base, SECRET, "me", &[("token", at)]).await.0, 200);
    // a read past the token's scopes names the scope it needs, for the API's challenge
    for (what, scope) in [("workspaces", "vox:workspaces.read"), ("listings", "vox:listings.read")] {
        assert_eq!(read(&base, SECRET, what, &[("token", at)]).await, (403, json!({"error": "insufficient_scope", "scope": scope})));
    }
    // signing the app out ends its reads at once
    let r = cy.post(format!("{base}/api/me/apps/sign-out")).json(&json!({ "client_id": CLIENT })).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(read(&base, SECRET, "me", &[("token", at)]).await, (401, json!({"error": "invalid_token"})));
}

#[tokio::test]
async fn reads_are_off_until_the_apis_are_listed() {
    let base = serve(false).await;
    let r = Client::new().post(format!("{base}/api/oauth/reads/me")).bearer_auth(SECRET).form(&[("token", "x")]).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 404);
}
