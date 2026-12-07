//! URNs for every resource (ADR 0010, B5): given at creation, kept for life, tombstoned on delete,
//! never reused, resolved at `GET /urn/<urn>` for whoever may see the resource and with one and the
//! same 404 for what is unknown, gone or hidden.

use std::path::PathBuf;

use reqwest::{Client, redirect::Policy};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

const V1: &str = "0123456789abcdef0123456789abcdef";
const HASH_OK: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const HASH_WAIT: &str = "2222222222222222222222222222222222222222222222222222222222222222";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config(db: PathBuf) -> Config {
    Config {
        db,
        key: auth::key_from_seed([4; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![WorldInfo { id: "void".into(), name: "The Void".into(), url: "/w/7780/ws".into(), about: String::new() }],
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

fn db_file(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("vox-urn-{tag}-{}-{stamp}.db", std::process::id()))
}

async fn serve(db: PathBuf) -> String {
    let d = Directory::open(config(db)).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    base
}

struct P {
    c: Client,
    base: String,
}

impl P {
    async fn new(base: &str, name: &str) -> P {
        let c = Client::builder().cookie_store(true).redirect(Policy::none()).build().unwrap();
        let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        P { c, base: base.into() }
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

fn urn_of(db: &PathBuf, kind: &str, key: &str) -> String {
    Connection::open(db).unwrap().query_row("SELECT urn FROM urns WHERE kind = ?1 AND key = ?2", params![kind, key], |r| r.get(0)).unwrap()
}

fn tombstoned(db: &PathBuf, urn: &str) -> bool {
    Connection::open(db).unwrap().query_row("SELECT tombstoned IS NOT NULL FROM urns WHERE urn = ?1", params![urn], |r| r.get(0)).unwrap()
}

#[tokio::test]
async fn resources_get_their_urns_when_made_and_a_delete_tombstones_it() {
    let db = db_file("made");
    let base = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;

    // an account, a crew, a structure: each has one the moment it exists
    let user = urn_of(&db, "user", "1");
    assert!(user.starts_with("urn:vox:user:") && user.len() == "urn:vox:user:".len() + 26);
    let (st, crew) = ann.post("/api/crews", json!({"kind": "group", "name": "Crew"})).await;
    assert_eq!(st, 200, "{crew}");
    let crew_urn = urn_of(&db, "crew", &crew["id"].to_string());
    assert!(crew_urn.starts_with("urn:vox:crew:"));
    let (st, s) = ann.post("/api/structures", json!({"name": "Hut", "version": V1})).await;
    assert_eq!(st, 200, "{s}");
    let structure_urn = urn_of(&db, "structure", &s["id"].to_string());
    // the listed world has one from the start
    let world_urn = urn_of(&db, "world", "void");
    assert!(world_urn.starts_with("urn:vox:world:"));
    // distinct, random
    let all = [&user, &crew_urn, &structure_urn, &world_urn];
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert_ne!(a[a.len() - 26..], b[b.len() - 26..]);
        }
    }

    // a delete tombstones; the URN is kept in the registry and the same 404 follows
    assert_eq!(ann.get(&format!("/urn/{structure_urn}")).await.0, 200);
    assert_eq!(ann.post("/api/structures/delete", json!({"id": s["id"]})).await.0, 200);
    assert!(tombstoned(&db, &structure_urn));
    assert_eq!(ann.get(&format!("/urn/{structure_urn}")).await.0, 404);
    // a new structure is a new URN: never reused
    let (_, s2) = ann.post("/api/structures", json!({"name": "Hut", "version": V1})).await;
    assert_ne!(urn_of(&db, "structure", &s2["id"].to_string()), structure_urn);

    // the last one out ends the crew and its URN
    assert_eq!(ann.post("/api/crews/leave", json!({"crew": crew["id"]})).await.0, 200);
    assert!(tombstoned(&db, &crew_urn));
    assert_eq!(ann.get(&format!("/urn/{crew_urn}")).await.0, 404);
}

#[tokio::test]
async fn the_responder_shows_what_the_viewer_may_see_and_one_404_for_the_rest() {
    let db = db_file("see");
    let base = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let cyd = P::new(&base, "Cyd").await;
    let nobody = Client::new();

    // people: yourself and your friends; nobody else, and not signed out
    assert_eq!(ann.post("/api/friends", json!({"name": "Bob"})).await.0, 200);
    assert_eq!(bob.post("/api/friends/answer", json!({"name": "Ann", "accept": true})).await.0, 200);
    let ann_urn = urn_of(&db, "user", "1");
    let (st, card) = ann.get(&format!("/urn/{ann_urn}")).await;
    assert_eq!((st, &card["name"], &card["type"]), (200, &json!("Ann"), &json!("user")));
    assert_eq!(bob.get(&format!("/urn/{ann_urn}")).await.0, 200, "a friend");
    assert_eq!(cyd.get(&format!("/urn/{ann_urn}")).await.0, 404, "a stranger");
    assert_eq!(nobody.get(format!("{base}/urn/{ann_urn}")).send().await.unwrap().status().as_u16(), 404);

    // crews: members only
    let (_, crew) = ann.post("/api/crews", json!({"kind": "group", "name": "Crew"})).await;
    let crew_urn = urn_of(&db, "crew", &crew["id"].to_string());
    let (st, card) = ann.get(&format!("/urn/{crew_urn}")).await;
    assert_eq!((st, &card["name"], &card["kind"]), (200, &json!("Crew"), &json!("group")));
    assert_eq!(bob.get(&format!("/urn/{crew_urn}")).await.0, 404);

    // structures: those with a right to use them
    let (_, s) = ann.post("/api/structures", json!({"name": "Hut", "version": V1})).await;
    let hut = urn_of(&db, "structure", &s["id"].to_string());
    assert_eq!(ann.get(&format!("/urn/{hut}")).await.0, 200);
    assert_eq!(bob.get(&format!("/urn/{hut}")).await.0, 404);
    assert_eq!(ann.post("/api/structures/public", json!({"id": s["id"], "right": "use"})).await.0, 200);
    assert_eq!(bob.get(&format!("/urn/{hut}")).await.0, 200, "public now");

    // a listed world: everyone, signed out too; a browser goes to its page, others get the card
    let world = urn_of(&db, "world", "void");
    let r = nobody.get(format!("{base}/urn/{world}")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let card: Value = r.json().await.unwrap();
    assert_eq!((&card["id"], &card["name"]), (&json!("void"), &json!("The Void")));
    let browser = Client::builder().redirect(Policy::none()).build().unwrap();
    let r = browser.get(format!("{base}/urn/{world}")).header("accept", "text/html,application/xhtml+xml").send().await.unwrap();
    assert_eq!(r.status().as_u16(), 303);
    assert_eq!(r.headers()["location"], "/play?world=void");
    assert!(r.headers()["cache-control"].to_str().unwrap().contains("no-store"));
    // a crew has no page of its own: a browser gets the card (or the friends page for a member)
    let r = browser.get(format!("{base}/urn/{world}")).header("accept", "application/json").send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);

    // unknown, malformed and hidden all look the same
    let hidden = bob.c.get(format!("{base}/urn/{crew_urn}")).send().await.unwrap();
    let unknown = bob.c.get(format!("{base}/urn/urn:vox:crew:aaaaaaaaaaaaaaaaaaaaaaaaaa")).send().await.unwrap();
    let malformed = bob.c.get(format!("{base}/urn/not-a-urn")).send().await.unwrap();
    let wrong_kind = bob.c.get(format!("{base}/urn/urn:vox:thing:aaaaaaaaaaaaaaaaaaaaaaaaaa")).send().await.unwrap();
    let mut bodies = vec![];
    for r in [hidden, unknown, malformed, wrong_kind] {
        assert_eq!(r.status().as_u16(), 404);
        bodies.push(r.text().await.unwrap());
    }
    assert!(bodies.iter().all(|b| *b == bodies[0]), "{bodies:?}");
}

#[tokio::test]
async fn packs_show_once_approved_and_old_rows_get_urns_when_the_database_opens() {
    let db = db_file("packs");
    // a first open makes the tables; then rows from "before URNs" go in directly
    drop(Directory::open(config(db.clone())).unwrap());
    {
        let sql = Connection::open(&db).unwrap();
        sql.execute("INSERT INTO accounts (name, pass, created) VALUES ('Ann', '', 0)", []).unwrap();
        for (hash, state) in [(HASH_OK, "approved"), (HASH_WAIT, "pending")] {
            sql.execute(
                "INSERT INTO packs (blake3, id, version, owner, state, size, created) VALUES (?1, 'crates', '1.0.0', 1, ?2, 10, 0)",
                params![hash, state],
            )
            .unwrap();
        }
        // and an older registry: the first shape had an integer `local`
        sql.execute_batch(
            "DROP TABLE urns;
             CREATE TABLE urns (urn TEXT PRIMARY KEY, kind TEXT NOT NULL, local INTEGER NOT NULL, created INTEGER NOT NULL, tombstoned INTEGER, UNIQUE (kind, local));
             INSERT INTO urns VALUES ('urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaaa', 'user', 1, 5, NULL);",
        )
        .unwrap();
    }
    let base = serve(db.clone()).await;
    // the old URN survived the rebuild, and the packs got theirs
    assert_eq!(urn_of(&db, "user", "1"), "urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaaa");
    let ok = urn_of(&db, "pack", HASH_OK);
    let waiting = urn_of(&db, "pack", HASH_WAIT);
    let nobody = Client::new();
    let (st, card) = (
        nobody.get(format!("{base}/urn/{ok}")).send().await.unwrap().status().as_u16(),
        nobody.get(format!("{base}/urn/{ok}")).send().await.unwrap().json::<Value>().await.unwrap(),
    );
    assert_eq!((st, &card["id"], &card["version"]), (200, &json!("crates"), &json!("1.0.0")));
    assert_eq!(nobody.get(format!("{base}/urn/{waiting}")).send().await.unwrap().status().as_u16(), 404, "pending");
}
