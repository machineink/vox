//! Signing in from the game with a Steam ticket (`POST /api/steam/ticket`), against a fake
//! verifier in place of Steam's Web API. The real verifier's reading of Steam's answers is
//! unit-tested in `src/tickets.rs`.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use reqwest::Client;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use vox_core::auth;
use vox_directory::{Config, Directory, Social, SteamTickets, TicketError, TicketVerifier, Verdict, Verified};

const APP: u32 = 4242;
const KEY: [u8; 32] = [9; 32];
const PLAYER: &str = "76561190000000001";
const NEWCOMER: &str = "76561190000000002";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// Steam as the tests need it: each ticket is issued to someone, or refused. A ticket can also
/// be down first: `down` says how many asks answer Unavailable before its answer.
struct Fake {
    answers: HashMap<String, Result<Verified, TicketError>>,
    down: Mutex<HashMap<String, u32>>,
}

impl TicketVerifier for Fake {
    fn verify<'a>(&'a self, _app_id: u32, ticket: &'a str) -> Verdict<'a> {
        let answer = {
            let mut down = self.down.lock().unwrap_or_else(|e| e.into_inner());
            match down.get_mut(ticket) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    Err(TicketError::Unavailable)
                }
                _ => self.answers.get(ticket).cloned().unwrap_or(Err(TicketError::Refused)),
            }
        };
        Box::pin(async move { answer })
    }
}

fn issued(steam_id: &str, app_id: u32) -> Result<Verified, TicketError> {
    Ok(Verified { steam_id: steam_id.into(), app_id })
}

/// The tickets the tests send (hex, as the game does).
fn fake() -> Fake {
    let table = [
        ("0a0b", issued(PLAYER, APP)),
        ("0c0d", issued(NEWCOMER, APP)),
        ("0e0f", issued(NEWCOMER, APP)),
        ("0f0f", issued(NEWCOMER, APP)),
        ("0101", issued(PLAYER, 999)),
        ("0202", Err(TicketError::Unavailable)),
        ("0303", issued(NEWCOMER, APP)),
    ];
    Fake {
        answers: table.into_iter().map(|(t, a)| (t.to_string(), a)).collect(),
        down: Mutex::new(HashMap::new()),
    }
}

/// A directory on its own port, with its database in a file the test can also open.
async fn serve(tag: &str, tickets: Option<Fake>) -> (String, PathBuf) {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let db = std::env::temp_dir().join(format!("vox-ticket-{tag}-{}-{stamp}.db", std::process::id()));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let cfg = Config {
        db: db.clone(),
        key: auth::key_from_seed(KEY),
        web: root().join("web"),
        assets: root().join("assets"),
        data: root().join("data"),
        worlds: vec![],
        secure_cookies: false,
        downloads: vec![],
        behind_proxy: false,
        social: Social {
            public_url: base.clone(),
            steam: false,
            steam_key: None,
            discord: None,
            steam_tickets: tickets.map(|f| SteamTickets { app_ids: vec![APP], verifier: Arc::new(f) }),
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
    (base, db)
}

/// The model of the fourth character in the catalogue (the one `directory.rs` uses).
fn model() -> String {
    let cat: Value = serde_json::from_str(&std::fs::read_to_string(root().join("data/characters.json")).unwrap()).unwrap();
    cat["characters"][3]["model"].as_str().unwrap().to_string()
}

async fn post_ticket(base: &str, ticket: &str) -> (u16, Value) {
    // a client with no cookies: the game sends none
    let r = Client::new().post(format!("{base}/api/steam/ticket")).json(&json!({ "ticket": ticket })).send().await.unwrap();
    let status = r.status().as_u16();
    (status, r.json::<Value>().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_linked_player_gets_the_launch_token_once() {
    let (base, db) = serve("linked", Some(fake())).await;
    // a player who signed up on the site and made a character
    let c = Client::builder().cookie_store(true).build().unwrap();
    let r = c.post(format!("{base}/api/signup")).json(&json!({ "name": "Linked Player", "password": "correct horse" })).send().await.unwrap();
    assert!(r.status().is_success());
    let r = c.put(format!("{base}/api/character")).json(&json!({ "model": model(), "wear": [] })).send().await.unwrap();
    assert!(r.status().is_success());
    // their SteamID is linked to that account, as the site's Steam sign-in links it
    let sql = Connection::open(&db).unwrap();
    let account: i64 = sql.query_row("SELECT id FROM accounts WHERE name = 'Linked Player'", [], |r| r.get(0)).unwrap();
    sql.execute("INSERT INTO identities (site, subject, account, created) VALUES ('steam', ?1, ?2, 0)", params![PLAYER, account]).unwrap();

    let (status, body) = post_ticket(&base, "0a0b").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["name"], "Linked Player");
    assert_eq!(body["character"]["model"], model());
    assert!(body["expires"].as_u64().unwrap() > now());
    let token = body["token"].as_str().unwrap();
    let claims = auth::verify(token, &auth::key_from_seed(KEY).verifying_key(), now()).expect("the directory's key signed it");
    assert_eq!(claims.account, account as u64);
    assert_eq!(claims.name, "Linked Player");
    assert_eq!(claims.character.model, model());

    // the same ticket again is a replay
    let (status, body) = post_ticket(&base, "0a0b").await;
    assert_eq!(status, 409, "{body}");
    // the same ticket in upper case is the same ticket
    let (status, body) = post_ticket(&base, "0A0B").await;
    assert_eq!(status, 409, "{body}");
}

#[tokio::test]
async fn a_new_steamid_makes_one_account_and_a_second_ticket_reuses_it() {
    let (base, db) = serve("newcomer", Some(fake())).await;
    // no character yet: the account is made, and the answer asks for one, as the site's token does
    let (status, body) = post_ticket(&base, "0c0d").await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"], "make your character first");

    let sql = Connection::open(&db).unwrap();
    let count = |q: &str| -> i64 { sql.query_row(q, [], |r| r.get(0)).unwrap() };
    assert_eq!(count("SELECT COUNT(*) FROM accounts WHERE name = 'Steam player'"), 1);
    assert_eq!(count(&format!("SELECT COUNT(*) FROM identities WHERE site = 'steam' AND subject = '{NEWCOMER}'")), 1);
    let account: i64 = sql.query_row("SELECT account FROM identities WHERE subject = ?1", params![NEWCOMER], |r| r.get(0)).unwrap();

    // another ticket for the same player: no second account
    let (status, _) = post_ticket(&base, "0e0f").await;
    assert_eq!(status, 400);
    assert_eq!(count("SELECT COUNT(*) FROM accounts"), 1);

    // once a character is made (here, as the site would save it), the ticket gives the token
    sql.execute("INSERT INTO characters (account, model, wear, updated) VALUES (?1, ?2, '[]', 0)", params![account, model()]).unwrap();
    let (status, body) = post_ticket(&base, "0f0f").await;
    assert_eq!(status, 200, "{body}");
    let claims = auth::verify(body["token"].as_str().unwrap(), &auth::key_from_seed(KEY).verifying_key(), now()).unwrap();
    assert_eq!(claims.account, account as u64);
    assert_eq!(count("SELECT COUNT(*) FROM accounts"), 1);
}

#[tokio::test]
async fn bad_tickets_get_generic_answers() {
    let (base, _db) = serve("bad", Some(fake())).await;
    // not hex, odd, empty, too long: 400 (each counts against the address)
    for t in ["", "zz11", "0a0b\n", "0a0", &"a".repeat(2049)] {
        let (status, body) = post_ticket(&base, t).await;
        assert_eq!(status, 400, "{t:?}: {body}");
    }
    // a ticket of exactly 2048 hex digits is taken (here Steam refuses it)
    let (status, _) = post_ticket(&base, &"a".repeat(2048)).await;
    assert_eq!(status, 401);
    // Steam says no, or the ticket is for another app: the same answer
    for t in ["0101", "9999"] {
        let (status, body) = post_ticket(&base, t).await;
        assert_eq!(status, 401, "{t}");
        assert_eq!(body["error"], "Steam didn't accept that ticket", "{t}");
    }
    // Steam can't be asked: 503, and the same answer every time (it is not refused)
    for _ in 0..3 {
        let (status, body) = post_ticket(&base, "0202").await;
        assert_eq!(status, 503, "{body}");
    }
}

/// Failures one address may make in a window before it waits (`ATTEMPTS` in `lib.rs`).
const ATTEMPTS: usize = 10;

#[tokio::test]
async fn steam_being_down_does_not_count_against_the_address() {
    let f = fake();
    // Steam is down for the first ATTEMPTS + 3 asks, then answers as the ticket's entry says
    f.down.lock().unwrap_or_else(|e| e.into_inner()).insert("0303".into(), (ATTEMPTS + 3) as u32);
    let (base, db) = serve("down", Some(f)).await;
    for i in 0..ATTEMPTS + 3 {
        let (status, body) = post_ticket(&base, "0303").await;
        assert_eq!(status, 503, "ask {i}: {body}");
    }
    // then the ticket goes through: the account is made (no character yet, so 400 as for a newcomer)
    let (status, body) = post_ticket(&base, "0303").await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"], "make your character first");
    let sql = Connection::open(&db).unwrap();
    let n: i64 = sql.query_row("SELECT COUNT(*) FROM identities WHERE subject = ?1", params![NEWCOMER], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn one_steamid_gets_thirty_sign_ins_per_window() {
    let mut f = fake();
    // thirty-one tickets, all issued to one player
    for i in 0..31u32 {
        f.answers.insert(format!("{:04x}", 0x6000 + i), issued(PLAYER, APP));
    }
    let (base, _db) = serve("steamok", Some(f)).await;
    // each verified sign-in reaches the account step (no character yet, so 400)
    for i in 0..30u32 {
        let (status, body) = post_ticket(&base, &format!("{:04x}", 0x6000 + i)).await;
        assert_eq!(status, 400, "sign-in {i}: {body}");
    }
    let (status, body) = post_ticket(&base, &format!("{:04x}", 0x6000 + 30)).await;
    assert_eq!(status, 429, "{body}");
}

#[tokio::test]
async fn unconfigured_is_unavailable_and_nothing_else_changes() {
    let (base, _db) = serve("off", None).await;
    let (status, body) = post_ticket(&base, "0a0b").await;
    assert_eq!(status, 503, "{body}");
    let me = Client::new().get(format!("{base}/api/me")).send().await.unwrap();
    assert_eq!(me.status().as_u16(), 200);
}

#[tokio::test]
async fn failures_are_rate_limited_per_address() {
    let (base, _db) = serve("limit", Some(fake())).await;
    for _ in 0..11 {
        let (status, _) = post_ticket(&base, "9999").await;
        assert_eq!(status, 401);
    }
    // over the limit now: even a good ticket waits
    let (status, body) = post_ticket(&base, "0a0b").await;
    assert_eq!(status, 429, "{body}");
}

/// `POST /api/launcher/steam`: a Steam ticket for an app, traded for a device credential.
async fn launcher_steam(base: &str, ticket: &str, app: u32, device: &str) -> (u16, Value) {
    let r = Client::new()
        .post(format!("{base}/api/launcher/steam"))
        .json(&json!({ "ticket": ticket, "app": app, "device": device }))
        .send()
        .await
        .unwrap();
    let status = r.status().as_u16();
    (status, r.json::<Value>().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn steam_launcher_signs_in_with_a_device_credential() {
    let (base, db) = serve("steamdev", Some(fake())).await;
    let (status, body) = launcher_steam(&base, "0a0b", APP, "Deck").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["name"], "Steam player");
    let credential = body["credential"].as_str().unwrap().to_string();
    assert!(credential.starts_with("vl1_") && credential.len() == 4 + 64, "{credential}");

    // the credential reads the allow-listed routes: the devices list shows the one it made
    let c = Client::new();
    let r = c.get(format!("{base}/api/launcher/devices")).bearer_auth(&credential).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let list: Value = r.json().await.unwrap();
    assert_eq!(list[0]["name"], "Deck");
    // and not the cookie-only routes: revoking a device is refused for the credential
    let r = c.post(format!("{base}/api/launcher/revoke")).bearer_auth(&credential).json(&json!({ "id": 1 })).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 401);

    // the device belongs to the account the ticket linked, and only its hash is stored
    let sql = Connection::open(&db).unwrap();
    let (account, name, hash): (i64, String, String) = sql
        .query_row("SELECT account, name, hash FROM launcher_devices", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!(name, "Deck");
    let linked: i64 = sql.query_row("SELECT account FROM identities WHERE subject = ?1", params![PLAYER], |r| r.get(0)).unwrap();
    assert_eq!(account, linked);
    assert!(!hash.contains(&credential));
}

#[tokio::test]
async fn steam_launcher_shares_the_ticket_list_with_the_game() {
    let (base, _db) = serve("steamshare", Some(fake())).await;
    // the game's sign-in spends the ticket (no character yet, so 400 after the account is made)
    let (status, body) = post_ticket(&base, "0a0b").await;
    assert_eq!(status, 400, "{body}");
    // the launcher can't use it again
    let (status, body) = launcher_steam(&base, "0a0b", APP, "Deck").await;
    assert_eq!(status, 409, "{body}");
}

#[tokio::test]
async fn steam_launcher_checks_the_device_name_before_steam_is_asked() {
    let (base, _db) = serve("steamname", Some(fake())).await;
    for device in ["", "   ", &"x".repeat(65)] {
        let (status, body) = launcher_steam(&base, "0a0b", APP, device).await;
        assert_eq!(status, 400, "{device:?}: {body}");
    }
    // none of those spent the ticket
    let (status, body) = launcher_steam(&base, "0a0b", APP, "Deck").await;
    assert_eq!(status, 200, "{body}");
}

#[tokio::test]
async fn steam_launcher_takes_only_the_listed_apps() {
    let (base, db) = serve("steamapp", Some(fake())).await;
    // the ticket is good for APP, but app 999 isn't listed: refused, and the ticket stays unused
    let (status, body) = launcher_steam(&base, "0a0b", 999, "Deck").await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"], "that Steam app isn't set up for sign-in here");
    let sql = Connection::open(&db).unwrap();
    let spent: i64 = sql.query_row("SELECT COUNT(*) FROM steam_tickets", [], |r| r.get(0)).unwrap();
    assert_eq!(spent, 0);
    // a listed app asks Steam, and a ticket Steam issues for another app is refused
    let (status, body) = launcher_steam(&base, "0101", APP, "Deck").await;
    assert_eq!(status, 401, "{body}");
    assert_eq!(body["error"], "Steam didn't accept that ticket");
}

#[tokio::test]
async fn steam_launcher_is_unavailable_without_steam_tickets() {
    let (base, _db) = serve("steamoff", None).await;
    let (status, body) = launcher_steam(&base, "0a0b", APP, "Deck").await;
    assert_eq!(status, 503, "{body}");
}

#[tokio::test]
async fn steam_launcher_keeps_the_device_limit() {
    let mut f = fake();
    // one player, twenty-one tickets: the twenty-first device is over the limit
    for i in 0..21u32 {
        f.answers.insert(format!("{:04x}", 0x7000 + i), issued(PLAYER, APP));
    }
    let (base, db) = serve("steamlimit", Some(f)).await;
    for i in 0..20u32 {
        let (status, body) = launcher_steam(&base, &format!("{:04x}", 0x7000 + i), APP, "Deck").await;
        assert_eq!(status, 200, "device {i}: {body}");
    }
    let (status, body) = launcher_steam(&base, &format!("{:04x}", 0x7000 + 20), APP, "Deck").await;
    assert_eq!(status, 409, "{body}");
    // the refused device spent no ticket: the limit is the only thing that refused it
    let sql = Connection::open(&db).unwrap();
    let spent: i64 = sql.query_row("SELECT COUNT(*) FROM steam_tickets", [], |r| r.get(0)).unwrap();
    assert_eq!(spent, 20);
}

#[test]
fn steam_app_ids_are_a_list_of_numbers() {
    assert_eq!(SteamTickets::parse_app_ids("480"), Some(vec![480]));
    assert_eq!(SteamTickets::parse_app_ids(" 480, 4242 "), Some(vec![480, 4242]));
    for bad in ["", "480,", "480,x", "4294967296", "-1"] {
        assert_eq!(SteamTickets::parse_app_ids(bad), None, "{bad:?}");
    }
}
