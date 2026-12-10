//! Invite links (ADR 0012 and 0013, C5): a link that lets whoever opens it into a workspace, a crew
//! or a live session, with an alpha code in it when sign-up is gated.
//!
//! - **A link** is `/i/<token>`, the token 128 random bits as 32 hex digits. Only its SHA-256 is
//!   stored, so the link is shown once, when it is made, and never again; like an alpha code it
//!   has no URN (ADR 0010, "secrets get no URN"). It has uses, an expiry and an inviter.
//! - **Who invites:** to a workspace, a member who may `Invite` there (not to a personal one); to a
//!   crew, a member, and for a party its leader; to a session, its launcher. Checked again when the
//!   link is used, so someone who lost the right stops letting people in.
//! - **What it does:** a workspace adds the person with no role (they play and see what is
//!   internal); a crew adds them as a member; a session lets them join whatever its visibility, and
//!   the answer carries their ticket, so the link takes them straight into the world.
//! - **Uses** are spent once per person, in the same transaction as the joining; the same person
//!   opening it again spends nothing.
//! - **Alpha:** with `alpha: true` the link also carries a new alpha code (alpha.rs, within the
//!   inviter's quota) with the same uses and expiry, as `?alpha=<code>`, which the sign-up form
//!   takes. Revoking the link spends the code.
//!
//! API (JSON, signed in unless noted): `POST /api/invites {kind, target, uses?, days?, alpha?}`
//! (the link, once), `GET /api/invites` (yours, without their links), `POST /api/invites/revoke
//! {id}`, `GET /api/invites/{token}` (what it is for, signed out is fine), `POST
//! /api/invites/{token}/accept`.

use std::net::SocketAddr;

use axum::{
    Json,
    extract::{ConnectInfo, Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::workspaces::Action;
use crate::{ApiError, Directory, Res, bad, json_only, now};

/// Uses of one link at most, and when none are asked for.
const USES_MOST: u32 = 100;
const USES: u32 = 1;
/// Days a link lasts at most, and when none are asked for (a session's link ends with it).
const DAYS_MOST: u32 = 30;
const DAYS: u32 = 7;
/// Links one person may hold open at once.
const OPEN_MOST: i64 = 50;
/// Links one person may make, and looks one address may take, in the rate window.
const MAKES: u32 = 30;
const LOOKS: u32 = 60;
/// Links listed at most.
const LISTED: i64 = 200;
const KINDS: &[&str] = &["workspace", "crew", "session"];

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "there's no such invite".into())
}

fn spent() -> ApiError {
    ApiError(StatusCode::GONE, "that invite has run out".into())
}

/// Makes the tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS invites (
             id INTEGER PRIMARY KEY, hash TEXT NOT NULL UNIQUE, kind TEXT NOT NULL, target TEXT NOT NULL,
             inviter INTEGER NOT NULL, uses_total INTEGER NOT NULL, uses_left INTEGER NOT NULL,
             expires INTEGER NOT NULL, alpha_code INTEGER, created INTEGER NOT NULL, revoked INTEGER);
         CREATE INDEX IF NOT EXISTS invites_inviter ON invites (inviter, created);
         CREATE TABLE IF NOT EXISTS invite_accepts (
             invite INTEGER NOT NULL, account INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (invite, account));",
    )
    .map_err(|e| e.to_string())
}

/// A new token: 32 lower-case hex digits.
fn new_token() -> Res<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(oops)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// A token as typed, if it has a token's shape (anything else is no invite, without a lookup).
fn token_hash(token: &str) -> Res<String> {
    let t = token.trim().to_ascii_lowercase();
    if t.len() != 32 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(missing());
    }
    Ok(crate::util::sha(&t))
}

/// The row id of what an invite of `kind` to `urn` is for.
fn key_of(db: &Connection, kind: &str, urn: &str) -> Res<i64> {
    let (k, key) = crate::urn::find(db, urn).ok_or_else(|| bad(format!("that isn't a {kind}")))?;
    if k != kind {
        return Err(bad(format!("that isn't a {kind}")));
    }
    key.parse().map_err(|_| bad(format!("that isn't a {kind}")))
}

/// Checks `inviter` may invite people to `urn` (of `kind`) now. The latest a link to it may last:
/// a session's end, otherwise no limit.
fn may_invite(db: &Connection, kind: &str, urn: &str, inviter: u64) -> Res<Option<i64>> {
    let refused = || ApiError(StatusCode::FORBIDDEN, "you can't invite people there".into());
    match kind {
        "workspace" => {
            let id = crate::workspaces::id_of(db, urn)?;
            let personal: i64 = db.query_row("SELECT personal FROM workspaces WHERE id = ?1", params![id], |r| r.get(0)).map_err(oops)?;
            if personal == 1 || !crate::workspaces::may(db, inviter, Action::Invite, id) {
                return Err(refused());
            }
            Ok(None)
        }
        "crew" => {
            crate::people::may_invite_crew(db, key_of(db, "crew", urn)?, inviter)?;
            Ok(None)
        }
        "session" => {
            let id = crate::sessions::owned(db, urn, inviter)?;
            Ok(db.query_row("SELECT ends FROM world_sessions WHERE id = ?1", params![id], |r| r.get(0)).optional().map_err(oops)?)
        }
        _ => Err(bad("an invite is to a workspace, a crew or a session")),
    }
}

#[derive(Deserialize)]
pub(super) struct Make {
    kind: String,
    target: String,
    #[serde(default)]
    uses: Option<u32>,
    #[serde(default)]
    days: Option<u32>,
    #[serde(default)]
    alpha: bool,
}

/// `POST /api/invites {kind, target, uses?, days?, alpha?}`: a new link (see the module's notes).
pub(super) async fn make(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Make>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    crate::email::require(&d, me)?;
    if !KINDS.contains(&b.kind.as_str()) {
        return Err(bad("an invite is to a workspace, a crew or a session"));
    }
    let uses = b.uses.unwrap_or(USES);
    let days = b.days.unwrap_or(DAYS);
    if !(1..=USES_MOST).contains(&uses) || !(1..=DAYS_MOST).contains(&days) {
        return Err(bad(format!("1 to {USES_MOST} uses, lasting 1 to {DAYS_MOST} days")));
    }
    if d.tried_up_to(&format!("invite:{me}"), MAKES) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "that's a lot of invites: try again in a few minutes".into()));
    }
    let token = new_token()?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let t = now() as i64;
    let latest = may_invite(&db, &b.kind, &b.target, me)?;
    let expires = (t + i64::from(days) * 86400).min(latest.unwrap_or(i64::MAX));
    let quota = d.setting_num_in(&db, "alpha_quota_per_month");
    let (id, code) = crate::site::atomically(&db, || {
        let open: i64 = db
            .query_row("SELECT count(*) FROM invites WHERE inviter = ?1 AND revoked IS NULL AND uses_left > 0 AND expires > ?2", params![me as i64, t], |r| r.get(0))
            .map_err(oops)?;
        if open >= OPEN_MOST {
            return Err(ApiError(StatusCode::FORBIDDEN, format!("{OPEN_MOST} open invites is the most: revoke one first")));
        }
        // the code lasts as long as the link, in whole days, at least one
        let code = if b.alpha {
            let code_days = u32::try_from((expires - t + 86399) / 86400).unwrap_or(days).clamp(1, days);
            Some(crate::alpha::issue_code(quota, &db, me, uses, code_days)?)
        } else {
            None
        };
        db.execute(
            "INSERT INTO invites (hash, kind, target, inviter, uses_total, uses_left, expires, alpha_code, created) VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7, ?8)",
            params![crate::util::sha(&token), b.kind, b.target, me as i64, uses, expires, code.as_ref().map(|c| c.0), t],
        )
        .map_err(oops)?;
        let id = db.last_insert_rowid();
        crate::site::audit(&db, Some(me), "invite.make", &b.target, &format!("invite:{id} {uses} uses{}", if b.alpha { ", alpha" } else { "" }))?;
        Ok((id, code.map(|c| c.1)))
    })?;
    let link = match &code {
        Some(c) => format!("/i/{token}?alpha={c}"),
        None => format!("/i/{token}"),
    };
    Ok(Json(json!({ "id": id, "link": link, "kind": b.kind, "target": b.target, "uses": uses, "expires": expires, "alpha": code.is_some() })))
}

/// An invite as stored.
struct Row {
    id: i64,
    kind: String,
    target: String,
    inviter: u64,
    uses_left: i64,
    expires: i64,
    revoked: Option<i64>,
}

fn by_token(db: &Connection, token: &str) -> Res<Row> {
    db.query_row(
        "SELECT id, kind, target, inviter, uses_left, expires, revoked FROM invites WHERE hash = ?1",
        params![token_hash(token)?],
        |r| {
            Ok(Row {
                id: r.get(0)?,
                kind: r.get(1)?,
                target: r.get(2)?,
                inviter: r.get::<_, i64>(3)? as u64,
                uses_left: r.get(4)?,
                expires: r.get(5)?,
                revoked: r.get(6)?,
            })
        },
    )
    .optional()
    .map_err(oops)?
    .ok_or_else(missing)
}

impl Row {
    fn open(&self) -> bool {
        self.revoked.is_none() && self.uses_left > 0 && self.expires > now() as i64
    }
}

/// What a link is for, as anyone holding it may see: the name of the workspace or crew, or the
/// session's world if its listing is public (an unlisted or age-locked one stays "a world").
fn target_name(db: &Connection, i: &Row) -> Res<String> {
    let name: Option<String> = match i.kind.as_str() {
        "workspace" => {
            let id = crate::workspaces::id_of(db, &i.target).map_err(|_| spent())?;
            db.query_row("SELECT name FROM workspaces WHERE id = ?1", params![id], |r| r.get(0)).optional().map_err(oops)?
        }
        "crew" => {
            let id = key_of(db, "crew", &i.target).map_err(|_| spent())?;
            db.query_row("SELECT name FROM crews WHERE id = ?1", params![id], |r| r.get(0)).optional().map_err(oops)?
        }
        _ => {
            let (_, listing) = crate::sessions::live_target(db, &i.target).map_err(|_| spent())?;
            let public = crate::listings::seen_id(db, listing, None).is_some();
            let title = if public { db.query_row("SELECT title FROM listings WHERE id = ?1", params![listing], |r| r.get(0)).optional().map_err(oops)? } else { None };
            Some(title.unwrap_or_else(|| "a world".into()))
        }
    };
    name.ok_or_else(spent)
}

/// `GET /api/invites/{token}`: what a link is for and who sent it (signed out is fine).
pub(super) async fn look(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, Path(token): Path<String>) -> Res<Json<Value>> {
    if d.tried_up_to(&format!("invite-look:{}", d.visitor(addr, &h)), LOOKS) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let i = by_token(&db, &token)?;
    if !i.open() {
        return Err(spent());
    }
    let name = target_name(&db, &i)?;
    let inviter: Option<String> = db.query_row("SELECT name FROM accounts WHERE id = ?1", params![i.inviter as i64], |r| r.get(0)).optional().map_err(oops)?;
    Ok(Json(json!({ "kind": i.kind, "name": name, "inviter": inviter, "expires": i.expires })))
}

/// `POST /api/invites/{token}/accept`: joins what the link is for (see the module's notes). For a
/// session the answer carries the ticket in, as `POST /api/sessions/{urn}/join` gives it; if that
/// can't be had just now the person is let in all the same and joins from their sessions.
pub(super) async fn accept(State(d): State<Directory>, h: HeaderMap, Path(token): Path<String>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, name) = d.who(&h)?;
    let i = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let i = by_token(&db, &token)?;
        if i.inviter == me {
            return Err(bad("that's your own invite"));
        }
        crate::site::atomically(&db, || {
            let again = db.query_row("SELECT 1 FROM invite_accepts WHERE invite = ?1 AND account = ?2", params![i.id, me as i64], |_| Ok(())).optional().map_err(oops)?.is_some();
            if !again && !i.open() {
                return Err(spent());
            }
            // the inviter may still invite there? (removed from the workspace, the session ended)
            may_invite(&db, &i.kind, &i.target, i.inviter).map_err(|_| spent())?;
            match i.kind.as_str() {
                "workspace" => {
                    crate::workspaces::join(&db, crate::workspaces::id_of(&db, &i.target)?, me)?;
                }
                "crew" => {
                    crate::people::join_crew(&db, key_of(&db, "crew", &i.target)?, me)?;
                }
                _ => crate::sessions::add_guest(&db, crate::sessions::live_target(&db, &i.target)?.0, me)?,
            }
            if !again {
                let n = db
                    .execute("UPDATE invites SET uses_left = uses_left - 1 WHERE id = ?1 AND uses_left > 0 AND revoked IS NULL AND expires > ?2", params![i.id, now() as i64])
                    .map_err(oops)?;
                if n == 0 {
                    return Err(spent());
                }
                db.execute("INSERT INTO invite_accepts (invite, account, at) VALUES (?1, ?2, ?3)", params![i.id, me as i64, now() as i64]).map_err(oops)?;
                crate::site::audit(&db, Some(me), "invite.accept", &i.target, &format!("invite:{}", i.id))?;
            }
            Ok(())
        })?;
        i
    };
    let mut answer = json!({ "kind": i.kind, "target": i.target, "joined": true });
    if i.kind == "session" {
        match crate::sessions::ticket(&d, &i.target, me, name).await {
            Ok(t) => answer["join"] = t,
            Err(ApiError(_, why)) => answer["why"] = json!(why),
        }
    }
    Ok(Json(answer))
}

/// `GET /api/invites`: the links you made, newest first, without their tokens.
pub(super) async fn mine(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut q = db
        .prepare(
            "SELECT i.id, i.kind, i.target, i.uses_total, i.uses_left, i.expires, i.alpha_code IS NOT NULL, i.created, i.revoked,
                    (SELECT count(*) FROM invite_accepts a WHERE a.invite = i.id)
             FROM invites i WHERE i.inviter = ?1 ORDER BY i.created DESC, i.id DESC LIMIT ?2",
        )
        .map_err(oops)?;
    let t = now() as i64;
    let invites: Vec<Value> = q
        .query_map(params![me as i64, LISTED], |r| {
            let (left, expires, revoked): (i64, i64, Option<i64>) = (r.get(4)?, r.get(5)?, r.get(8)?);
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "kind": r.get::<_, String>(1)?,
                "target": r.get::<_, String>(2)?,
                "uses": r.get::<_, i64>(3)?,
                "uses_left": left,
                "expires": expires,
                "alpha": r.get::<_, bool>(6)?,
                "created": r.get::<_, i64>(7)?,
                "revoked": revoked,
                "accepted": r.get::<_, i64>(9)?,
                "open": revoked.is_none() && left > 0 && expires > t,
            }))
        })
        .map_err(oops)?
        .collect::<Result<_, _>>()
        .map_err(oops)?;
    Ok(Json(json!({ "invites": invites })))
}

#[derive(Deserialize)]
pub(super) struct Revoke {
    id: i64,
}

/// `POST /api/invites/revoke {id}`: closes a link of yours, and spends its alpha code.
pub(super) async fn revoke(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Revoke>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::site::atomically(&db, || {
        let n = db.execute("UPDATE invites SET revoked = ?3 WHERE id = ?1 AND inviter = ?2 AND revoked IS NULL", params![b.id, me as i64, now() as i64]).map_err(oops)?;
        if n == 0 {
            return Err(missing());
        }
        db.execute("UPDATE alpha_codes SET uses_left = 0 WHERE id = (SELECT alpha_code FROM invites WHERE id = ?1)", params![b.id]).map_err(oops)?;
        crate::site::audit(&db, Some(me), "invite.revoke", &format!("invite:{}", b.id), "")
    })?;
    Ok(Json(json!({ "revoked": true })))
}
