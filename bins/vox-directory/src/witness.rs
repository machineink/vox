//! Witnesses on the directory: which accounts are witnesses (the `witnesses` table, filled from
//! `--witness` at each start), and `POST /api/witness/token`, which gives a witness a 15-minute
//! `w1.` token (docs/design/witness.md, section 2). The token is not a player's token: a world
//! reads it only as a witness, and a player's `v1.` token never passes as one.
//!
//! The table is cleared at each start, so taking a `--witness` flag away takes the role away at the
//! next restart. Each token issued is logged by account and name, never the token itself.
//!
//! A witness's crossings are tickets too, signed as `wt1.` (`game::travel`, section 2), and the
//! directory refuses a witness the dungeons and the atlas tiles the operators did not list (section 6).
//! Each witness ticket is logged by account and destination, never the ticket itself.

#[allow(unused_imports)]
use super::*;

impl Directory {
    /// Make `name` a witness (from the operators). The account must exist.
    pub fn add_witness(&self, name: &str) -> Result<String, String> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (id, name) = people::named(&db, name).map_err(|e| e.1)?;
        db.execute("INSERT OR IGNORE INTO witnesses (account) VALUES (?1)", params![id as i64]).map_err(|e| e.to_string())?;
        Ok(format!("{name} is a witness"))
    }

    /// Remove every witness. Called at each start, before the `--witness` flags are read again. The
    /// clear is the revocation, so a failure is returned and the directory does not start.
    pub fn clear_witnesses(&self) -> Result<(), String> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.execute("DELETE FROM witnesses", []).map(|_| ()).map_err(|e| e.to_string())
    }

    /// The tiles the operators let witnesses into (`--witness-tile <id>`, repeatable). Kept for the
    /// directory's tickets (`game::travel`): a witness may not make a new atlas tile unless it is
    /// listed here.
    pub fn set_witness_tiles(&self, tiles: Vec<String>) {
        *self.0.witness_tiles.lock().unwrap_or_else(|e| e.into_inner()) = tiles;
    }

    /// The tiles set by `set_witness_tiles`.
    pub fn witness_tiles(&self) -> Vec<String> {
        self.0.witness_tiles.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Is `account` a witness? A SQL error is an error (not "no"), so the token is not given by accident.
pub(crate) fn is_witness(db: &Connection, account: u64) -> Res<bool> {
    let found = db.query_row("SELECT 1 FROM witnesses WHERE account = ?1", params![account as i64], |_| Ok(())).optional().map_err(oops)?;
    Ok(found.is_some())
}

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again".into())
}

/// `POST /api/witness/token`: a witness's token, for a signed-in account in `witnesses`. Limited
/// like sign-in: each request counts against its address and against its name.
pub(super) async fn witness_token(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap) -> Res<Json<Value>> {
    json_only(&h)?;
    if d.tried(&d.visitor(addr, &h)) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let (id, name) = d.account(&h).ok_or(ApiError(StatusCode::UNAUTHORIZED, "sign in first".into()))?;
    let lname: String = name.trim().to_lowercase().chars().take(32).collect();
    if d.tried(&format!("name:{lname}")) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let witness = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        is_witness(&db, id)?
    };
    if !witness {
        return Err(ApiError(StatusCode::FORBIDDEN, "only witnesses have a witness token".into()));
    }
    let character = d.character(id).ok_or_else(|| bad("make your character first"))?;
    let t = now();
    let claims = Claims { account: id, name: name.clone(), character, issued: t, expires: t + auth::WITNESS_LIFETIME };
    let token = auth::sign_witness(&claims, &d.0.key);
    tracing::info!("vox-directory: witness token for {name} (account {id}), until {}", claims.expires);
    Ok(Json(json!({
        "token": token,
        "expires": claims.expires,
        "name": name,
    })))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use reqwest::Client;
    use serde_json::{Value, json};
    use vox_core::auth;

    use crate::{Config, Directory, WorldInfo};

    const SEED: [u8; 32] = [7; 32];

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A directory in memory on a real port. `behind_proxy` reads each request's address from
    /// `CF-Connecting-IP`, so a test can make requests from many addresses.
    async fn serve(behind_proxy: bool) -> (Directory, String) {
        let cfg = Config {
            db: ":memory:".into(),
            key: auth::key_from_seed(SEED),
            web: root().join("web"),
            assets: root().join("assets"),
            data: root().join("data"),
            worlds: vec![],
            secure_cookies: false,
            downloads: vec![],
            behind_proxy,
            social: Default::default(),
            world_secret: None,
            report_every: 0,
            instance_host: None,
            atlases: vec![],
            reports: None,
            release: None,
        };
        let d = Directory::open(cfg).unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        (d, base)
    }

    /// Sign up `name` and make its character. The client keeps the session cookie.
    async fn player(base: &str, name: &str) -> Client {
        let c = Client::builder().cookie_store(true).build().unwrap();
        let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let r = c.put(format!("{base}/api/character")).json(&json!({"model": "models/blue.glb", "wear": []})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        c
    }

    /// One token request from `ip` (only read when the directory is behind a proxy).
    async fn ask(c: &Client, base: &str, ip: &str) -> (u16, Value) {
        let r = c.post(format!("{base}/api/witness/token")).header("cf-connecting-ip", ip).json(&json!({})).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    fn now() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
    }

    #[tokio::test]
    async fn witness_token_goes_to_a_witness_and_verifies() {
        let (d, base) = serve(false).await;
        let sam = player(&base, "Sam Hill").await;
        d.add_witness("Sam Hill").unwrap();
        let (st, v) = ask(&sam, &base, "203.0.113.1").await;
        assert_eq!(st, 200, "{v}");
        let token = v["token"].as_str().unwrap();
        assert!(token.starts_with("w1."));
        let pubk = auth::key_from_seed(SEED).verifying_key();
        let claims = auth::verify_witness(token, &pubk, now()).expect("the witness token verifies");
        assert_eq!(claims.name, "Sam Hill");
        assert_eq!(claims.character.model, "models/blue.glb");
        assert_eq!(claims.expires - claims.issued, auth::WITNESS_LIFETIME);
        assert_eq!(v["expires"], claims.expires);
        assert_eq!(v["name"], "Sam Hill");
        // a player's token for the same claims is not a witness token
        assert!(auth::verify_witness(&auth::sign(&claims, &auth::key_from_seed(SEED)), &pubk, now()).is_err());
    }

    #[tokio::test]
    async fn unknown_witness_name_is_an_error_and_the_rest_still_count() {
        let (d, base) = serve(false).await;
        let sam = player(&base, "Sam Hill").await;
        d.clear_witnesses().unwrap();
        // the start logs this and goes on (main.rs), so it must be an error, not a panic
        assert!(d.add_witness("Nobody Here").is_err());
        d.add_witness("Sam Hill").unwrap();
        assert_eq!(ask(&sam, &base, "203.0.113.6").await.0, 200);
    }

    #[tokio::test]
    async fn witness_token_refuses_other_accounts_and_no_session() {
        let (d, base) = serve(false).await;
        let sam = player(&base, "Sam Hill").await;
        let ann = player(&base, "Ann Other").await;
        d.add_witness("Sam Hill").unwrap();
        // signed out: 401
        let (st, _) = ask(&Client::new(), &base, "203.0.113.2").await;
        assert_eq!(st, 401);
        // signed in, not a witness: 403, and no token in the answer
        let (st, v) = ask(&ann, &base, "203.0.113.3").await;
        assert_eq!(st, 403, "{v}");
        assert!(v.get("token").is_none());
        // the witness still gets one
        assert_eq!(ask(&sam, &base, "203.0.113.4").await.0, 200);
    }

    #[tokio::test]
    async fn witness_token_is_limited_by_address_and_by_name() {
        // by address: the same address asks again and again
        let (d, base) = serve(false).await;
        let sam = player(&base, "Sam Hill").await;
        d.add_witness("Sam Hill").unwrap();
        let mut statuses = Vec::new();
        for _ in 0..15 {
            statuses.push(ask(&sam, &base, "203.0.113.5").await.0);
        }
        assert_eq!(statuses[0], 200, "{statuses:?}");
        assert_eq!(*statuses.last().unwrap(), 429, "{statuses:?}");

        // by name: each request comes from a new address, so only the name can run out
        let (d, base) = serve(true).await;
        let sam = player(&base, "Sam Hill").await;
        d.add_witness("Sam Hill").unwrap();
        let mut statuses = Vec::new();
        for i in 0..15 {
            statuses.push(ask(&sam, &base, &format!("198.51.100.{i}")).await.0);
        }
        assert_eq!(statuses[0], 200, "{statuses:?}");
        assert_eq!(*statuses.last().unwrap(), 429, "{statuses:?}");
    }

    #[tokio::test]
    async fn witness_token_ends_when_the_row_is_cleared() {
        let (d, base) = serve(false).await;
        let sam = player(&base, "Sam Hill").await;
        let ann = player(&base, "Ann Other").await;
        d.add_witness("Sam Hill").unwrap();
        assert_eq!(ask(&sam, &base, "203.0.113.6").await.0, 200);
        // a restart clears the table and fills it from the flags again: Sam is not named this time
        d.clear_witnesses().unwrap();
        d.add_witness("Ann Other").unwrap();
        let (st, v) = ask(&sam, &base, "203.0.113.7").await;
        assert_eq!(st, 403, "{v}");
        assert_eq!(ask(&ann, &base, "203.0.113.8").await.0, 200);
    }

    #[tokio::test]
    async fn witness_token_names_only_existing_accounts_and_keeps_the_tiles() {
        let (d, _base) = serve(false).await;
        assert!(d.add_witness("Nobody Here").is_err());
        d.set_witness_tiles(vec!["atlas-earth-1-1".into()]);
        assert_eq!(d.witness_tiles(), vec!["atlas-earth-1-1".to_string()]);
    }

    /// The secret the test world shows the directory (`POST /api/world/travel`).
    const WORLD_SECRET: &str = "test-world-secret";

    /// A directory with one world, `yard`, on `/w/7781/ws`, and one atlas, `earth`, of 40 by 30 tiles.
    /// Its instance host is an address nothing listens on: a copy asked for there would fail, so a
    /// trip that asks for one shows.
    async fn serve_travel() -> (Directory, String) {
        let cfg = Config {
            db: ":memory:".into(),
            key: auth::key_from_seed(SEED),
            web: root().join("web"),
            assets: root().join("assets"),
            data: root().join("data"),
            worlds: vec![
                WorldInfo { id: "yard".into(), name: "Yard".into(), url: "/w/7781/ws".into(), about: String::new() },
                // a tile run as a listed world, as the planet's landing tile is on vox.fail
                WorldInfo { id: "atlas-earth-2-2".into(), name: "Landing".into(), url: "/w/7782/ws".into(), about: String::new() },
            ],
            secure_cookies: false,
            downloads: vec![],
            behind_proxy: false,
            social: Default::default(),
            world_secret: Some(WORLD_SECRET.into()),
            report_every: 0,
            instance_host: Some("http://127.0.0.1:9".into()),
            atlases: vec![("earth".into(), [40, 30])],
            reports: None,
            release: None,
        };
        let d = Directory::open(cfg).unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let app = d.router().into_make_service_with_connect_info::<std::net::SocketAddr>();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        (d, base)
    }

    /// The id of the account named `name`.
    fn account_of(d: &Directory, name: &str) -> u64 {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT id FROM accounts WHERE name = ?1", rusqlite::params![name], |r| r.get::<_, i64>(0)).unwrap() as u64
    }

    /// One crossing asked for `account` by the yard, as the yard's world asks it.
    async fn travel(base: &str, account: u64, to: &str) -> (u16, Value) {
        let r = Client::new()
            .post(format!("{base}/api/world/travel"))
            .bearer_auth(WORLD_SECRET)
            .json(&json!({ "world": "yard", "account": account, "to": to, "arrive": [0.0, 8.0, 0.0] }))
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn witness_travel_signs_a_witness_ticket_and_a_player_gets_t1() {
        let (d, base) = serve_travel().await;
        let _sam = player(&base, "Sam Hill").await;
        let _ann = player(&base, "Ann Other").await;
        d.add_witness("Sam Hill").unwrap();
        let pubk = auth::key_from_seed(SEED).verifying_key();

        let (st, v) = travel(&base, account_of(&d, "Sam Hill"), "/w/7781/ws").await;
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["world"], "yard");
        let tok = v["ticket"].as_str().unwrap();
        assert!(tok.starts_with("wt1."), "{tok}");
        let t = auth::verify_witness_ticket(tok, &pubk, "yard", now()).expect("the witness ticket verifies");
        assert_eq!(t.claims.name, "Sam Hill");
        // a player's check does not pass it
        assert!(auth::verify_ticket(tok, &pubk, "yard", now()).is_err());

        let (st, v) = travel(&base, account_of(&d, "Ann Other"), "/w/7781/ws").await;
        assert_eq!(st, 200, "{v}");
        let tok = v["ticket"].as_str().unwrap();
        assert!(tok.starts_with("t1."), "{tok}");
        auth::verify_ticket(tok, &pubk, "yard", now()).expect("a player's ticket verifies as before");
        assert!(auth::verify_witness_ticket(tok, &pubk, "yard", now()).is_err());
    }

    #[tokio::test]
    async fn witness_travel_refuses_a_dungeon_without_making_an_instance() {
        let (d, base) = serve_travel().await;
        let _sam = player(&base, "Sam Hill").await;
        d.add_witness("Sam Hill").unwrap();
        let (st, v) = travel(&base, account_of(&d, "Sam Hill"), "dungeon:crypt").await;
        assert_eq!(st, 403, "{v}");
        assert!(v["error"].as_str().unwrap().contains("witnesses can't go to dungeons"), "{v}");
        assert!(v.get("ticket").is_none());
        // no copy was asked for and no quota spent: the refusal came before the party check too
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let opens: i64 = db.query_row("SELECT count(*) FROM instance_opens", [], |r| r.get(0)).unwrap();
        let made: i64 = db.query_row("SELECT count(*) FROM instances", [], |r| r.get(0)).unwrap();
        assert_eq!((opens, made), (0, 0));
    }

    #[tokio::test]
    async fn witness_travel_refuses_an_unlisted_tile_and_allows_a_listed_one() {
        let (d, base) = serve_travel().await;
        let _sam = player(&base, "Sam Hill").await;
        let sam = account_of(&d, "Sam Hill");
        let _ann = player(&base, "Ann Other").await;
        d.add_witness("Sam Hill").unwrap();
        d.set_witness_tiles(vec!["atlas-earth-3-7".into()]);
        let pubk = auth::key_from_seed(SEED).verifying_key();

        // not listed: refused, as a tile the witness would make
        let (st, v) = travel(&base, sam, "/w/atlas-earth-5-5/ws").await;
        assert_eq!(st, 403, "{v}");
        assert!(v.get("ticket").is_none());

        // listed: a witness ticket to that tile
        let (st, v) = travel(&base, sam, "/w/atlas-earth-3-7/ws").await;
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["world"], "atlas-earth-3-7");
        let tok = v["ticket"].as_str().unwrap();
        assert!(tok.starts_with("wt1."), "{tok}");
        auth::verify_witness_ticket(tok, &pubk, "atlas-earth-3-7", now()).expect("the tile's witness ticket verifies");

        // a tile listed as a world is not a new tile: a witness may cross into it by its edge
        let (st, v) = travel(&base, sam, "/w/atlas-earth-2-2/ws").await;
        assert_eq!(st, 200, "{v}");
        assert!(v["ticket"].as_str().unwrap().starts_with("wt1."));

        // a player is not held to the list
        let (st, v) = travel(&base, account_of(&d, "Ann Other"), "/w/atlas-earth-5-5/ws").await;
        assert_eq!(st, 200, "{v}");
        assert!(v["ticket"].as_str().unwrap().starts_with("t1."));
    }
}
