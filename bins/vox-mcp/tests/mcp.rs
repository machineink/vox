//! An MCP client signing in against a local directory (C7a's check): the challenge and the
//! metadata lead it to the directory, it signs in with PKCE for this server's resource, and calls
//! the tools in both eras of the protocol; scope challenges, signing out, other APIs' tokens, web
//! pages and the settings are checked too.

use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vox_core::auth;
use vox_directory::{Config as DirConfig, Directory, OAuthClient, WorldInfo};
use vox_mcp::{Config, Mcp};

const ISSUER: &str = "https://vox.directory";
const MCP: &str = "https://mcp.example.test/mcp";
const OTHER: &str = "https://other-api.example.test";
const SECRET: &str = "the-mcp-servers-own-secret-0123456789";
const CLIENT: &str = "test-agent";
const REDIRECT: &str = "https://agent.example.test/callback";
const VERIFIER: &str = "mcp-test.verifier_0123456789-ABCDEFGHIJKLMNOPQRSTUVWXYZ~";
const ALL: &str = "vox:profile vox:workspaces.read vox:listings.read vox:support.read vox:support.delete";
const PAGE: &str = "https://allowed.example.test";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn dir_config() -> DirConfig {
    DirConfig {
        db: ":memory:".into(),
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
        atlases: vec![],
        reports: None,
        release: None,
    }
}

async fn listen(app: axum::Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap() });
    base
}

/// A directory and this server beside it: (directory, MCP endpoint, MCP base).
async fn serve() -> (String, String, String) {
    let d = Directory::open(dir_config()).unwrap();
    let agent = OAuthClient {
        client_id: CLIENT.into(),
        name: "Test agent".into(),
        redirect_uris: vec![REDIRECT.into()],
        scopes: ALL.split(' ').map(String::from).collect(),
        session: false,
    };
    d.set_oauth(ISSUER, vec![agent], vec![MCP.into(), OTHER.into()]).unwrap();
    let hash: String = Sha256::digest(SECRET.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(d.set_oauth_introspect(&json!({ MCP: hash }).to_string()), Ok(1));
    let dir = listen(d.router()).await;
    let mcp = Mcp::new(Config { resource: MCP.into(), issuer: ISSUER.into(), directory: dir.clone(), bundles: dir.clone(), secret: SECRET.into(), origins: vec![PAGE.into()] }).unwrap();
    let base = listen(mcp.router()).await;
    (dir, format!("{base}/mcp"), base)
}

async fn person(dir: &str, name: &str) -> Client {
    let c = Client::builder().cookie_store(true).redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let r = c.post(format!("{dir}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    c
}

/// Signs `c` in for `resource` with `scope`, as an MCP client does: the tokens.
async fn sign_in(c: &Client, dir: &str, resource: &str, scope: &str) -> Value {
    let challenge = B64.encode(Sha256::digest(VERIFIER.as_bytes()));
    let r = c
        .get(format!("{dir}/auth/oauth/authorize"))
        .query(&[
            ("response_type", "code"),
            ("client_id", CLIENT),
            ("redirect_uri", REDIRECT),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("scope", scope),
            ("state", "s"),
            ("resource", resource),
        ])
        .send()
        .await
        .unwrap();
    let to = url::Url::parse(r.headers()["location"].to_str().unwrap()).unwrap();
    let code = to.query_pairs().find(|(k, _)| k == "code").unwrap().1.into_owned();
    let r = Client::new()
        .post(format!("{dir}/api/oauth/token"))
        .form(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("client_id", CLIENT), ("code_verifier", VERIFIER)])
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    r.json().await.unwrap()
}

/// One request, as an older client sends it: (status, headers, body).
async fn legacy(endpoint: &str, token: &str, body: Value) -> (u16, reqwest::header::HeaderMap, Value) {
    let r = Client::new()
        .post(endpoint)
        .bearer_auth(token)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .json(&body)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.headers().clone(), r.json().await.unwrap_or(Value::Null))
}

/// One 2026-07-28 request, with its headers and `_meta`; `headers` replaces them.
async fn modern(endpoint: &str, token: &str, id: u64, method: &str, mut params: Value, headers: &[(&str, &str)]) -> (u16, reqwest::header::HeaderMap, Value) {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let name = params["name"].as_str().unwrap_or_default().to_string();
    let mut r = Client::new()
        .post(endpoint)
        .bearer_auth(token)
        .header("accept", "application/json, text/event-stream")
        .json(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
    let mut sent: Vec<(&str, String)> = vec![("mcp-protocol-version", "2026-07-28".into()), ("mcp-method", method.into())];
    if method == "tools/call" {
        sent.push(("mcp-name", name));
    }
    for (k, v) in headers {
        sent.retain(|(sk, _)| sk != k);
        sent.push((k, v.to_string()));
    }
    for (k, v) in sent {
        r = r.header(k, v);
    }
    let r = r.send().await.unwrap();
    (r.status().as_u16(), r.headers().clone(), r.json().await.unwrap_or(Value::Null))
}

fn www(h: &reqwest::header::HeaderMap) -> String {
    h.get("www-authenticate").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default()
}

#[tokio::test]
async fn a_client_signs_in_and_reads() {
    let (dir, endpoint, base) = serve().await;
    // no token: the challenge names the metadata, which names the directory
    let r = Client::new().post(&endpoint).json(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    let challenge = www(r.headers());
    let meta_url = "https://mcp.example.test/.well-known/oauth-protected-resource/mcp";
    assert!(challenge.starts_with(&format!("Bearer resource_metadata=\"{meta_url}\"")), "{challenge}");
    assert!(challenge.contains(&format!("scope=\"{ALL}\"")), "{challenge}");
    for path in ["/.well-known/oauth-protected-resource/mcp", "/.well-known/oauth-protected-resource"] {
        let meta: Value = reqwest::get(format!("{base}{path}")).await.unwrap().json().await.unwrap();
        assert_eq!(meta["resource"], MCP);
        assert_eq!(meta["authorization_servers"], json!([ISSUER]));
        assert_eq!(meta["scopes_supported"], json!(ALL.split(' ').collect::<Vec<_>>()));
    }
    let auth: Value = reqwest::get(format!("{dir}/.well-known/oauth-authorization-server")).await.unwrap().json().await.unwrap();
    assert_eq!(auth["authorization_endpoint"], format!("{ISSUER}/auth/oauth/authorize"));

    let ann = person(&dir, "Ann").await;
    let ws = ann.post(format!("{dir}/api/workspaces")).json(&json!({"name": "Studio"})).send().await.unwrap().json::<Value>().await.unwrap()["urn"].as_str().unwrap().to_string();
    let mild = json!({"violence": "none", "scary": "none", "crude_humour": false, "user_chat": false, "user_content": false, "scripts": false});
    for (title, visibility) in [("Inside", "internal"), ("Open", "public")] {
        let r = ann.post(format!("{dir}/api/workspaces/{ws}/listings")).json(&json!({"kind": "world", "title": title, "summary": "a place", "visibility": visibility, "answers": mild})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
    }
    let t = sign_in(&ann, &dir, MCP, ALL).await;
    let at = t["access_token"].as_str().unwrap();

    // an older client: initialize, then the tools; no session is made
    let (st, h, v) = legacy(&endpoint, at, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(v["result"]["serverInfo"]["name"], "vox-mcp");
    assert!(h.get("mcp-session-id").is_none());
    let (st, _, _) = legacy(&endpoint, at, json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await;
    assert_eq!(st, 202);
    let (_, _, v) = legacy(&endpoint, at, json!({"jsonrpc": "2.0", "id": "two", "method": "tools/list"})).await;
    assert_eq!(v["id"], "two");
    let names: Vec<&str> = v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["whoami", "my_workspaces", "browse_listings", "my_support_bundles", "support_bundle", "delete_support_bundle"]);
    assert!(v["result"].get("resultType").is_none(), "{v}");
    let (_, _, v) = legacy(&endpoint, at, json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "whoami", "arguments": {}}})).await;
    assert_eq!(v["result"]["isError"], false, "{v}");
    assert_eq!(v["result"]["structuredContent"]["name"], "Ann");
    let text: Value = serde_json::from_str(v["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, v["result"]["structuredContent"]);

    // a 2026-07-28 client: discover, then the tools, each result complete
    let (st, _, v) = modern(&endpoint, at, 1, "server/discover", json!({}), &[]).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["result"]["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(v["result"]["resultType"], "complete");
    assert_eq!(v["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "vox-mcp");
    let (_, _, v) = modern(&endpoint, at, 2, "tools/list", json!({}), &[]).await;
    assert_eq!(v["result"]["tools"].as_array().unwrap().len(), 6);
    assert_eq!((v["result"]["cacheScope"].as_str(), v["result"]["ttlMs"].is_u64()), (Some("public"), true));
    let (_, _, v) = modern(&endpoint, at, 3, "tools/call", json!({"name": "my_workspaces"}), &[]).await;
    let mine = &v["result"]["structuredContent"]["workspaces"];
    assert!(mine.as_array().unwrap().iter().any(|w| w["urn"] == ws.as_str()), "{v}");
    let (_, _, v) = modern(&endpoint, at, 4, "tools/call", json!({"name": "browse_listings", "arguments": {"kind": "world", "limit": 10}}), &[]).await;
    let titles: Vec<&str> = v["result"]["structuredContent"]["listings"].as_array().unwrap().iter().map(|l| l["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Open"], "browsing shows what the person may see, as the site does");
    // wrong arguments go back to the model to correct
    for args in [json!({"kind": "planet"}), json!({"limit": 0}), json!({"limit": 1.5}), json!({"everything": true})] {
        let (_, _, v) = modern(&endpoint, at, 5, "tools/call", json!({"name": "browse_listings", "arguments": args}), &[]).await;
        assert_eq!(v["result"]["isError"], true, "{args}: {v}");
    }
    let (_, _, v) = modern(&endpoint, at, 6, "tools/call", json!({"name": "delete_everything"}), &[]).await;
    assert_eq!((v["id"].as_u64(), v["error"]["code"].as_i64()), (Some(6), Some(-32602)), "{v}");
    let (_, _, v) = modern(&endpoint, at, 7, "resources/list", json!({}), &[]).await;
    assert_eq!(v["error"]["code"], -32601);
}

#[tokio::test]
async fn modern_requests_must_agree_with_their_headers() {
    let (dir, endpoint, _) = serve().await;
    let bo = person(&dir, "Bo Peep").await;
    let at = sign_in(&bo, &dir, MCP, ALL).await["access_token"].as_str().unwrap().to_string();
    for headers in [
        vec![("mcp-protocol-version", "2025-11-25")],
        vec![("mcp-method", "tools/list")],
        vec![("mcp-name", "my_workspaces")],
    ] {
        let (st, _, v) = modern(&endpoint, &at, 1, "tools/call", json!({"name": "whoami"}), &headers).await;
        assert_eq!((st, v["error"]["code"].as_i64()), (400, Some(-32020)), "{headers:?}: {v}");
    }
    // a version it doesn't speak: told which it does
    let r = Client::new()
        .post(&endpoint)
        .bearer_auth(&at)
        .header("mcp-protocol-version", "2099-01-01")
        .header("mcp-method", "tools/list")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2099-01-01"}}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 400);
    let v: Value = r.json().await.unwrap();
    assert_eq!(v["error"]["code"], -32022);
    assert_eq!(v["error"]["data"]["requested"], "2099-01-01");
    assert!(v["error"]["data"]["supported"].as_array().unwrap().contains(&json!("2026-07-28")));
    // an older client naming a version it doesn't speak
    let r = Client::new().post(&endpoint).bearer_auth(&at).header("mcp-protocol-version", "2024-11-05").json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 400);
    // batches and responses aren't taken
    for body in [json!([{"jsonrpc": "2.0", "id": 1, "method": "ping"}]), json!({"jsonrpc": "2.0", "id": 1, "result": {}})] {
        let r = Client::new().post(&endpoint).bearer_auth(&at).json(&body).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 400, "{body}");
    }
}

#[tokio::test]
async fn scopes_sign_outs_and_other_tokens_are_challenged() {
    let (dir, endpoint, _) = serve().await;
    let cy = person(&dir, "Cyd").await;
    let t = sign_in(&cy, &dir, MCP, "vox:profile").await;
    let at = t["access_token"].as_str().unwrap();
    let (_, _, v) = modern(&endpoint, at, 1, "tools/call", json!({"name": "whoami"}), &[]).await;
    assert_eq!(v["result"]["structuredContent"]["name"], "Cyd");
    // a tool past the token's scope: 403, asking for what it has and what it needs
    let (st, h, _) = modern(&endpoint, at, 2, "tools/call", json!({"name": "my_workspaces"}), &[]).await;
    assert_eq!(st, 403);
    let c = www(&h);
    assert!(c.contains("error=\"insufficient_scope\"") && c.contains("scope=\"vox:profile vox:workspaces.read\""), "{c}");
    // a token for another API: refused here, though the directory signed it
    let other = sign_in(&cy, &dir, OTHER, "vox:profile").await;
    let (st, h, _) = legacy(&endpoint, other["access_token"].as_str().unwrap(), json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).await;
    assert_eq!(st, 401);
    assert!(www(&h).contains("error=\"invalid_token\""));
    let (st, _, _) = legacy(&endpoint, "not.a.token", json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).await;
    assert_eq!(st, 401);
    // signing the app out on /apps: the next call is refused, though the token hasn't expired
    let r = cy.post(format!("{dir}/api/me/apps/sign-out")).json(&json!({ "client_id": CLIENT })).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let (st, h, _) = modern(&endpoint, at, 3, "tools/call", json!({"name": "whoami"}), &[]).await;
    assert_eq!(st, 401);
    assert!(www(&h).contains("error=\"invalid_token\""));
}

#[tokio::test]
async fn web_pages_and_other_methods() {
    let (dir, endpoint, _) = serve().await;
    let di = person(&dir, "Dido").await;
    let at = sign_in(&di, &dir, MCP, ALL).await["access_token"].as_str().unwrap().to_string();
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    let from = |origin: &'static str| Client::new().post(&endpoint).bearer_auth(&at).header("origin", origin).json(&ping).send();
    assert_eq!(from("https://evil.example").await.unwrap().status().as_u16(), 403);
    assert_eq!(from(PAGE).await.unwrap().status().as_u16(), 200);
    for method in [reqwest::Method::GET, reqwest::Method::DELETE] {
        let r = Client::new().request(method, &endpoint).bearer_auth(&at).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 405);
        assert_eq!(r.headers()["allow"], "POST");
    }
    let r = Client::new().post(&endpoint).bearer_auth(&at).header("content-type", "application/json").body("{nope").send().await.unwrap();
    assert_eq!(r.status().as_u16(), 400);
}

/// One body sent as it is written, with a token: (status, answer).
async fn raw(endpoint: &str, token: &str, content_type: Option<&str>, body: impl Into<reqwest::Body>) -> (u16, Value) {
    let mut r = Client::new().post(endpoint).bearer_auth(token).body(body);
    if let Some(c) = content_type {
        r = r.header("content-type", c);
    }
    let r = r.send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_messages_shape_is_checked() {
    let (dir, endpoint, _) = serve().await;
    let ed = person(&dir, "Edda").await;
    let at = sign_in(&ed, &dir, MCP, ALL).await["access_token"].as_str().unwrap().to_string();
    let json = Some("application/json");

    // a member named twice, or one JSON-RPC doesn't name: refused, never read as the last one
    for body in [
        r#"{"jsonrpc":"2.0","id":1,"method":"ping","method":"tools/call"}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"whoami"},"params":{"name":"my_workspaces"}}"#,
        r#"{"jsonrpc":"2.0","id":1,"id":2,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"ping","extra":true}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"ping","Params":{}}"#,
    ] {
        let (st, v) = raw(&endpoint, &at, json, body).await;
        assert_eq!((st, v["error"]["code"].as_i64(), &v["id"]), (400, Some(-32600), &Value::Null), "{body}: {v}");
    }

    // ids: an integer or a short string; any other is refused and not sent back
    let long = "i".repeat(129);
    for id in [json!(long), json!({"a": 1}), json!([1]), json!(true), json!(1.5), Value::Null] {
        let body = json!({"jsonrpc": "2.0", "id": id, "method": "ping"}).to_string();
        let r = Client::new().post(&endpoint).bearer_auth(&at).header("content-type", "application/json").body(body.clone()).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 400, "{body}");
        let text = r.text().await.unwrap();
        assert!(!text.contains(&long), "an id too long is not echoed");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((v["error"]["code"].as_i64(), &v["id"]), (Some(-32600), &Value::Null), "{body}: {v}");
    }
    let most = "i".repeat(128);
    let (st, v) = raw(&endpoint, &at, json, json!({"jsonrpc": "2.0", "id": most, "method": "ping"}).to_string()).await;
    assert_eq!((st, v["id"].as_str()), (200, Some(most.as_str())), "{v}");

    // a _meta that isn't an object is refused, not taken for an older client's request
    for meta in [json!("2026-07-28"), json!(["io.modelcontextprotocol/protocolVersion"]), json!(7), Value::Null] {
        let body = json!({"jsonrpc": "2.0", "id": 5, "method": "tools/list", "params": {"_meta": meta}}).to_string();
        let (st, v) = raw(&endpoint, &at, json, body.clone()).await;
        assert_eq!((st, v["error"]["code"].as_i64(), v["id"].as_u64()), (200, Some(-32602), Some(5)), "{body}: {v}");
    }
    // params that aren't an object, or nest too deeply
    let (_, v) = raw(&endpoint, &at, json, r#"{"jsonrpc":"2.0","id":6,"method":"ping","params":[1]}"#).await;
    assert_eq!(v["error"]["code"], -32602);
    let deep = format!(r#"{{"jsonrpc":"2.0","id":6,"method":"ping","params":{{"a":{}{}}}}}"#, "[".repeat(40), "]".repeat(40));
    let (_, v) = raw(&endpoint, &at, json, deep).await;
    assert_eq!(v["error"]["code"], -32602);
    // a method name no client of ours sends
    let (st, v) = raw(&endpoint, &at, json, json!({"jsonrpc": "2.0", "id": 7, "method": "m".repeat(65)}).to_string()).await;
    assert_eq!((st, v["error"]["code"].as_i64()), (400, Some(-32600)), "{v}");
}

#[tokio::test]
async fn the_content_type_and_length_are_checked() {
    let (dir, endpoint, _) = serve().await;
    let fay = person(&dir, "Fay").await;
    let at = sign_in(&fay, &dir, MCP, ALL).await["access_token"].as_str().unwrap().to_string();
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    for ok in ["application/json", "application/json; charset=utf-8", "Application/JSON;charset=UTF-8"] {
        let (st, v) = raw(&endpoint, &at, Some(ok), ping).await;
        assert_eq!((st, v["id"].as_u64()), (200, Some(1)), "{ok}: {v}");
    }
    // a body in another format (a page's form among them), or none named, isn't read
    for bad in [Some("text/plain"), Some("application/x-www-form-urlencoded"), Some("application/json-seq"), Some("text/json"), Some("application/jsonx; application/json"), None] {
        let (st, v) = raw(&endpoint, &at, bad, ping).await;
        assert_eq!((st, v["error"]["code"].as_i64()), (415, Some(-32600)), "{bad:?}: {v}");
    }
    // the longest body read is 64 KiB (rpc::BODY_MOST): that long is answered, a byte more is not
    const BODY_MOST: usize = 64 * 1024;
    let padded = |len: usize| format!("{ping}{}", " ".repeat(len - ping.len()));
    let (st, v) = raw(&endpoint, &at, Some("application/json"), padded(BODY_MOST)).await;
    assert_eq!((st, v["id"].as_u64()), (200, Some(1)), "{v}");
    let (st, _) = raw(&endpoint, &at, Some("application/json"), padded(BODY_MOST + 1)).await;
    assert_eq!(st, 413);
    // one that is a real message all the way through, its arguments too long
    let big = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "browse_listings", "arguments": {"kind": "w".repeat(BODY_MOST)}}}).to_string();
    let (st, _) = raw(&endpoint, &at, Some("application/json"), big).await;
    assert_eq!(st, 413);
    // and with no token it is still not read
    let r = Client::new().post(&endpoint).header("content-type", "application/json").body(padded(BODY_MOST + 1)).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 413);
}

#[test]
fn settings_are_checked() {
    let ok = Config { resource: MCP.into(), issuer: ISSUER.into(), directory: "http://127.0.0.1:7700".into(), bundles: "http://127.0.0.1:7700".into(), secret: SECRET.into(), origins: vec![] };
    assert!(Mcp::new(ok.clone()).is_ok());
    for (bad, says) in [
        (Config { secret: "short".into(), ..ok.clone() }, "at least 32"),
        (Config { resource: "http://mcp.example.test/mcp".into(), ..ok.clone() }, "https"),
        (Config { resource: "https://mcp.example.test".into(), ..ok.clone() }, "needs a path"),
        (Config { resource: "https://mcp.example.test/mcp#x".into(), ..ok.clone() }, "https"),
        (Config { directory: "http://directory.example.test".into(), ..ok.clone() }, "https"),
        (Config { issuer: "nope".into(), ..ok.clone() }, "isn't a URL"),
    ] {
        let e = Mcp::new(bad).err().unwrap();
        assert!(e.contains(says), "{e}");
        assert!(!e.contains(SECRET), "{e}");
    }
}

/// The Worker, as far as the bundle routes go: a bundle is served or deleted only for a grant the
/// directory accepts (`/api/support/grant`), as `apps/edge` does.
async fn stand_in_worker(dir: String, bytes: Vec<u8>, deleted: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> String {
    use axum::extract::Path;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::get;
    let check = move |dir: String, h: HeaderMap, id: String, action: &'static str| async move {
        let grant = h.get("x-support-grant").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let r = Client::new().post(format!("{dir}/api/support/grant")).json(&json!({"grant": grant, "id": id, "action": action})).send().await.unwrap();
        r.status().as_u16() == 200
    };
    let (d1, d2) = (dir.clone(), dir);
    let app = axum::Router::new().route(
        "/api/support/{id}",
        get(move |Path(id): Path<String>, h: HeaderMap| {
            let (check, d, bytes) = (check.clone(), d1.clone(), bytes.clone());
            async move { if check(d, h, id, "get").await { (StatusCode::OK, bytes) } else { (StatusCode::FORBIDDEN, vec![]) } }
        })
        .delete(move |Path(id): Path<String>, h: HeaderMap| {
            let (check, d, deleted) = (check.clone(), d2.clone(), deleted.clone());
            async move {
                if check(d, h, id.clone(), "delete").await {
                    deleted.lock().unwrap().push(id);
                    StatusCode::OK
                } else {
                    StatusCode::FORBIDDEN
                }
            }
        }),
    );
    listen(app).await
}

fn a_bundle() -> Vec<u8> {
    use vox_support::bundle::{Input, build};
    use vox_support::manifest::{Build, LastExit, Machine, Manifest};
    let manifest = Manifest {
        schema: 1,
        made: 1_800_000_000,
        build: Build { version: "0.8.2".into(), commit: "abcdef1".into(), protocol: 20, target: "x86_64-unknown-linux-gnu".into(), profile: "release".into(), steam: true },
        machine: Machine { os: "linux".into(), arch: "x86_64".into(), cpus: 8, os_version: "SteamOS".into(), ram_mb: Some(15_000), locale: "en".into() },
        last_exit: LastExit::Clean,
        started: None,
    };
    let input = Input { manifest, crashes: vec![], log: Some("one\ntwo\nthree\n".into()), log_prev: None, homes: Default::default(), perf: None, capture: None, journal: None };
    build(&input).unwrap()
}

#[tokio::test]
async fn a_person_lists_reads_and_deletes_their_own_support_bundles() {
    let deleted = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let d = Directory::open(dir_config()).unwrap();
    let agent = OAuthClient { client_id: CLIENT.into(), name: "Test agent".into(), redirect_uris: vec![REDIRECT.into()], scopes: ALL.split(' ').map(String::from).collect(), session: false };
    d.set_oauth(ISSUER, vec![agent], vec![MCP.into()]).unwrap();
    let hash: String = Sha256::digest(SECRET.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    d.set_oauth_introspect(&json!({ MCP: hash }).to_string()).unwrap();
    let dir = listen(d.router()).await;
    let store = stand_in_worker(dir.clone(), a_bundle(), deleted.clone()).await;
    let mcp = Mcp::new(Config { resource: MCP.into(), issuer: ISSUER.into(), directory: dir.clone(), bundles: store, secret: SECRET.into(), origins: vec![] }).unwrap();
    let endpoint = format!("{}/mcp", listen(mcp.router()).await);

    // Ann sends a bundle while signed in; Bo sends one too; a guest's is tied to nobody
    let ann = person(&dir, "Ann").await;
    let bo = person(&dir, "Bobby").await;
    let admit = |c: Client| {
        let dir = dir.clone();
        async move { c.post(format!("{dir}/api/support/admit")).json(&json!({"size": 1000})).send().await.unwrap().json::<Value>().await.unwrap() }
    };
    let mine = admit(ann.clone()).await["id"].as_str().unwrap().to_string();
    let theirs = admit(bo.clone()).await["id"].as_str().unwrap().to_string();
    let guest = Client::new().post(format!("{dir}/api/support/admit")).json(&json!({"size": 1000})).send().await.unwrap().json::<Value>().await.unwrap();
    assert!(guest["id"].is_string());

    let at = sign_in(&ann, &dir, MCP, ALL).await["access_token"].as_str().unwrap().to_string();
    let tool = |id: u64, name: &str, args: Value| {
        let (endpoint, at, name) = (endpoint.clone(), at.clone(), name.to_string());
        async move { modern(&endpoint, &at, id, "tools/call", json!({"name": name, "arguments": args}), &[]).await.2 }
    };
    // the list holds Ann's own bundle and nobody else's
    let v = tool(1, "my_support_bundles", json!({})).await;
    let ids: Vec<&str> = v["result"]["structuredContent"]["bundles"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [mine.as_str()], "{v}");
    // reading one analyses it
    let v = tool(2, "support_bundle", json!({"id": mine})).await;
    assert_eq!(v["result"]["isError"], false, "{v}");
    let a = &v["result"]["structuredContent"];
    assert_eq!(a["manifest"]["machine"]["os_version"], "SteamOS");
    assert!(a["log_tail"].as_str().unwrap().contains("three"), "{a}");
    let v = tool(3, "support_bundle", json!({"id": mine, "file": "log.txt"})).await;
    assert!(v["result"]["structuredContent"]["text"].as_str().unwrap().contains("two"), "{v}");
    // someone else's bundle, a made-up id and a bad file are refused or told apart
    let v = tool(4, "support_bundle", json!({"id": theirs})).await;
    assert_eq!(v["result"]["isError"], true, "{v}");
    let v = tool(5, "support_bundle", json!({"id": "not-an-id"})).await;
    assert_eq!(v["result"]["isError"], true, "{v}");
    let v = tool(6, "support_bundle", json!({"id": mine, "file": "../etc/passwd"})).await;
    assert_eq!(v["result"]["isError"], true, "{v}");
    let v = tool(7, "delete_support_bundle", json!({"id": theirs})).await;
    assert_eq!(v["result"]["isError"], true, "{v}");
    assert!(deleted.lock().unwrap().is_empty());
    // a read-only token can't delete: it is challenged for the scope
    let ro = sign_in(&ann, &dir, MCP, "vox:support.read").await["access_token"].as_str().unwrap().to_string();
    let (st, h, _) = modern(&endpoint, &ro, 8, "tools/call", json!({"name": "delete_support_bundle", "arguments": {"id": mine}}), &[]).await;
    assert_eq!(st, 403);
    assert!(www(&h).contains("vox:support.delete"), "{}", www(&h));
    // deleting her own removes its bytes and its record
    let v = tool(9, "delete_support_bundle", json!({"id": mine})).await;
    assert_eq!(v["result"]["isError"], false, "{v}");
    assert_eq!(*deleted.lock().unwrap(), vec![mine.clone()]);
    let v = tool(10, "my_support_bundles", json!({})).await;
    assert_eq!(v["result"]["structuredContent"]["bundles"], json!([]), "{v}");
}
