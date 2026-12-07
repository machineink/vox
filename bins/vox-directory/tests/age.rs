//! The age gate (B6): a neutral birth-month question at sign-up, refused without saying why, the
//! refusal remembered by the browser, the country's least age, and never gating a sign-in.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use reqwest::Client;
use rusqlite::Connection;
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, Social, SteamTickets, TicketError, TicketVerifier, Verdict, Verified};

const APP: u32 = 4242;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Fake(HashMap<String, Verified>);

impl TicketVerifier for Fake {
    fn verify<'a>(&'a self, _app: u32, ticket: &'a str) -> Verdict<'a> {
        let a = self.0.get(ticket).cloned().ok_or(TicketError::Refused);
        Box::pin(async move { a })
    }
}

/// The year and month now (UTC), from the clock.
fn now_month() -> (i64, i64) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let z = (secs / 86400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m)
}

/// The birth month of someone `years` years and six months old: past `years` by the rule's
/// month-after counting, and not yet `years + 1`.
fn born(years: i64) -> String {
    let (y, m) = now_month();
    let total = y * 12 + (m - 1) - years * 12 - 6;
    format!("{:04}-{:02}", total.div_euclid(12), total.rem_euclid(12) + 1)
}

/// A data folder with the catalogue and a consent-age table that makes Germany 16.
fn data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vox-age-data-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["characters.json", "wardrobe.json"] {
        std::fs::copy(root().join("data").join(f), dir.join(f)).unwrap();
    }
    std::fs::write(dir.join("consent_ages.json"), r#"{"default": 13, "countries": {"DE": 16}}"#).unwrap();
    dir
}

async fn serve(tag: &str, behind_proxy: bool) -> (Directory, String, PathBuf) {
    let tickets: HashMap<String, Verified> = [("0a0a", "76561190000000021")].into_iter().map(|(t, id)| (t.to_string(), Verified { steam_id: id.into(), app_id: APP })).collect();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let db = std::env::temp_dir().join(format!("vox-age-{tag}-{}-{stamp}.db", std::process::id()));
    let cfg = Config {
        db: db.clone(),
        key: auth::key_from_seed([2; 32]),
        web: root().join("web"),
        assets: root().join("assets"),
        data: data_dir(tag),
        worlds: vec![],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy,
        social: Social {
            public_url: base.clone(),
            steam: false,
            steam_key: None,
            discord: None,
            steam_tickets: Some(SteamTickets { app_ids: vec![APP], verifier: Arc::new(Fake(tickets)) }),
            sites: Default::default(),
        },
        world_secret: None,
        report_every: 0,
        instance_host: None,
        atlases: vec![],
        reports: None,
        release: None,
    };
    let d = Directory::open(cfg).unwrap();
    let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (d, base, db)
}

fn browser() -> Client {
    Client::builder().cookie_store(true).redirect(reqwest::redirect::Policy::none()).build().unwrap()
}

async fn signup(c: &Client, base: &str, name: &str, birth: Option<&str>, country: Option<&str>) -> (u16, Value, Vec<String>) {
    let mut body = json!({"name": name, "password": "correct horse"});
    if let Some(b) = birth {
        body["birth_month"] = json!(b);
    }
    let mut req = c.post(format!("{base}/api/signup")).json(&body);
    if let Some(cc) = country {
        req = req.header("cf-ipcountry", cc);
    }
    let r = req.send().await.unwrap();
    let cookies = r.headers().get_all("set-cookie").iter().map(|v| v.to_str().unwrap().to_string()).collect();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null), cookies)
}

/// A site admin who has turned the age gate on.
async fn gated(tag: &str, behind_proxy: bool) -> (Directory, String, PathBuf) {
    let (d, base, db) = serve(tag, behind_proxy).await;
    let admin = browser();
    assert_eq!(signup(&admin, &base, "Ada", None, None).await.0, 200);
    d.add_site_admin("Ada").unwrap();
    let r = admin.put(format!("{base}/api/admin/settings")).json(&json!({"key": "age_gate", "value": true})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    (d, base, db)
}

#[tokio::test]
async fn with_the_gate_off_no_birth_month_is_asked() {
    let (_d, base, _db) = serve("off", false).await;
    assert_eq!(signup(&browser(), &base, "Sam", None, None).await.0, 200);
    let me: Value = Client::new().get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["age_gate"], false);
}

#[tokio::test]
async fn the_gate_refuses_the_young_without_saying_why_and_remembers_the_browser() {
    let (_d, base, db) = gated("on", false).await;
    let me: Value = Client::new().get(format!("{base}/api/me")).send().await.unwrap().json().await.unwrap();
    assert_eq!(me["age_gate"], true);

    // a missing or unreadable answer is asked for again and remembers nothing (an adult who forgot the field isn't locked out)
    let c = browser();
    for birth in [None, Some("2010-13")] {
        let (st, _, cookies) = signup(&c, &base, "Forgot", birth, None).await;
        assert_eq!(st, 400, "{birth:?}");
        assert!(cookies.iter().all(|k| !k.starts_with("vox_gate=")));
    }
    assert_eq!(signup(&c, &base, "Forgot", Some(&born(30)), None).await.0, 200, "and the same browser may answer properly");
    // too young, from several browsers, is refused in one and the same way, saying nothing of why
    let mut bodies = vec![];
    for birth in [born(12), "2200-01".to_string()] {
        let (st, v, _) = signup(&browser(), &base, "Kid", Some(&birth), None).await;
        assert_eq!(st, 403, "{birth}");
        bodies.push(v.to_string());
    }
    assert!(bodies.iter().all(|b| *b == bodies[0]), "{bodies:?}");
    assert!(!bodies[0].to_lowercase().contains("age") && !bodies[0].contains("13") && !bodies[0].contains("old"), "it must not say why: {}", bodies[0]);

    // a refused browser is remembered: a different answer doesn't help it
    let kid = browser();
    let (st, _, cookies) = signup(&kid, &base, "Kid", Some(&born(12)), None).await;
    assert_eq!(st, 403);
    assert!(cookies.iter().any(|c| c.starts_with("vox_gate=")), "{cookies:?}");
    assert_eq!(signup(&kid, &base, "Kid", Some(&born(30)), None).await.0, 403);
    // another browser that is old enough is welcome, and only the month is kept
    assert_eq!(signup(&browser(), &base, "Gran", Some(&born(40)), None).await.0, 200);
    let sql = Connection::open(&db).unwrap();
    let kept: String = sql.query_row("SELECT birth_month FROM accounts WHERE name = 'Gran'", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, born(40));
    let n: i64 = sql.query_row("SELECT COUNT(*) FROM accounts WHERE name = 'Kid'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "a refused sign-up leaves nothing");

    // thirteen is in
    assert_eq!(signup(&browser(), &base, "Teen", Some(&born(13)), None).await.0, 200);
    // signing in is never gated
    let again = browser();
    let r = again.post(format!("{base}/api/signin")).json(&json!({"name": "Gran", "password": "correct horse"})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
}

#[tokio::test]
async fn a_country_can_ask_for_more() {
    let (_d, base, _db) = gated("country", true).await;
    // fifteen: fine at home (13), not in Germany (16), where the proxy says they are
    let fifteen = born(15);
    assert_eq!(signup(&browser(), &base, "Fif", Some(&fifteen), Some("DE")).await.0, 403);
    assert_eq!(signup(&browser(), &base, "Fif", Some(&fifteen), Some("FR")).await.0, 200);
    assert_eq!(signup(&browser(), &base, "Gus", Some(&born(17)), Some("DE")).await.0, 200);
    // the header means nothing when not behind the proxy: this directory isn't, so it can't be forged to loosen or tighten
    let (_d2, base2, _db2) = gated("noproxy", false).await;
    assert_eq!(signup(&browser(), &base2, "Fif", Some(&fifteen), Some("DE")).await.0, 200);
}

#[tokio::test]
async fn steam_tickets_and_the_hold_cookie_carry_the_birth_month() {
    let (_d, base, _db) = gated("steam", false).await;
    let ticket = |birth: Option<&str>| {
        let mut b = json!({"ticket": "0a0a"});
        if let Some(x) = birth {
            b["birth_month"] = json!(x);
        }
        let base = base.clone();
        async move { Client::new().post(format!("{base}/api/steam/ticket")).json(&b).send().await.unwrap().status().as_u16() }
    };
    assert_eq!(ticket(None).await, 400, "asked for again");
    assert_eq!(ticket(Some(&born(9))).await, 403);
    // the refusals didn't use the ticket up; an old enough player makes the account (no character yet: 400)
    assert_eq!(ticket(Some(&born(25))).await, 400);

    // the hold: too young is refused and remembered, old enough sets a cookie only the sign-in return reads
    let b = browser();
    let r = b.post(format!("{base}/api/age/hold")).json(&json!({"birth_month": born(9)})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 403);
    assert!(r.headers().get_all("set-cookie").iter().any(|c| c.to_str().unwrap().starts_with("vox_gate=")));
    let r = b.post(format!("{base}/api/age/hold")).json(&json!({"birth_month": born(40)})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 403, "refused before, refused again");
    let ok = browser();
    let r = ok.post(format!("{base}/api/age/hold")).json(&json!({"birth_month": born(40)})).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let cookie = r.headers()["set-cookie"].to_str().unwrap().to_string();
    assert!(cookie.starts_with("vox_age=") && cookie.contains("HttpOnly") && cookie.contains("Path=/auth"), "{cookie}");
}
