//! Presence: the world a player is in, shown to their friends when they allow it.
//!
//! - Each world reports who is there once a minute (`game::report`). The directory keeps each
//!   account's last world and the time of that report, in memory; nothing is stored. A report
//!   older than [`FOR`] (two report intervals) no longer counts, so a player who left shows as
//!   not in a world.
//! - Off unless the player switches it on. The column `accounts.presence` is 0 for new accounts
//!   and for every account made before the column existed (decision 6 of
//!   docs/design/launcher-v2.md). The player switches it with `POST /api/privacy`, which the device
//!   credential may use (`launcher.rs`).
//! - Shown only to friends, in `GET /api/people` (`people.rs`), and only while the player's switch
//!   is on. The directory decides; the page only displays.
//! - A planet tile shows as its planet's name (`Directory::world` answers for a tile with the listed
//!   world of its atlas). A dungeon instance shows as "a dungeon" with no address: it is private to
//!   its party, so there is no Join.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiError, Directory, Res, json_only};

/// How long a report keeps a player in a world: two report intervals (worlds report each minute).
pub(crate) const FOR: u64 = 2 * 60;

/// The world an account was last reported in, and when (seconds since the epoch).
pub(crate) struct Seen {
    world: String,
    at: u64,
}

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again".into())
}

/// Adds `accounts.presence` once. Existing rows get 0, so every account that exists starts off.
pub(crate) fn migrate(db: &Connection) -> Result<(), String> {
    let has: i64 = db
        .query_row("SELECT COUNT(*) FROM pragma_table_info('accounts') WHERE name = 'presence'", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if has == 0 {
        db.execute_batch("ALTER TABLE accounts ADD COLUMN presence INTEGER NOT NULL DEFAULT 0").map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Whether an account has switched presence on.
pub(crate) fn switched_on(db: &Connection, account: u64) -> bool {
    db.query_row("SELECT presence FROM accounts WHERE id = ?1", params![account as i64], |r| r.get::<_, i64>(0))
        .optional()
        .ok()
        .flatten()
        .is_some_and(|v| v != 0)
}

impl Directory {
    /// Notes the players a world reported as there, at `at`. Called by `game::report` once the
    /// report is kept. Entries that have expired are dropped here, so the map holds recent players.
    pub(crate) fn note_presence(&self, world: &str, accounts: &[u64], at: u64) {
        let mut seen = self.0.presence.lock().unwrap_or_else(|e| e.into_inner());
        seen.retain(|_, s| at.saturating_sub(s.at) < FOR);
        for account in accounts {
            seen.insert(*account, Seen { world: world.to_string(), at });
        }
    }

    /// Where `account` is, as a friend sees it at `at`: `{name, url}`, or `{name, url: null}` in a
    /// dungeon. None when its switch is off or it is not in a world. `db` is the locked connection.
    pub(crate) fn where_is(&self, db: &Connection, account: u64, at: u64) -> Option<Value> {
        let world = {
            let seen = self.0.presence.lock().unwrap_or_else(|e| e.into_inner());
            let s = seen.get(&account)?;
            if at.saturating_sub(s.at) >= FOR {
                return None;
            }
            s.world.clone()
        };
        if !switched_on(db, account) {
            return None;
        }
        // a listed world, or a tile of a planet: the listed world, so the planet's name
        if let Ok(w) = self.world(&world) {
            return Some(json!({ "name": w.name, "url": w.url }));
        }
        let dungeon = db
            .query_row("SELECT 1 FROM instances WHERE id = ?1", params![world], |_| Ok(()))
            .optional()
            .ok()
            .flatten()
            .is_some();
        dungeon.then(|| json!({ "name": "a dungeon", "url": null }))
    }
}

#[derive(Deserialize)]
pub(crate) struct Privacy {
    presence: bool,
}

/// `POST /api/privacy`: shows the player's world to friends, or hides it. Allow-listed for the
/// device credential (launcher-v2.md), and it changes this one switch and nothing else.
pub(crate) async fn set_privacy(State(d): State<Directory>, h: HeaderMap, Json(p): Json<Privacy>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (id, _) = d.who_allowed(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    db.execute("UPDATE accounts SET presence = ?1 WHERE id = ?2", params![p.presence as i64, id as i64]).map_err(oops)?;
    Ok(Json(json!({ "presence": p.presence })))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use reqwest::Client;
    use rusqlite::Connection;
    use serde_json::{Value, json};
    use vox_core::auth;

    use super::{FOR, migrate, switched_on};
    use crate::{Config, Directory, WorldInfo, now, sha};

    const SEED: [u8; 32] = [9; 32];
    const WORLD_SECRET: &str = "presence-test-secret";

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A directory in memory on a real port, with the yard, a planet (`earth`, its landing tile
    /// listed as "Landing") and no instance host.
    async fn serve() -> (Directory, String) {
        let cfg = Config {
            db: ":memory:".into(),
            key: auth::key_from_seed(SEED),
            web: root().join("web"),
            assets: root().join("assets"),
            data: root().join("data"),
            worlds: vec![
                WorldInfo { id: "yard".into(), name: "Yard".into(), url: "/w/7781/ws".into(), about: String::new() },
                WorldInfo { id: "atlas-earth-2-2".into(), name: "Landing".into(), url: "/w/7782/ws".into(), about: String::new() },
            ],
            secure_cookies: false,
            downloads: vec![],
            behind_proxy: false,
            social: Default::default(),
            world_secret: Some(WORLD_SECRET.into()),
            report_every: 0,
            instance_host: None,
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

    /// Sign up `name` and make its character. The client keeps the session cookie.
    async fn player(base: &str, name: &str) -> Client {
        let c = Client::builder().cookie_store(true).build().unwrap();
        let r = c.post(format!("{base}/api/signup")).json(&json!({"name": name, "password": "long enough"})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let r = c.put(format!("{base}/api/character")).json(&json!({"model": "models/blue.glb", "wear": []})).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        c
    }

    fn account_of(d: &Directory, name: &str) -> u64 {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT id FROM accounts WHERE name = ?1", rusqlite::params![name], |r| r.get::<_, i64>(0)).unwrap() as u64
    }

    /// `world` reports `who` as there, as a world server does (with the world secret).
    async fn report(base: &str, world: &str, who: &[u64]) -> u16 {
        let players: Vec<Value> = who.iter().map(|a| json!({ "account": a, "at": null })).collect();
        let body = json!({ "world": world, "spawn": [0, 0, 0], "level": "yard", "players": players });
        let r = Client::new()
            .post(format!("{base}/api/world/report"))
            .header("authorization", format!("Bearer {WORLD_SECRET}"))
            .json(&body)
            .send()
            .await
            .unwrap();
        r.status().as_u16()
    }

    /// `c`'s `GET /api/people`.
    async fn people(c: &Client, base: &str) -> Value {
        let r = c.get(format!("{base}/api/people")).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        r.json().await.unwrap()
    }

    /// `c` asks `other` to be friends and `other` accepts (`other` must be signed in as `oc`).
    async fn befriend(c: &Client, oc: &Client, base: &str, other: &str, me: &str) {
        let r = c.post(format!("{base}/api/friends")).json(&json!({ "name": other })).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        let r = oc.post(format!("{base}/api/friends/answer")).json(&json!({ "name": me, "accept": true })).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
    }

    /// The `where` a friend sees for `name` in `people`'s friends list.
    fn where_of(list: &Value, name: &str) -> Value {
        list["friends"].as_array().unwrap().iter().find(|f| f["name"] == name).map(|f| f["where"].clone()).unwrap_or(Value::Null)
    }

    #[test]
    fn presence_migration_leaves_old_accounts_off() {
        // an accounts table from before the column, with one account in it
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE accounts (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
                          INSERT INTO accounts (id, name) VALUES (1, 'Old Hand');")
            .unwrap();
        migrate(&db).unwrap();
        assert!(!switched_on(&db, 1), "an account made before the column starts off");
        // a new account, which names no presence, starts off too
        db.execute("INSERT INTO accounts (id, name) VALUES (2, 'New Hand')", []).unwrap();
        assert!(!switched_on(&db, 2));
        // and the migration runs once: a second run leaves the switch as it is
        db.execute("UPDATE accounts SET presence = 1 WHERE id = 1", []).unwrap();
        migrate(&db).unwrap();
        assert!(switched_on(&db, 1));
    }

    #[tokio::test]
    async fn presence_is_off_until_the_player_switches_it_on() {
        let (_d, base) = serve().await;
        let sam = player(&base, "Sam Hill").await;
        assert_eq!(people(&sam, &base).await["presence"], false);
        let r = sam.post(format!("{base}/api/privacy")).json(&json!({ "presence": true })).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        assert_eq!(people(&sam, &base).await["presence"], true);
        let r = sam.post(format!("{base}/api/privacy")).json(&json!({ "presence": false })).send().await.unwrap();
        assert_eq!(r.status().as_u16(), 200);
        assert_eq!(people(&sam, &base).await["presence"], false);
        // signed out: refused; and a body that isn't JSON is refused as before
        let out = Client::new().post(format!("{base}/api/privacy")).json(&json!({ "presence": true })).send().await.unwrap();
        assert_eq!(out.status().as_u16(), 401);
        let bad = sam.post(format!("{base}/api/privacy")).body("presence=true").send().await.unwrap();
        assert_eq!(bad.status().as_u16(), 415);
    }

    #[tokio::test]
    async fn the_device_credential_may_switch_presence_but_not_set_a_password() {
        let (d, base) = serve().await;
        let sam = player(&base, "Sam Hill").await;
        let id = account_of(&d, "Sam Hill");
        // a device the launcher would hold: its credential's hash, in use now
        let cred = format!("vl1_{}", "ab".repeat(32));
        {
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            db.execute(
                "INSERT INTO launcher_devices (hash, account, name, created, used) VALUES (?1, ?2, 'test', ?3, ?3)",
                rusqlite::params![sha(&cred), id as i64, now() as i64],
            )
            .unwrap();
        }
        let r = Client::new()
            .post(format!("{base}/api/privacy"))
            .header("authorization", format!("Bearer {cred}"))
            .json(&json!({ "presence": true }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 200);
        assert!(switched_on(&d.0.db.lock().unwrap_or_else(|e| e.into_inner()), id));
        // the password route is cookie only: the same credential is refused there
        let r = Client::new()
            .post(format!("{base}/api/password"))
            .header("authorization", format!("Bearer {cred}"))
            .json(&json!({ "password": "another long one" }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 401);
        // and the cookie session still works
        assert_eq!(people(&sam, &base).await["presence"], true);
    }

    #[tokio::test]
    async fn a_friend_sees_where_you_are_only_while_it_is_on_and_recent() {
        let (d, base) = serve().await;
        let sam = player(&base, "Sam Hill").await;
        let ann = player(&base, "Ann Other").await;
        let bo = player(&base, "Bo Third").await;
        befriend(&ann, &sam, &base, "Sam Hill", "Ann Other").await;
        let sam_id = account_of(&d, "Sam Hill");

        // in the yard, but switched off: Ann sees nothing
        assert_eq!(report(&base, "yard", &[sam_id]).await, 200);
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill"), Value::Null);

        // switched on: Ann sees the yard and its address
        sam.post(format!("{base}/api/privacy")).json(&json!({ "presence": true })).send().await.unwrap();
        assert_eq!(report(&base, "yard", &[sam_id]).await, 200);
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill"), json!({ "name": "Yard", "url": "/w/7781/ws" }));

        // a player who is not a friend never sees the list entry at all
        assert_eq!(where_of(&people(&bo, &base).await, "Sam Hill"), Value::Null);
        assert!(people(&bo, &base).await["friends"].as_array().unwrap().is_empty());

        // a friend who does not list the player back does not see them either (one-sided row)
        let ann_id = account_of(&d, "Ann Other");
        {
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            db.execute("DELETE FROM friends WHERE a = ?1 AND b = ?2", rusqlite::params![sam_id as i64, ann_id as i64]).unwrap();
        }
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill"), Value::Null);
        {
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            db.execute("INSERT INTO friends (a, b, since) VALUES (?1, ?2, 0)", rusqlite::params![sam_id as i64, ann_id as i64]).unwrap();
        }
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill")["name"], "Yard");

        // a report that is older than two intervals no longer counts
        d.note_presence("yard", &[sam_id], now() - FOR);
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill"), Value::Null);

        // switched off again: nothing, even with a fresh report
        assert_eq!(report(&base, "yard", &[sam_id]).await, 200);
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill")["name"], "Yard");
        sam.post(format!("{base}/api/privacy")).json(&json!({ "presence": false })).send().await.unwrap();
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill"), Value::Null);
    }

    #[tokio::test]
    async fn a_planet_tile_shows_the_planet_and_a_dungeon_shows_no_join() {
        let (d, base) = serve().await;
        let sam = player(&base, "Sam Hill").await;
        let ann = player(&base, "Ann Other").await;
        befriend(&ann, &sam, &base, "Sam Hill", "Ann Other").await;
        let sam_id = account_of(&d, "Sam Hill");
        sam.post(format!("{base}/api/privacy")).json(&json!({ "presence": true })).send().await.unwrap();

        // a tile that is not listed: its planet's name and the planet's address
        assert_eq!(report(&base, "atlas-earth-3-7", &[sam_id]).await, 200);
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill"), json!({ "name": "Landing", "url": "/w/7782/ws" }));

        // a dungeon instance (made by the host, so it is in the instances table): no address
        {
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            db.execute(
                "INSERT INTO instances (id, template, party, created, ends) VALUES ('dungeon-crypt-1', 'crypt', 1, ?1, ?2)",
                rusqlite::params![now() as i64, now() as i64 + 3600],
            )
            .unwrap();
        }
        assert_eq!(report(&base, "dungeon-crypt-1", &[sam_id]).await, 200);
        assert_eq!(where_of(&people(&ann, &base).await, "Sam Hill"), json!({ "name": "a dungeon", "url": null }));
    }
}
