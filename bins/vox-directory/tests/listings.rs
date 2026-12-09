//! Listings (ADR 0012, 0014; C2): each visibility, each rating against each age, 18+ locked, the
//! rating from the questionnaire, featured first, and a builder refused.

use std::path::PathBuf;

use reqwest::Client;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, WorldInfo};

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
    std::env::temp_dir().join(format!("vox-listings-{tag}-{}-{stamp}.db", std::process::id()))
}

async fn serve(db: PathBuf) -> (Directory, String) {
    let d = Directory::open(config(db)).unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let app = d.clone().router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base)
}

/// Somebody with a browser: signed in, or (`anon`) not.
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
    fn anon(base: &str) -> P {
        P { c: Client::new(), base: base.into() }
    }
    async fn get(&self, path: &str) -> (u16, Value) {
        let r = self.c.get(format!("{}{path}", self.base)).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.c.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
    /// The titles browsing shows this viewer, in order.
    async fn browse(&self, query: &str) -> Vec<String> {
        let (st, v) = self.get(&format!("/api/listings{query}")).await;
        assert_eq!(st, 200, "{v}");
        v["listings"].as_array().unwrap().iter().map(|l| l["title"].as_str().unwrap().to_string()).collect()
    }
    async fn sees(&self, listing: &str) -> bool {
        let (st, _) = self.get(&format!("/api/listings/{listing}")).await;
        assert!(st == 200 || st == 404, "{st}");
        st == 200
    }
}

/// Every answer at its mildest.
fn mild() -> Value {
    json!({"violence": "none", "scary": "none", "crude_humour": false, "user_chat": false, "user_content": false, "scripts": false})
}

/// Answers that rate as `rating`.
fn rated(rating: &str) -> Value {
    let mut a = mild();
    match rating {
        "everyone" => {}
        "13_plus" => a["crude_humour"] = json!(true),
        "16_plus" => a["violence"] = json!("realistic"),
        "18_plus" => a["violence"] = json!("graphic"),
        _ => unreachable!(),
    }
    a
}

/// The year and month now (UTC), as the directory works it out.
fn year_month_now() -> (i64, i64) {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let z = (unix / 86400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m)
}

/// Gives `name` a birth month `years` years and six months ago.
fn born(db: &PathBuf, name: &str, years: i64) {
    let (y, m) = year_month_now();
    let months = y * 12 + (m - 1) - (years * 12 + 6);
    let birth = format!("{}-{:02}", months.div_euclid(12), months.rem_euclid(12) + 1);
    let c = Connection::open(db).unwrap();
    c.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(c.execute("UPDATE accounts SET birth_month = ?1 WHERE name = ?2", params![birth, name]).unwrap(), 1);
}

async fn workspace(p: &P, name: &str) -> String {
    let (st, v) = p.post("/api/workspaces", json!({"name": name})).await;
    assert_eq!(st, 200, "{v}");
    v["urn"].as_str().unwrap().to_string()
}

async fn list(p: &P, ws: &str, title: &str, visibility: &str, answers: Value) -> String {
    let (st, v) = p.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": "world", "title": title, "summary": "a place", "visibility": visibility, "answers": answers})).await;
    assert_eq!(st, 200, "{v}");
    v["urn"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn each_visibility_decides_who_sees_a_listing() {
    let db = db_file("visibility");
    let (_d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let dee = P::new(&base, "Dee").await;
    let eve = P::new(&base, "Eve").await;
    let fay = P::new(&base, "Fay").await;
    let out = P::anon(&base);
    let ws = workspace(&ann, "Studio").await;

    let internal = list(&ann, &ws, "Inside", "internal", mild()).await;
    let private = list(&ann, &ws, "Shared", "private", mild()).await;
    let public = list(&ann, &ws, "Open", "public", mild()).await;

    // shared with Eve by name, and with Fay's crew
    let (st, crew) = fay.post("/api/crews", json!({"kind": "group", "name": "Fays"})).await;
    assert_eq!(st, 200, "{crew}");
    let crew_urn: String = Connection::open(&db).unwrap().query_row("SELECT urn FROM urns WHERE kind = 'crew' AND key = ?1", params![crew["id"].to_string()], |r| r.get(0)).unwrap();
    assert_eq!(ann.post(&format!("/api/listings/{private}/shares"), json!({"name": "Eve", "share": true})).await.0, 200);
    let (st, v) = ann.post(&format!("/api/listings/{private}/shares"), json!({"crew": crew_urn, "share": true})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["shares"].as_array().unwrap().len(), 2);
    // naming nobody, or both, is refused
    assert_eq!(ann.post(&format!("/api/listings/{private}/shares"), json!({"share": true})).await.0, 400);

    // the members see all three, with the answers
    let (st, mine) = ann.get(&format!("/api/workspaces/{ws}/listings")).await;
    assert_eq!(st, 200);
    assert_eq!(mine["listings"].as_array().unwrap().len(), 3);
    assert_eq!(mine["listings"][0]["answers"], mild());
    assert!(ann.sees(&internal).await && ann.sees(&private).await && ann.sees(&public).await);
    // a non-member is told the workspace isn't there
    assert_eq!(dee.get(&format!("/api/workspaces/{ws}/listings")).await.0, 404);

    // signed out and unshared: the public one alone
    for p in [&out, &dee] {
        assert!(!p.sees(&internal).await && !p.sees(&private).await && p.sees(&public).await);
        assert_eq!(p.browse("").await, vec!["Open"]);
    }
    // shared by name, and through a crew: the private one too, never the internal one
    for p in [&eve, &fay] {
        assert!(!p.sees(&internal).await && p.sees(&private).await && p.sees(&public).await);
        let mut seen = p.browse("").await;
        seen.sort();
        assert_eq!(seen, vec!["Open", "Shared"]);
    }
    // outsiders don't get the answers or the shares
    let (_, v) = eve.get(&format!("/api/listings/{private}")).await;
    assert!(v.get("answers").is_none() && v.get("shares").is_none());

    // unshared: gone again; made public: there for everyone
    assert_eq!(ann.post(&format!("/api/listings/{private}/shares"), json!({"name": "Eve", "share": false})).await.0, 200);
    assert!(!eve.sees(&private).await);
    assert_eq!(ann.post(&format!("/api/listings/{internal}"), json!({"visibility": "public"})).await.0, 200);
    assert!(out.sees(&internal).await);
    // the URN responder follows the same rule
    assert_eq!(out.get(&format!("/urn/{private}")).await.0, 404);
    let (st, card) = out.get(&format!("/urn/{public}")).await;
    assert_eq!((st, card["title"].as_str()), (200, Some("Open")));

    // every change was audited
    let c = Connection::open(&db).unwrap();
    let n: i64 = c.query_row("SELECT COUNT(*) FROM audit_log WHERE action LIKE 'listing.%'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3 + 2 + 2);
    let _ = std::fs::remove_file(&db);
}

#[tokio::test]
async fn each_rating_against_each_age_and_18_plus_locked() {
    let db = db_file("ratings");
    let (_d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let ws = workspace(&ann, "Studio").await;
    let mut urns = Vec::new();
    for r in ["everyone", "13_plus", "16_plus", "18_plus"] {
        let urn = list(&ann, &ws, r, "public", rated(r)).await;
        let (_, v) = ann.get(&format!("/api/listings/{urn}")).await;
        assert_eq!(v["rating"], r, "the questionnaire rates it");
        assert_eq!(v["locked"], r == "18_plus");
        urns.push(urn);
    }

    // who looks, and the ratings they see: 18+ for nobody, whatever their age
    let out = P::anon(&base);
    let kid = P::new(&base, "Kid").await;
    born(&db, "Kid", 10);
    let teen = P::new(&base, "Teen").await;
    born(&db, "Teen", 14);
    let older = P::new(&base, "Older").await;
    born(&db, "Older", 17);
    let adult = P::new(&base, "Adult").await;
    born(&db, "Adult", 30);
    let unknown = P::new(&base, "Unknown").await;
    let cases: [(&P, &[&str]); 6] = [
        (&out, &["everyone"]),
        (&kid, &["everyone"]),
        (&teen, &["everyone", "13_plus"]),
        (&older, &["everyone", "13_plus", "16_plus"]),
        (&adult, &["everyone", "13_plus", "16_plus"]),
        // no birth month: counted as 13, the youngest anyone may sign up
        (&unknown, &["everyone", "13_plus"]),
    ];
    for (p, allowed) in cases {
        let mut seen = p.browse("").await;
        seen.sort();
        let mut want: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(seen, want);
        for (r, urn) in ["everyone", "13_plus", "16_plus", "18_plus"].iter().zip(&urns) {
            assert_eq!(p.sees(urn).await, allowed.contains(r), "{r}");
        }
    }

    // locked, not deleted: its members still have it
    assert!(ann.sees(&urns[3]).await);
    // lowering the answers opens it; a floor raises it again
    assert_eq!(ann.post(&format!("/api/listings/{}", urns[3]), json!({"answers": mild()})).await.0, 200);
    assert!(out.sees(&urns[3]).await);
    let (st, v) = ann.post(&format!("/api/listings/{}", urns[3]), json!({"at_least": "16_plus"})).await;
    assert_eq!((st, v["rating"].as_str()), (200, Some("16_plus")));
    assert!(!out.sees(&urns[3]).await && adult.sees(&urns[3]).await);
    let (_, v) = ann.post(&format!("/api/listings/{}", urns[3]), json!({"at_least": ""})).await;
    assert_eq!(v["rating"], "everyone");
    // the questionnaire is answered in full
    let (st, _) = ann.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": "world", "title": "Half", "answers": {"violence": "none"}})).await;
    assert!(st == 400 || st == 422, "{st}");
    let _ = std::fs::remove_file(&db);
}

#[tokio::test]
async fn a_builder_is_refused_and_a_content_manager_is_not() {
    let db = db_file("roles");
    let (_d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let bob = P::new(&base, "Bob").await;
    let cat = P::new(&base, "Cat").await;
    let ws = workspace(&ann, "Studio").await;
    assert_eq!(ann.post(&format!("/api/workspaces/{ws}/members"), json!({"name": "Bob", "roles": ["builder"]})).await.0, 200);
    assert_eq!(ann.post(&format!("/api/workspaces/{ws}/members"), json!({"name": "Cat", "roles": ["content_manager"]})).await.0, 200);

    let body = json!({"kind": "pack", "title": "Bricks", "answers": mild()});
    assert_eq!(bob.post(&format!("/api/workspaces/{ws}/listings"), body.clone()).await.0, 403);
    let (st, v) = cat.post(&format!("/api/workspaces/{ws}/listings"), body).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["visibility"], "internal", "internal unless asked");
    let urn = v["urn"].as_str().unwrap().to_string();

    // the builder sees it (any member does) and changes nothing
    assert!(bob.sees(&urn).await);
    assert_eq!(bob.post(&format!("/api/listings/{urn}"), json!({"title": "Mine now"})).await.0, 403);
    assert_eq!(bob.post(&format!("/api/listings/{urn}"), json!({"visibility": "public"})).await.0, 403);
    assert_eq!(bob.post(&format!("/api/listings/{urn}"), json!({"answers": mild()})).await.0, 403);
    assert_eq!(bob.post(&format!("/api/listings/{urn}/shares"), json!({"name": "Ann", "share": true})).await.0, 403);
    // a stranger is told it isn't there
    let dee = P::new(&base, "Dee").await;
    assert_eq!(dee.post(&format!("/api/listings/{urn}"), json!({"title": "Mine now"})).await.0, 404);
    assert_eq!(dee.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": "pack", "title": "Bricks", "answers": mild()})).await.0, 404);
    // the content manager changes it
    let (st, v) = cat.post(&format!("/api/listings/{urn}"), json!({"title": "Better bricks", "visibility": "public"})).await;
    assert_eq!((st, v["title"].as_str(), v["visibility"].as_str()), (200, Some("Better bricks"), Some("public")));
    // bad kinds and titles are refused
    assert_eq!(cat.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": "movie", "title": "Bricks", "answers": mild()})).await.0, 400);
    assert_eq!(cat.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": "pack", "title": "B", "answers": mild()})).await.0, 400);
    let _ = std::fs::remove_file(&db);
}

#[tokio::test]
async fn featured_listings_come_first_and_only_staff_feature() {
    let db = db_file("featured");
    let (d, base) = serve(db.clone()).await;
    let ann = P::new(&base, "Ann").await;
    let ada = P::new(&base, "Ada").await;
    d.add_site_admin("Ada").unwrap();
    let ws = workspace(&ann, "Studio").await;
    let first = list(&ann, &ws, "First", "public", mild()).await;
    let _second = list(&ann, &ws, "Second", "public", mild()).await;
    let (st, v) = ann.post(&format!("/api/workspaces/{ws}/listings"), json!({"kind": "structure", "title": "Third", "visibility": "public", "answers": mild()})).await;
    assert_eq!(st, 200, "{v}");

    // newest changed first, by kind when asked
    assert_eq!(P::anon(&base).browse("").await, vec!["Third", "Second", "First"]);
    assert_eq!(P::anon(&base).browse("?kind=structure").await, vec!["Third"]);
    assert_eq!(P::anon(&base).get("/api/listings?kind=movie").await.0, 400);
    assert_eq!(P::anon(&base).browse("?limit=1&offset=1").await, vec!["Second"]);

    // the workspace can't feature its own; a site admin can
    assert_eq!(ann.post("/api/admin/listings/feature", json!({"listing": first, "featured": true})).await.0, 403);
    assert_eq!(ada.post("/api/admin/listings/feature", json!({"listing": first, "featured": true})).await.0, 200);
    assert_eq!(P::anon(&base).browse("").await, vec!["First", "Third", "Second"]);
    let _ = std::fs::remove_file(&db);
}
