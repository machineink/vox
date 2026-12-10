//! Sessions (ADR 0013, C4): a world's snapshot pinned to a release, a session of it launched on the
//! host, joined with a ticket by whom its visibility lets in, listed, limited, and over once the host
//! has let it go.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use reqwest::Client;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

const SECRET: &str = "world-secret";
/// What the stand-in host pins: the yard's latest snapshot.
const ROOT: &str = "0123456789abcdef0123456789abcdef";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn db_file() -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("vox-sessions-{}-{stamp}.db", std::process::id()))
}

/// What the stand-in host was asked, and the sessions it holds.
#[derive(Default)]
struct Host {
    pins: Vec<Value>,
    made: Vec<Value>,
    held: HashMap<String, Value>,
}

/// A stand-in vox-host: pins the yard (only), and makes and holds sessions of a pinned root.
async fn host() -> (String, Arc<Mutex<Host>>) {
    use axum::{Json, http::HeaderMap, http::StatusCode, routing::post};
    let state = Arc::new(Mutex::new(Host::default()));
    let (s1, s2) = (state.clone(), state.clone());
    let app = axum::Router::new()
        .route(
            "/api/host/release",
            post(move |h: HeaderMap, Json(v): Json<Value>| {
                let s = s1.clone();
                async move {
                    assert_eq!(h.get("authorization").unwrap(), &format!("Bearer {SECRET}"));
                    s.lock().unwrap().pins.push(v.clone());
                    if v["world"] != "yard" || !(v["root"].is_null() || v["root"] == ROOT) {
                        return (StatusCode::NOT_FOUND, Json(json!({})));
                    }
                    (StatusCode::OK, Json(json!({ "world": "yard", "root": ROOT, "snapshot": "000000000001-00000001", "taken_at": 1 })))
                }
            }),
        )
        .route(
            "/api/host/instance",
            post(move |h: HeaderMap, Json(v): Json<Value>| {
                let s = s2.clone();
                async move {
                    assert_eq!(h.get("authorization").unwrap(), &format!("Bearer {SECRET}"));
                    let mut s = s.lock().unwrap();
                    let id = v["id"].as_str().unwrap().to_string();
                    if s.held.contains_key(&id) {
                        return StatusCode::OK;
                    }
                    if v["make"] == false {
                        return StatusCode::GONE;
                    }
                    assert_eq!((v["world"].as_str(), v["release"].as_str()), (Some("yard"), Some(ROOT)));
                    s.made.push(v.clone());
                    s.held.insert(id, v);
                    StatusCode::OK
                }
            }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, state)
}

async fn serve(db: PathBuf, host: String) -> String {
    let w = |id: &str, name: &str, port: u16| WorldInfo { id: id.into(), name: name.into(), url: format!("/w/{port}/ws"), about: String::new() };
    let cfg = Config {
        db,
        key: auth::key_from_seed([7; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![w("void", "The Void", 7780), w("yard", "The Yard", 7781), w("sea", "The Sea", 7783)],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Default::default(),
        world_secret: Some(SECRET.into()),
        report_every: 0,
        instance_host: Some(host),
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
    /// The URNs of the sessions this person may join.
    async fn sessions(&self) -> Vec<String> {
        let (st, v) = self.get("/api/sessions").await;
        assert_eq!(st, 200, "{v}");
        v["sessions"].as_array().unwrap().iter().map(|s| s["urn"].as_str().unwrap().to_string()).collect()
    }
}

/// A world release of `ws` with a placeholder snapshot, as a content manager makes one.
async fn world_draft(p: &P, ws: &str) -> String {
    let answers = json!({"violence": "none", "scary": "none", "crude_humour": false, "user_chat": false, "user_content": false, "scripts": false});
    let (st, l) = p.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": "world", "title": "Yard Games", "visibility": "public", "answers": answers})).await;
    assert_eq!(st, 200, "{l}");
    let (st, r) = p.post(&format!("/api/listings/{}/releases", l["urn"].as_str().unwrap()), json!({"content": "ab".repeat(16)})).await;
    assert_eq!(st, 200, "{r}");
    r["urn"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn sessions_of_a_pinned_release() {
    let (host_url, host) = host().await;
    let db = db_file();
    let base = serve(db.clone(), host_url).await;
    let (ann, bob, cyd) = (P::new(&base, "Ann").await, P::new(&base, "Bob").await, P::new(&base, "Cyd").await);
    let (st, ws) = ann.post("/api/workspaces", json!({"name": "Ann Games"})).await;
    assert_eq!(st, 200, "{ws}");
    let ws = ws["urn"].as_str().unwrap().to_string();
    let release = world_draft(&ann, &ws).await;

    // a draft isn't played
    assert_eq!(ann.post("/api/sessions", json!({"release": release})).await.0, 409);
    // pinned: by its content manager, to one of the directory's worlds, that the workspace owns
    assert_eq!(bob.post(&format!("/api/releases/{release}/pin"), json!({"world": "yard"})).await.0, 404);
    assert_eq!(ann.post(&format!("/api/releases/{release}/pin"), json!({"world": "atlas-earth-0-0"})).await.0, 400);
    assert_eq!(ann.post(&format!("/api/releases/{release}/pin"), json!({"world": "yard"})).await.0, 403);
    let c = Connection::open(&db).unwrap();
    c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    for world in ["yard", "sea"] {
        c.execute("INSERT INTO world_workspaces (world, workspace) SELECT ?1, id FROM workspaces WHERE name = 'Ann Games'", params![world]).unwrap();
    }
    // a world the host has no snapshot of
    assert_eq!(ann.post(&format!("/api/releases/{release}/pin"), json!({"world": "sea"})).await.0, 404);
    let (st, pinned) = ann.post(&format!("/api/releases/{release}/pin"), json!({"world": "yard"})).await;
    assert_eq!(st, 200, "{pinned}");
    assert_eq!(pinned["content"], ROOT);
    assert_eq!(ann.get(&format!("/api/releases/{release}")).await.1["content"], ROOT, "the draft's content is the pinned root");
    assert_eq!(ann.post(&format!("/api/releases/{release}/submit"), json!({})).await.0, 200);
    // submitted, it is pinned for good
    assert_eq!(ann.post(&format!("/api/releases/{release}/pin"), json!({"world": "yard"})).await.0, 409);

    // launched: a visibility it knows, a sane capacity, a crew of the launcher's
    assert_eq!(ann.post("/api/sessions", json!({"release": release, "visibility": "public"})).await.0, 400);
    assert_eq!(ann.post("/api/sessions", json!({"release": release, "capacity": 0})).await.0, 400);
    assert_eq!(ann.post("/api/sessions", json!({"release": release, "visibility": "crew", "crew": 99})).await.0, 400);
    assert_eq!(ann.post("/api/sessions", json!({"release": release, "visibility": "friends", "crew": 1})).await.0, 400);
    let (st, s) = ann.post("/api/sessions", json!({"release": release, "visibility": "friends", "capacity": 4})).await;
    assert_eq!(st, 200, "{s}");
    let session = s["urn"].as_str().unwrap().to_string();
    assert_eq!((s["mine"].as_bool(), s["capacity"].as_i64(), s["owner"].as_str(), s["title"].as_str()), (Some(true), Some(4), Some("Ann"), Some("Yard Games")));
    let made = host.lock().unwrap().made.clone();
    assert_eq!(made.len(), 1);
    let world = made[0]["id"].as_str().unwrap().to_string();
    assert!(world.starts_with("yard-") && world.len() == "yard-".len() + 12, "{world}");
    assert_eq!((made[0]["players"].as_i64(), made[0]["minutes"].as_i64()), (Some(4), Some(240)));
    // the host was asked to pin it again first (a restarted host has lost its pins)
    assert_eq!(host.lock().unwrap().pins.last().unwrap()["root"], ROOT);
    // one session at a time while content is free
    assert_eq!(ann.post("/api/sessions", json!({"release": release})).await.0, 403);

    // joined: the launcher gets a ticket for that world alone
    let key = auth::key_from_seed([7; 32]).verifying_key();
    let (st, j) = ann.post(&format!("/api/sessions/{session}/join"), json!({})).await;
    assert_eq!(st, 200, "{j}");
    assert_eq!((j["world"].as_str(), j["url"].as_str()), (Some(world.as_str()), Some(format!("/w/{world}/ws").as_str())));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let t = auth::verify_ticket(j["ticket"].as_str().unwrap(), &key, &world, now).unwrap();
    assert_eq!(t.claims.account, ann.id);
    assert!(auth::verify_ticket(j["ticket"].as_str().unwrap(), &key, "yard", now).is_err());
    // the session's world is a world of this directory: it reports like one
    let report = |w: &str| Client::new().post(format!("{base}/api/world/report")).bearer_auth(SECRET).json(&json!({ "world": w, "level": w, "spawn": [0.5, 1.0, 0.5], "players": [] })).send();
    assert_eq!(report(&world).await.unwrap().status().as_u16(), 200);
    assert_eq!(report("yard-000000000000").await.unwrap().status().as_u16(), 400);

    // a friends' session: not for Bob until they are friends, and never for Cyd
    assert_eq!(bob.post(&format!("/api/sessions/{session}/join"), json!({})).await.0, 404);
    assert!(bob.sessions().await.is_empty());
    ann.post("/api/friends", json!({"name": "Bob"})).await;
    assert_eq!(bob.post("/api/friends/answer", json!({"name": "Ann", "accept": true})).await.0, 200);
    assert_eq!(bob.sessions().await, [session.as_str()]);
    let (st, j) = bob.post(&format!("/api/sessions/{session}/join"), json!({})).await;
    assert_eq!(st, 200, "{j}");
    assert_eq!(auth::verify_ticket(j["ticket"].as_str().unwrap(), &key, &world, now).unwrap().claims.account, bob.id);
    assert_eq!(cyd.post(&format!("/api/sessions/{session}/join"), json!({})).await.0, 404);
    assert!(cyd.sessions().await.is_empty());
    assert_eq!(ann.sessions().await, [session.as_str()]);

    // the host lets it go (empty a while): it's over, and it frees the launcher's slot
    host.lock().unwrap().held.clear();
    assert_eq!(bob.post(&format!("/api/sessions/{session}/join"), json!({})).await.0, 410);
    assert!(ann.sessions().await.is_empty());
    let (st, s2) = ann.post("/api/sessions", json!({"release": release, "visibility": "invite"})).await;
    assert_eq!(st, 200, "{s2}");
    // an invite-only session is the launcher's and whom they invite by link (C5)
    let s2 = s2["urn"].as_str().unwrap();
    assert_eq!(bob.post(&format!("/api/sessions/{s2}/join"), json!({})).await.0, 404);
    assert!(bob.sessions().await.is_empty());
    assert_eq!(bob.post("/api/invites", json!({"kind": "session", "target": s2})).await.0, 404, "only its launcher invites");
    let (st, inv) = ann.post("/api/invites", json!({"kind": "session", "target": s2, "uses": 1, "days": 30})).await;
    assert_eq!(st, 200, "{inv}");
    assert!(inv["expires"].as_i64().unwrap() <= now as i64 + 4 * 3600 + 5, "a session's link ends with it: {inv}");
    let token = inv["link"].as_str().unwrap().trim_start_matches("/i/").to_string();
    // signed out, the link names the world by its public listing's title
    let look: Value = Client::new().get(format!("{base}/api/invites/{token}")).send().await.unwrap().json().await.unwrap();
    assert_eq!((look["kind"].as_str(), look["name"].as_str(), look["inviter"].as_str()), (Some("session"), Some("Yard Games"), Some("Ann")));
    // accepted: Bob is let in, with his ticket in the answer, and sees it listed
    let (st, acc) = bob.post(&format!("/api/invites/{token}/accept"), json!({})).await;
    assert_eq!(st, 200, "{acc}");
    let world2 = acc["join"]["world"].as_str().unwrap().to_string();
    assert_eq!(auth::verify_ticket(acc["join"]["ticket"].as_str().unwrap(), &key, &world2, now).unwrap().claims.account, bob.id);
    assert_eq!(bob.sessions().await, [s2]);
    assert_eq!(bob.post(&format!("/api/sessions/{s2}/join"), json!({})).await.0, 200);
    // its one use is spent: Cyd isn't let in
    assert_eq!(cyd.post(&format!("/api/invites/{token}/accept"), json!({})).await.0, 410);
    assert_eq!(cyd.post(&format!("/api/sessions/{s2}/join"), json!({})).await.0, 404);
    let _ = std::fs::remove_file(db);
}

#[tokio::test]
async fn a_crew_session_is_for_its_crew() {
    let (host_url, _host) = host().await;
    let db = db_file();
    let base = serve(db.clone(), host_url).await;
    let (ann, bob, cyd) = (P::new(&base, "Ann").await, P::new(&base, "Bob").await, P::new(&base, "Cyd").await);
    let (_, ws) = ann.post("/api/workspaces", json!({"name": "Ann Games"})).await;
    let release = world_draft(&ann, ws["urn"].as_str().unwrap()).await;
    let c = Connection::open(&db).unwrap();
    c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    c.execute("INSERT INTO world_workspaces (world, workspace) SELECT 'yard', id FROM workspaces WHERE name = 'Ann Games'", []).unwrap();
    assert_eq!(ann.post(&format!("/api/releases/{release}/pin"), json!({"world": "yard"})).await.0, 200);
    assert_eq!(ann.post(&format!("/api/releases/{release}/submit"), json!({})).await.0, 200);
    // Ann's crew, with Bob in it; Cyd is Ann's friend but not in the crew
    ann.post("/api/friends", json!({"name": "Bob"})).await;
    assert_eq!(bob.post("/api/friends/answer", json!({"name": "Ann", "accept": true})).await.0, 200);
    ann.post("/api/friends", json!({"name": "Cyd"})).await;
    assert_eq!(cyd.post("/api/friends/answer", json!({"name": "Ann", "accept": true})).await.0, 200);
    let (_, crew) = ann.post("/api/crews", json!({"kind": "party", "name": "Night Owls"})).await;
    assert_eq!(ann.post("/api/crews/invite", json!({"crew": crew["id"], "name": "Bob"})).await.0, 200);
    assert_eq!(bob.post("/api/crews/answer", json!({"crew": crew["id"], "accept": true})).await.0, 200);
    // a crew session is launched for a crew the launcher is in
    assert_eq!(cyd.post("/api/sessions", json!({"release": release, "visibility": "crew", "crew": crew["id"]})).await.0, 400);
    let (st, s) = ann.post("/api/sessions", json!({"release": release, "visibility": "crew", "crew": crew["id"]})).await;
    assert_eq!(st, 200, "{s}");
    let session = s["urn"].as_str().unwrap();
    assert_eq!(bob.post(&format!("/api/sessions/{session}/join"), json!({})).await.0, 200);
    assert_eq!(cyd.post(&format!("/api/sessions/{session}/join"), json!({})).await.0, 404);
    assert_eq!(bob.sessions().await, [session]);
    assert!(cyd.sessions().await.is_empty());
    // anyone who may see a live release may launch one of their own
    assert_eq!(bob.post("/api/sessions", json!({"release": release})).await.0, 200);
    let _ = std::fs::remove_file(db);
}
