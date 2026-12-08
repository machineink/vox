//! Workspaces and their composable roles (ADR 0012, B9): the personal workspace every account
//! has, who may add and change members, the owner that always stays, and what a non-member sees.

use std::path::PathBuf;

use reqwest::Client;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::workspaces::{Action, may};
use vox_directory::{Config, Directory, WorldInfo};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config(db: PathBuf) -> Config {
    Config {
        db,
        key: auth::key_from_seed([3; 32]),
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

fn db_file(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("vox-ws-{tag}-{}-{stamp}.db", std::process::id()))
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
        let c = Client::builder().cookie_store(true).build().unwrap();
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
    async fn make(&self, name: &str) -> String {
        let (st, v) = self.post("/api/workspaces", json!({"name": name})).await;
        assert_eq!(st, 200, "{v}");
        v["urn"].as_str().unwrap().to_string()
    }
    async fn set(&self, ws: &str, who: &str, roles: &[&str]) -> (u16, Value) {
        self.post(&format!("/api/workspaces/{ws}/members"), json!({"name": who, "roles": roles})).await
    }
}

#[tokio::test]
async fn every_account_has_a_personal_workspace_that_is_theirs_alone() {
    let db = db_file("personal");
    let base = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let (st, mine) = ann.get("/api/workspaces").await;
    assert_eq!(st, 200);
    let list = mine["workspaces"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!((&list[0]["name"], &list[0]["personal"], &list[0]["roles"]), (&json!("Ann"), &json!(true), &json!(["owner", "admin", "content_manager", "builder"])));
    let urn = list[0]["urn"].as_str().unwrap();
    assert!(urn.starts_with("urn:vox:workspace:"));
    // nobody is added to it, and nobody else sees it
    assert_eq!(ann.set(urn, "Bob", &["builder"]).await.0, 400);
    assert_eq!(bob.get(&format!("/api/workspaces/{urn}")).await.0, 404);
    assert_eq!(ann.post(&format!("/api/workspaces/{urn}/members/remove"), json!({"name": "Ann"})).await.0, 400, "a personal workspace isn't left");
}

#[tokio::test]
async fn accounts_that_existed_get_theirs_when_the_database_opens() {
    let db = db_file("backfill");
    drop(Directory::open(config(db.clone())).unwrap());
    Connection::open(&db).unwrap().execute("INSERT INTO accounts (name, pass, created) VALUES ('Old Hand', '', 0)", []).unwrap();
    let _base = serve(db.clone()).await;
    let sql = Connection::open(&db).unwrap();
    let n: i64 = sql.query_row("SELECT COUNT(*) FROM workspaces w JOIN workspace_members m ON m.workspace = w.id WHERE w.personal = 1 AND w.name = 'Old Hand' AND (',' || m.roles || ',') LIKE '%,owner,%'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    // once: opening again makes no second
    let _again = serve(db.clone()).await;
    let n: i64 = sql.query_row("SELECT COUNT(*) FROM workspaces WHERE personal = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn admins_manage_members_but_do_not_release_and_do_not_touch_owners() {
    let db = db_file("roles");
    let base = serve(db.clone()).await;
    let owner = P::new(&base, "Olive").await;
    let admin = P::new(&base, "Adam").await;
    let builder = P::new(&base, "Beth").await;
    let stranger = P::new(&base, "Stan").await;
    let ws = owner.make("The Crew").await;

    // the owner adds an admin and a builder; roles come back in the table's order
    assert_eq!(owner.set(&ws, "Adam", &["admin"]).await.0, 200);
    let (st, v) = owner.set(&ws, "Beth", &["builder", "builder"]).await;
    assert_eq!((st, &v["roles"]), (200, &json!(["builder"])));
    let (_, shown) = admin.get(&format!("/api/workspaces/{ws}")).await;
    assert_eq!(shown["members"].as_array().unwrap().len(), 3);
    assert_eq!(shown["roles"], json!(["admin"]));
    assert!(shown["members"][0]["account"].as_str().unwrap().starts_with("urn:vox:user:"));

    // the admin manages members and every role but owner
    assert_eq!(admin.set(&ws, "Stan", &["content_manager", "builder"]).await.0, 200);
    assert_eq!(admin.set(&ws, "Beth", &["builder", "content_manager"]).await.0, 200);
    assert_eq!(admin.set(&ws, "Stan", &["owner"]).await.0, 403, "an admin can't give owner");
    assert_eq!(admin.set(&ws, "Olive", &["admin"]).await.0, 403, "an admin can't demote an owner");
    assert_eq!(admin.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Olive"})).await.0, 403, "or remove one");
    // a builder manages nobody
    assert_eq!(builder.set(&ws, "Stan", &["builder"]).await.0, 403);
    assert_eq!(builder.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Stan"})).await.0, 403);
    // the admin removes a member
    assert_eq!(admin.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Stan"})).await.0, 200);
    assert_eq!(stranger.get(&format!("/api/workspaces/{ws}")).await.0, 404, "removed: it isn't there for them");
    // roles outside the table are refused
    assert_eq!(owner.set(&ws, "Beth", &["god"]).await.0, 400);

    // an owner who is not also an admin only gives and takes the owner role
    assert_eq!(owner.set(&ws, "Olive", &["admin"]).await.0, 409, "the only owner can't drop owner");
    assert_eq!(owner.set(&ws, "Stan", &["owner"]).await.0, 200);
    assert_eq!(stranger.set(&ws, "Beth", &["owner", "builder", "content_manager"]).await.0, 200, "giving owner keeps the rest as it was");
    assert_eq!(stranger.set(&ws, "Beth", &["builder"]).await.0, 403, "but not changing the rest");
    assert_eq!(stranger.set(&ws, "Ned", &["builder"]).await.0, 404);
    let ned = P::new(&base, "Ned").await;
    assert_eq!(stranger.set(&ws, "Ned", &["builder"]).await.0, 403, "an owner alone doesn't add a builder");
    assert_eq!(stranger.set(&ws, "Ned", &[]).await.0, 403, "or a member with no role");
    assert_eq!(stranger.set(&ws, "Ned", &["owner"]).await.0, 200);
    assert_eq!(ned.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Stan"})).await.0, 200, "an owner alone removes an owner alone");
    assert_eq!(ned.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Beth"})).await.0, 403);
    assert_eq!(owner.set(&ws, "Beth", &["builder", "content_manager"]).await.0, 200);

    // may() reads the same rows: the union, and nothing implied
    let sql = Connection::open(&db).unwrap();
    let id: i64 = sql.query_row("SELECT key FROM urns WHERE urn = ?1", params![ws], |r| r.get::<_, String>(0)).unwrap().parse().unwrap();
    let account = |name: &str| -> u64 { sql.query_row("SELECT id FROM accounts WHERE name = ?1", params![name], |r| r.get(0)).unwrap() };
    assert!(may(&sql, account("Adam"), Action::ManageMembers, id));
    assert!(!may(&sql, account("Adam"), Action::Release, id), "an admin releases only with content manager too");
    assert!(may(&sql, account("Beth"), Action::Release, id));
    assert!(may(&sql, account("Beth"), Action::Edit, id));
    assert!(!may(&sql, account("Beth"), Action::ManageMembers, id));
    assert!(may(&sql, account("Olive"), Action::Billing, id));
    assert!(may(&sql, account("Olive"), Action::Release, id), "the maker holds every role");
    assert!(!may(&sql, account("Ned"), Action::Release, id), "an owner alone implies nothing else");
    assert!(may(&sql, account("Beth"), Action::Play, id));
    assert!(!may(&sql, account("Stan"), Action::Play, id), "removed");
    assert!(!may(&sql, 9999, Action::Play, id));
}

#[tokio::test]
async fn a_workspace_always_keeps_an_owner() {
    let base = serve(db_file("owner")).await;
    let olive = P::new(&base, "Olive").await;
    let omar = P::new(&base, "Omar").await;
    let ws = olive.make("Two Owners").await;
    // the only owner can't demote themself or leave
    assert_eq!(olive.set(&ws, "Olive", &["admin"]).await.0, 409);
    assert_eq!(olive.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Olive"})).await.0, 409);
    // with a second owner, one may step down, then the other is the last
    assert_eq!(olive.set(&ws, "Omar", &["owner", "admin"]).await.0, 200);
    assert_eq!(olive.set(&ws, "Olive", &["admin"]).await.0, 200);
    assert_eq!(omar.set(&ws, "Omar", &["admin"]).await.0, 409, "the last owner can't demote themself");
    assert_eq!(omar.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Omar"})).await.0, 409);
    // a former owner (now admin) can't take it back
    assert_eq!(olive.set(&ws, "Olive", &["owner"]).await.0, 403);
    // leaving is allowed for everyone else
    assert_eq!(olive.post(&format!("/api/workspaces/{ws}/members/remove"), json!({"name": "Olive"})).await.0, 200);
    assert_eq!(olive.get(&format!("/api/workspaces/{ws}")).await.0, 404);
}

#[tokio::test]
async fn things_that_arent_workspaces_are_not_found_and_limits_hold() {
    let base = serve(db_file("limits")).await;
    let ann = P::new(&base, "Ann").await;
    let nobody = Client::new();
    // not signed in; not a URN; the URN of something that isn't a workspace
    assert_eq!(nobody.get(format!("{base}/api/workspaces")).send().await.unwrap().status().as_u16(), 401);
    assert_eq!(ann.get("/api/workspaces/not-a-urn").await.0, 404);
    let (_, me) = ann.get("/api/workspaces").await;
    let personal = me["workspaces"][0]["urn"].as_str().unwrap().to_string();
    let user_urn = personal.replace("workspace", "user");
    assert_eq!(ann.get(&format!("/api/workspaces/{user_urn}")).await.0, 404);
    // names
    for bad in ["", "ab", &"x".repeat(41), "bell\u{7}"] {
        assert_eq!(ann.post("/api/workspaces", json!({"name": bad})).await.0, 400, "{bad:?}");
    }
    // twenty at most, the personal one included
    for i in 0..19 {
        ann.make(&format!("Team {i}")).await;
    }
    assert_eq!(ann.post("/api/workspaces", json!({"name": "One too many"})).await.0, 400);
}
