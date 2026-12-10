//! Sessions (ADR 0013, C4): a private copy of a released world, launched by one person, joined by the
//! people its visibility lets in, with the single-use tickets worlds already take.
//!
//! - **Pinning** (`POST /api/releases/{urn}/pin {world}`): a content manager pins a world of the
//!   listing's workspace to a world listing's draft. The world's host copies its latest snapshot
//!   where nothing prunes it (vox-host `POST /api/host/release`) and the snapshot's root becomes the
//!   draft's content; `release_pins` remembers which world it came from. Only a pinned release is
//!   launched.
//! - **Launching** (`POST /api/sessions {release, visibility?, crew?, capacity?}`): a live world
//!   release the person may see, `world.launch` held on its listing, fewer sessions running than
//!   `sessions.concurrent` allows. The host makes the session (`POST /api/host/instance` with the
//!   world and the root), which lasts [`SESSION_LENGTH`] at most and ends sooner when it has been
//!   empty a while. Visibility: `invite` (the launcher and the people they invite by link, C5's
//!   invites.rs), `friends` (theirs) or `crew` (the members of one of their crews); anyone invited
//!   joins whatever the visibility. The capacity is held by the host.
//! - **Joining** (`POST /api/sessions/{urn}/join`): the launcher, or someone the visibility lets in
//!   who holds `world.join` and may still see the release, gets a ticket for it (at its spawn; a
//!   session takes tickets only, never a sign-in token alone). A session the host let go is over.
//! - `GET /api/sessions`: the live sessions the person may join, theirs first.
//!
//! A session's world id (`<world>-<12 hex>`) is a known world: it reports presence and asks for
//! tickets like any other. Raid parties' dungeons keep their own path for now (game.rs).

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiError, Directory, Res, bad, json_only, now};

/// The longest a session lasts, s (vox-host's longest instance).
pub const SESSION_LENGTH: u64 = 4 * 3600;
/// Players in a session unless the launcher says otherwise, and at most (the host also caps it at
/// the world's own limit).
const CAPACITY: u32 = 8;
const CAPACITY_MOST: u32 = 24;
/// Launches one person may make in the rate window (a session's limit is how many run at once;
/// this stops a launch loop filling the host).
const LAUNCHES: u32 = 6;
/// Sessions listed at most.
const LISTED: i64 = 200;
const VISIBILITIES: &[&str] = &["invite", "friends", "crew"];

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

fn no(status: StatusCode, why: &str) -> ApiError {
    ApiError(status, why.into())
}

fn missing() -> ApiError {
    no(StatusCode::NOT_FOUND, "there's no such session")
}

/// Makes the tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS release_pins (
             release INTEGER PRIMARY KEY, world TEXT NOT NULL, root TEXT NOT NULL, pinned INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS world_sessions (
             id INTEGER PRIMARY KEY, world TEXT NOT NULL UNIQUE, source TEXT NOT NULL, release INTEGER NOT NULL,
             owner INTEGER NOT NULL, visibility TEXT NOT NULL, crew INTEGER, capacity INTEGER NOT NULL,
             created INTEGER NOT NULL, ends INTEGER NOT NULL, ended INTEGER);
         CREATE INDEX IF NOT EXISTS world_sessions_owner ON world_sessions (owner, ends);
         CREATE TABLE IF NOT EXISTS session_guests (
             session INTEGER NOT NULL, account INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (session, account));
         CREATE INDEX IF NOT EXISTS session_guests_account ON session_guests (account);",
    )
    .map_err(|e| e.to_string())
}

/// Is `world` a session's world (a known world, see game.rs)?
pub(crate) fn is_session(db: &Connection, world: &str) -> Res<bool> {
    Ok(db.query_row("SELECT 1 FROM world_sessions WHERE world = ?1", params![world], |_| Ok(())).optional().map_err(oops)?.is_some())
}

/// The host that makes copies of worlds, and the secret it takes.
fn host(d: &Directory) -> Res<(String, String)> {
    match (d.0.instance_host.clone(), d.0.world_secret.clone()) {
        (Some(h), Some(s)) => Ok((h, s)),
        _ => Err(no(StatusCode::NOT_FOUND, "there are no sessions here")),
    }
}

/// Asks the host to pin `world`'s snapshot (`root`, or its latest): the root it pinned.
async fn pin_on_host(d: &Directory, world: &str, root: Option<&str>) -> Res<String> {
    let (host, secret) = host(d)?;
    let r = d.0.http.post(format!("{host}/api/host/release")).bearer_auth(&secret).json(&json!({ "world": world, "root": root })).send().await;
    let r = r.map_err(|_| no(StatusCode::SERVICE_UNAVAILABLE, "the worlds can't be reached just now"))?;
    match r.status().as_u16() {
        200 => {}
        404 => return Err(no(StatusCode::NOT_FOUND, "that world has no snapshot to pin")),
        _ => return Err(no(StatusCode::SERVICE_UNAVAILABLE, "that world can't be pinned just now")),
    }
    // the host's answer is read as untrusted: a root is 32 lower-case hex digits
    let v: Value = r.json().await.map_err(|_| no(StatusCode::SERVICE_UNAVAILABLE, "that world can't be pinned just now"))?;
    let got = v["root"].as_str().unwrap_or_default().to_ascii_lowercase();
    if got.len() != 32 || !got.bytes().all(|b| b.is_ascii_hexdigit()) || root.is_some_and(|r| r != got) {
        return Err(no(StatusCode::SERVICE_UNAVAILABLE, "that world can't be pinned just now"));
    }
    Ok(got)
}

#[derive(Deserialize)]
pub(super) struct PinBody {
    world: String,
}

/// `POST /api/releases/{urn}/pin {world}`: pins `world`'s latest snapshot to a world listing's draft.
pub(super) async fn pin(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<PinBody>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    // a world this directory lists (not a tile, not a copy), owned by the listing's workspace
    if !d.0.worlds.iter().any(|w| w.id == b.world) {
        return Err(bad("pin one of this directory's worlds"));
    }
    {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (_, workspace) = crate::releases::world_draft(&db, &urn, me)?;
        if crate::editors::workspace_of(&db, &b.world)? != Some(workspace) {
            return Err(no(StatusCode::FORBIDDEN, "that world isn't this workspace's"));
        }
    }
    let root = pin_on_host(&d, &b.world, None).await?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    // checked again: the draft may have been submitted while the host copied
    let (id, _) = crate::releases::world_draft(&db, &urn, me)?;
    crate::site::atomically(&db, || {
        crate::releases::set_draft_content(&db, id, &root)?;
        db.execute(
            "INSERT INTO release_pins (release, world, root, pinned) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(release) DO UPDATE SET world = ?2, root = ?3, pinned = ?4",
            params![id, b.world, root, now() as i64],
        )
        .map_err(oops)?;
        crate::site::audit(&db, Some(me), "release.pin", &urn, &format!("{} {root}", b.world))
    })?;
    Ok(Json(json!({ "release": urn, "world": b.world, "content": root })))
}

/// A session as stored.
struct Row {
    id: i64,
    world: String,
    source: String,
    release: i64,
    owner: u64,
    visibility: String,
    crew: Option<i64>,
    capacity: i64,
    created: i64,
    ends: i64,
}

const COLUMNS: &str = "id, world, source, release, owner, visibility, crew, capacity, created, ends";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        world: r.get(1)?,
        source: r.get(2)?,
        release: r.get(3)?,
        owner: r.get::<_, i64>(4)? as u64,
        visibility: r.get(5)?,
        crew: r.get(6)?,
        capacity: r.get(7)?,
        created: r.get(8)?,
        ends: r.get(9)?,
    })
}

/// A live session by URN (not ended, not past its time).
fn live(db: &Connection, urn: &str) -> Res<Row> {
    let (kind, key) = crate::urn::find(db, urn).ok_or_else(missing)?;
    if kind != "session" {
        return Err(missing());
    }
    db.query_row(&format!("SELECT {COLUMNS} FROM world_sessions WHERE id = ?1 AND ended IS NULL AND ends > ?2"), params![key, now() as i64], row)
        .optional()
        .map_err(oops)?
        .ok_or_else(missing)
}

fn in_crew(db: &Connection, crew: i64, account: u64) -> bool {
    db.query_row("SELECT 1 FROM crew_members WHERE crew = ?1 AND account = ?2", params![crew, account as i64], |_| Ok(())).optional().ok().flatten().is_some()
}

fn guest(db: &Connection, session: i64, account: u64) -> bool {
    db.query_row("SELECT 1 FROM session_guests WHERE session = ?1 AND account = ?2", params![session, account as i64], |_| Ok(())).optional().ok().flatten().is_some()
}

/// May `account` join `s`, as far as its visibility and their invites go?
fn let_in(db: &Connection, s: &Row, account: u64) -> bool {
    account == s.owner
        || guest(db, s.id, account)
        || match s.visibility.as_str() {
            "friends" => crate::people::friends(db, s.owner, account),
            "crew" => s.crew.is_some_and(|c| in_crew(db, c, account)),
            _ => false,
        }
}

/// A session as the API shows it, to someone who may join it (so may see its release's listing).
fn view(db: &Connection, s: &Row, me: u64) -> Value {
    let owner: Option<String> = db.query_row("SELECT name FROM accounts WHERE id = ?1", params![s.owner as i64], |r| r.get(0)).optional().ok().flatten();
    let title: Option<String> = db
        .query_row("SELECT l.title FROM releases r JOIN listings l ON l.id = r.listing WHERE r.id = ?1", params![s.release], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    json!({
        "urn": crate::urn::of(db, "session", &s.id.to_string()),
        "title": title,
        "release": crate::urn::of(db, "release", &s.release.to_string()),
        "owner": owner,
        "mine": s.owner == me,
        "visibility": s.visibility,
        "crew": s.crew.and_then(|c| crate::urn::of(db, "crew", &c.to_string())),
        "capacity": s.capacity,
        "created": s.created,
        "ends": s.ends,
    })
}

#[derive(Deserialize)]
pub(super) struct Launch {
    release: String,
    #[serde(default)]
    visibility: Option<String>,
    /// for `crew` visibility: the crew's id, one the launcher is in
    #[serde(default)]
    crew: Option<i64>,
    #[serde(default)]
    capacity: Option<u32>,
}

/// `POST /api/sessions {release, visibility?, crew?, capacity?}`: launches a session (see the
/// module's notes).
pub(super) async fn launch(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Launch>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let (host, secret) = host(&d)?;
    let visibility = b.visibility.unwrap_or_else(|| "invite".into());
    if !VISIBILITIES.contains(&visibility.as_str()) {
        return Err(bad("a session's visibility is invite, friends or crew"));
    }
    let capacity = b.capacity.unwrap_or(CAPACITY);
    if !(1..=CAPACITY_MOST).contains(&capacity) {
        return Err(bad(format!("a session holds 1 to {CAPACITY_MOST} players")));
    }
    let (release, source, root, crew) = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (release, listing, content) = crate::releases::playable(&db, &b.release, me)?;
        if !d.holds(&db, me, "world.launch", Some(&listing)) {
            return Err(no(StatusCode::FORBIDDEN, "you can't launch that world"));
        }
        let crew = match (visibility.as_str(), b.crew) {
            ("crew", Some(c)) if in_crew(&db, c, me) => Some(c),
            ("crew", _) => return Err(bad("a crew session is for one of your crews")),
            (_, Some(_)) => return Err(bad("only a crew session names a crew")),
            _ => None,
        };
        let running: i64 = db
            .query_row("SELECT count(*) FROM world_sessions WHERE owner = ?1 AND ended IS NULL AND ends > ?2", params![me as i64, now() as i64], |r| r.get(0))
            .map_err(oops)?;
        if running >= i64::from(d.sessions_allowed(&db, me)) {
            return Err(no(StatusCode::FORBIDDEN, "you're running as many sessions as you may: end one first"));
        }
        let pinned: Option<(String, String)> =
            db.query_row("SELECT world, root FROM release_pins WHERE release = ?1", params![release], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(oops)?;
        match pinned {
            Some((world, root)) if root == content => (release, world, root, crew),
            _ => return Err(no(StatusCode::CONFLICT, "that release isn't pinned to a world")),
        }
    };
    if d.tried_up_to(&format!("launch:{me}"), LAUNCHES) {
        return Err(no(StatusCode::TOO_MANY_REQUESTS, "that's a lot of sessions: try again in a few minutes"));
    }
    // pinned again first: a host that restarted has lost its pins, and copies the snapshot again
    // while the world still keeps it
    pin_on_host(&d, &source, Some(&root)).await?;
    let mut b6 = [0u8; 6];
    getrandom::fill(&mut b6).map_err(oops)?;
    let world = format!("{source}-{}", b6.iter().map(|x| format!("{x:02x}")).collect::<String>());
    let ask = json!({ "id": world, "world": source, "release": root, "minutes": SESSION_LENGTH / 60, "players": capacity, "make": true });
    let r = d.0.http.post(format!("{host}/api/host/instance")).bearer_auth(&secret).json(&ask).send().await;
    let r = r.map_err(|_| no(StatusCode::SERVICE_UNAVAILABLE, "the worlds can't be reached just now"))?;
    if r.status().as_u16() != 200 {
        return Err(no(StatusCode::SERVICE_UNAVAILABLE, "that world can't be launched just now"));
    }
    let t = now() as i64;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    db.execute(
        "INSERT INTO world_sessions (world, source, release, owner, visibility, crew, capacity, created, ends) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![world, source, release, me as i64, visibility, crew, capacity, t, t + SESSION_LENGTH as i64],
    )
    .map_err(oops)?;
    let id = db.last_insert_rowid();
    let s = db.query_row(&format!("SELECT {COLUMNS} FROM world_sessions WHERE id = ?1"), params![id], row).map_err(oops)?;
    Ok(Json(view(&db, &s, me)))
}

/// A live session of `me`'s by URN (an invite to it, C5): its row id.
pub(crate) fn owned(db: &Connection, urn: &str, me: u64) -> Res<i64> {
    let s = live(db, urn)?;
    if s.owner != me {
        return Err(missing());
    }
    Ok(s.id)
}

/// A live session's row id by URN, and its listing's row id (what an invite's preview names).
pub(crate) fn live_target(db: &Connection, urn: &str) -> Res<(i64, i64)> {
    let s = live(db, urn)?;
    let listing: i64 = db.query_row("SELECT listing FROM releases WHERE id = ?1", params![s.release], |r| r.get(0)).map_err(oops)?;
    Ok((s.id, listing))
}

/// Lets `account` into session `id` whatever its visibility (an accepted invite, C5).
pub(crate) fn add_guest(db: &Connection, id: i64, account: u64) -> Res<()> {
    db.execute("INSERT OR IGNORE INTO session_guests (session, account, at) VALUES (?1, ?2, ?3)", params![id, account as i64, now() as i64]).map_err(oops)?;
    Ok(())
}

/// `POST /api/sessions/{urn}/join`: a ticket into a live session (see the module's notes).
pub(super) async fn join(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let (me, name) = d.who(&h)?;
    Ok(Json(ticket(&d, &urn, me, name).await?))
}

/// A ticket for `me` (called `name`) into the live session `urn`, if they may join it: the world,
/// its address, the ticket and the packs it needs.
pub(crate) async fn ticket(d: &Directory, urn: &str, me: u64, name: String) -> Res<Value> {
    let (host, secret) = host(d)?;
    let (s, root) = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let s = live(&db, urn)?;
        if !let_in(&db, &s, me) {
            return Err(missing());
        }
        // the release as this person sees it now: withdrawn, or past their age, and they don't join
        let release = crate::urn::of(&db, "release", &s.release.to_string()).ok_or_else(|| oops(()))?;
        let (_, listing, root) = crate::releases::playable(&db, &release, me)?;
        if !d.holds(&db, me, "world.join", Some(&listing)) {
            return Err(no(StatusCode::FORBIDDEN, "you can't join that world"));
        }
        (s, root)
    };
    // the host still holds it? one left empty a while is thrown away, and the session is over
    let ask = json!({ "id": s.world, "world": s.source, "release": root, "minutes": 1, "make": false });
    let r = d.0.http.post(format!("{host}/api/host/instance")).bearer_auth(&secret).json(&ask).send().await;
    let r = r.map_err(|_| no(StatusCode::SERVICE_UNAVAILABLE, "the worlds can't be reached just now"))?;
    match r.status().as_u16() {
        200 => {}
        410 => {
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            db.execute("UPDATE world_sessions SET ended = ?2 WHERE id = ?1 AND ended IS NULL", params![s.id, now() as i64]).map_err(oops)?;
            return Err(no(StatusCode::GONE, "that session is over"));
        }
        _ => return Err(no(StatusCode::SERVICE_UNAVAILABLE, "that session can't be reached just now")),
    }
    let packs = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        crate::packs::required_of(&db, &s.source)?.0
    };
    let character = d.character(me).unwrap_or_default();
    let t = now();
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(oops)?;
    let ticket = vox_core::auth::Ticket {
        claims: vox_core::auth::Claims { account: me, name, character, issued: t, expires: t + vox_core::auth::TICKET_LIFETIME },
        world: s.world.clone(),
        // a session starts its players at its spawn, whatever a ticket says (vox-server's tickets_only)
        arrive: [0.0; 3],
        nonce: u64::from_le_bytes(nonce),
        motion: vox_core::travel::Motion { velocity: [0.0; 3], yaw: 0.0 },
    };
    let signed = vox_core::auth::sign_ticket(&ticket, &d.0.key);
    Ok(json!({ "world": s.world, "url": format!("/w/{}/ws", s.world), "ticket": signed, "packs": packs }))
}

/// `GET /api/sessions`: the live sessions the person may join, theirs first.
pub(super) async fn list(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let rows: Vec<Row> = {
        let mut q = db
            .prepare(&format!(
                "SELECT {COLUMNS} FROM world_sessions s WHERE s.ended IS NULL AND s.ends > ?2 AND (
                     s.owner = ?1
                     OR EXISTS (SELECT 1 FROM session_guests g WHERE g.session = s.id AND g.account = ?1)
                     OR (s.visibility = 'friends' AND EXISTS (SELECT 1 FROM friends f WHERE f.a = s.owner AND f.b = ?1))
                     OR (s.visibility = 'crew' AND EXISTS (SELECT 1 FROM crew_members m WHERE m.crew = s.crew AND m.account = ?1)))
                 ORDER BY (s.owner = ?1) DESC, s.created DESC LIMIT ?3"
            ))
            .map_err(oops)?;
        q.query_map(params![me as i64, now() as i64, LISTED], row).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?
    };
    // a release they may no longer see (withdrawn, or past their age) is left out
    let shown: Vec<Value> = rows
        .iter()
        .filter(|s| crate::urn::of(&db, "release", &s.release.to_string()).is_some_and(|u| crate::releases::playable(&db, &u, me).is_ok()))
        .map(|s| view(&db, s, me))
        .collect();
    Ok(Json(json!({ "sessions": shown })))
}
