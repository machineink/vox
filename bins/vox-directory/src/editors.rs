//! Who may edit a world in the advanced editor (docs/design/world-editor.md, *Who may edit
//! what*), as workspaces say (ADR 0012, B9.3).
//!
//! - **A world belongs to a workspace** (`world_workspaces`). Its builders edit it, its admins
//!   share it, its owners issue its currency and move it to another workspace. Every check goes
//!   through `workspaces::may`.
//! - **A world can be shared** with accounts outside its workspace (`world_shares`, at most
//!   [`MAX_EDITORS`]): they edit it, and nothing more.
//! - What was there before (`world_owners`, `world_editors`, one account each) is folded in once
//!   ([`fold`]): an owner's world goes to their personal workspace, its editors become shares. The
//!   old tables are left as they were, unread.
//!
//! Players (signed in): `POST /api/worlds/editors {world, name, grant}` (an admin of the world's
//! workspace shares or unshares it), `GET /api/worlds/editors?world=` (anyone who may edit sees
//! the names shared with), `POST /api/worlds/workspace {world, workspace}` (an owner of the
//! world's workspace moves it to one they own too). World servers (with the world secret): `GET
//! /api/world/{id}/editor?account=` says whether that account may make advanced edits there.
//!
//! Rights are kept under `rights_key`: a planet's tiles share its listed world's (ADR 0008).

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::workspaces::{Action, may};
use crate::{ApiError, Directory, Res, bad, json_only, people};

/// How many accounts one world may be shared with (its workspace's builders aren't counted).
pub const MAX_EDITORS: usize = 32;
/// The counter that records the fold of the old owners and editors (1 once done).
const FOLDED: &str = "worlds_in_workspaces";

fn no(code: StatusCode, s: impl Into<String>) -> ApiError {
    ApiError(code, s.into())
}

fn oops<E>(_: E) -> ApiError {
    no(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again")
}

/// Makes the tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS world_workspaces (world TEXT PRIMARY KEY, workspace INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS world_workspaces_workspace ON world_workspaces (workspace);
         CREATE TABLE IF NOT EXISTS world_shares (world TEXT NOT NULL, account INTEGER NOT NULL, PRIMARY KEY (world, account));",
    )
    .map_err(|e| e.to_string())
}

/// Once: every owned world goes to its owner's personal workspace, every editor becomes a share.
/// Runs after the Void's rename (which still writes the old tables). Returns whether it ran.
pub(super) fn fold(db: &Connection) -> Result<bool, String> {
    let e = |e: rusqlite::Error| e.to_string();
    if db.query_row("SELECT value FROM counters WHERE name = ?1", [FOLDED], |r| r.get::<_, i64>(0)).optional().map_err(e)?.is_some() {
        return Ok(false);
    }
    let tx = db.unchecked_transaction().map_err(e)?;
    tx.execute_batch(
        "INSERT OR IGNORE INTO world_workspaces (world, workspace)
             SELECT o.world, m.workspace FROM world_owners o
             JOIN workspace_members m ON m.account = o.account
             JOIN workspaces w ON w.id = m.workspace AND w.personal = 1;
         INSERT OR IGNORE INTO world_shares (world, account) SELECT world, account FROM world_editors;",
    )
    .map_err(e)?;
    tx.execute("INSERT INTO counters (name, value) VALUES (?1, 1)", [FOLDED]).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(true)
}

/// The workspace that owns `world` (a rights key), if one does.
pub(crate) fn workspace_of(db: &Connection, world: &str) -> Res<Option<i64>> {
    db.query_row("SELECT workspace FROM world_workspaces WHERE world = ?1", params![world], |r| r.get(0)).optional().map_err(oops)
}

/// May `account` do `action` in the workspace that owns `world`? No workspace: nobody may.
pub(crate) fn may_world(db: &Connection, account: u64, action: Action, world: &str) -> Res<bool> {
    Ok(workspace_of(db, world)?.is_some_and(|w| may(db, account, action, w)))
}

/// The account whose personal workspace owns `world`: the world's one owner, as worlds had before
/// workspaces. None for a world a team's workspace owns, or nobody's.
pub(crate) fn owner_of(db: &Connection, world: &str) -> Res<Option<u64>> {
    let owner: Option<i64> = db
        .query_row(
            "SELECT m.account FROM world_workspaces ww JOIN workspaces w ON w.id = ww.workspace AND w.personal = 1
             JOIN workspace_members m ON m.workspace = w.id WHERE ww.world = ?1",
            params![world],
            |r| r.get(0),
        )
        .optional()
        .map_err(oops)?;
    Ok(owner.map(|a| a as u64))
}

fn shared_with(db: &Connection, world: &str, account: u64) -> Res<bool> {
    Ok(db.query_row("SELECT 1 FROM world_shares WHERE world = ?1 AND account = ?2", params![world, account as i64], |_| Ok(())).optional().map_err(oops)?.is_some())
}

/// May `account` make advanced edits in `world`: a builder of its workspace, or shared with.
pub(crate) fn may_edit(db: &Connection, account: u64, world: &str) -> Res<bool> {
    Ok(may_world(db, account, Action::Edit, world)? || shared_with(db, world, account)?)
}

/// The names the world is shared with, by name.
fn share_names(db: &Connection, world: &str) -> Res<Vec<String>> {
    let mut st = db
        .prepare("SELECT a.name FROM world_shares e JOIN accounts a ON a.id = e.account WHERE e.world = ?1 ORDER BY a.name COLLATE NOCASE")
        .map_err(oops)?;
    let names = st.query_map(params![world], |r| r.get(0)).map_err(oops)?.flatten().collect();
    Ok(names)
}

/// Everyone but [`owner_of`] who may edit the world: its workspace's builders and the accounts it
/// is shared with (for the rules a world server fetches, and the pack gate).
pub(crate) fn editor_ids(db: &Connection, world: &str) -> Res<Vec<u64>> {
    let owner = owner_of(db, world)?;
    let mut ids: Vec<u64> = {
        let mut st = db.prepare("SELECT account FROM world_shares WHERE world = ?1").map_err(oops)?;
        st.query_map(params![world], |r| r.get::<_, i64>(0)).map_err(oops)?.flatten().map(|a| a as u64).collect()
    };
    if let Some(w) = workspace_of(db, world)? {
        let mut st = db.prepare("SELECT account FROM workspace_members WHERE workspace = ?1").map_err(oops)?;
        let members: Vec<u64> = st.query_map(params![w], |r| r.get::<_, i64>(0)).map_err(oops)?.flatten().map(|a| a as u64).collect();
        ids.extend(members.into_iter().filter(|a| may(db, *a, Action::Edit, w)));
    }
    ids.retain(|a| Some(*a) != owner);
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// An owned world: its id, its workspace's URN, its currency's code.
pub(crate) type Owned = (String, Option<String>, Option<String>);

/// The worlds in workspaces `account` is an owner of: each world, its workspace's URN, and its
/// currency's code if it has one (for `/api/feats`).
pub(crate) fn owned(db: &Connection, account: u64) -> Res<Vec<Owned>> {
    let mut st = db
        .prepare(
            "SELECT ww.world, ww.workspace, c.code FROM world_workspaces ww
             JOIN workspace_members m ON m.workspace = ww.workspace AND m.account = ?1
             LEFT JOIN currencies c ON c.world = ww.world ORDER BY ww.world",
        )
        .map_err(oops)?;
    let rows: Vec<(String, i64, Option<String>)> = st.query_map(params![account as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(oops)?.flatten().collect();
    Ok(rows
        .into_iter()
        .filter(|(_, ws, _)| may(db, account, Action::Billing, *ws))
        .map(|(w, ws, code)| (w, crate::urn::of(db, "workspace", &ws.to_string()), code))
        .collect())
}

/// Puts `world` in workspace `workspace` (the operators' `own_world`, and moving one).
pub(crate) fn put_in(db: &Connection, world: &str, workspace: i64) -> Res<()> {
    db.execute(
        "INSERT INTO world_workspaces (world, workspace) VALUES (?1, ?2) ON CONFLICT(world) DO UPDATE SET workspace = ?2",
        params![world, workspace],
    )
    .map_err(oops)?;
    Ok(())
}

fn world_urn(db: &Connection, key: &str) -> Res<String> {
    crate::urn::of(db, "world", key).ok_or_else(|| oops(()))
}

#[derive(Deserialize)]
pub(crate) struct Change {
    world: String,
    /// the account's name, as players know each other
    name: String,
    grant: bool,
}

/// An admin of the world's workspace shares the world with someone for editing, or stops.
pub(crate) async fn change(State(d): State<Directory>, h: HeaderMap, Json(c): Json<Change>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    d.world(&c.world)?;
    // a planet's tiles share one workspace and one set of shares (see `Directory::rights_key`)
    let key = d.rights_key(&c.world);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if !may_world(&db, me, Action::ManageMembers, &key)? {
        return Err(no(StatusCode::FORBIDDEN, "only an admin of the world's workspace shares it"));
    }
    let (who, name) = people::named(&db, &c.name)?;
    if may_world(&db, who, Action::Edit, &key)? {
        return Err(bad(format!("{name} edits it through its workspace already")));
    }
    let urn = world_urn(&db, &key)?;
    crate::site::atomically(&db, || {
        if c.grant {
            if !shared_with(&db, &key, who)? {
                let count: i64 = db.query_row("SELECT COUNT(*) FROM world_shares WHERE world = ?1", params![key], |r| r.get(0)).map_err(oops)?;
                if count as usize >= MAX_EDITORS {
                    return Err(bad(format!("a world is shared with {MAX_EDITORS} accounts at most")));
                }
                db.execute("INSERT INTO world_shares (world, account) VALUES (?1, ?2)", params![key, who as i64]).map_err(oops)?;
                crate::site::audit(&db, Some(me), "world.share", &urn, &crate::urn::user(&db, who).unwrap_or_default())?;
            }
        } else if db.execute("DELETE FROM world_shares WHERE world = ?1 AND account = ?2", params![key, who as i64]).map_err(oops)? > 0 {
            crate::site::audit(&db, Some(me), "world.unshare", &urn, &crate::urn::user(&db, who).unwrap_or_default())?;
        }
        Ok(())
    })?;
    Ok(Json(json!({ "world": c.world, "changed": name, "granted": c.grant, "editors": share_names(&db, &key)? })))
}

#[derive(Deserialize)]
pub(crate) struct WorldQuery {
    world: String,
}

/// The names a world is shared with, and its workspace, for anyone who may edit it.
pub(crate) async fn list(State(d): State<Directory>, h: HeaderMap, Query(q): Query<WorldQuery>) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    d.world(&q.world)?;
    let key = d.rights_key(&q.world);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if !may_edit(&db, me, &key)? {
        return Err(no(StatusCode::FORBIDDEN, "only those who may edit the world see who it is shared with"));
    }
    // a share holder outside the workspace isn't told which workspace it is
    let workspace = match workspace_of(&db, &key)? {
        Some(w) if may(&db, me, Action::ViewInternal, w) => crate::urn::of(&db, "workspace", &w.to_string()),
        _ => None,
    };
    Ok(Json(json!({ "world": q.world, "workspace": workspace, "editors": share_names(&db, &key)? })))
}

#[derive(Deserialize)]
pub(crate) struct Move {
    world: String,
    /// the URN of the workspace it goes to
    workspace: String,
}

/// An owner of the world's workspace moves the world to another workspace they own. Its shares
/// stay; the builders who edit it are the new workspace's.
pub(crate) async fn move_to(State(d): State<Directory>, h: HeaderMap, Json(m): Json<Move>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    d.world(&m.world)?;
    let key = d.rights_key(&m.world);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if !may_world(&db, me, Action::Transfer, &key)? {
        return Err(no(StatusCode::FORBIDDEN, "only an owner of the world's workspace moves it"));
    }
    // a workspace you aren't an owner of looks like one that isn't there
    let gone = || no(StatusCode::NOT_FOUND, "there's no such workspace");
    let to: i64 = match crate::urn::find(&db, &m.workspace) {
        Some((kind, k)) if kind == "workspace" => k.parse().map_err(|_| gone())?,
        _ => return Err(gone()),
    };
    if !may(&db, me, Action::Transfer, to) {
        return Err(gone());
    }
    let urn = world_urn(&db, &key)?;
    crate::site::atomically(&db, || {
        put_in(&db, &key, to)?;
        crate::site::audit(&db, Some(me), "world.move", &urn, &m.workspace)
    })?;
    Ok(Json(json!({ "world": m.world, "workspace": m.workspace })))
}

#[derive(Deserialize)]
pub(crate) struct Ask {
    /// the signed-in account making the edit (none: a guest, who may edit nothing here)
    account: Option<u64>,
}

/// For a world server (with the world secret): may this account make advanced edits in the
/// world? 404 when there's no such world; `false` for a guest or anyone who may not.
pub(crate) async fn check(State(d): State<Directory>, h: HeaderMap, Path(world): Path<String>, Query(q): Query<Ask>) -> Res<Json<Value>> {
    d.from_world(&h)?;
    d.known_world(&world).map_err(|_| no(StatusCode::NOT_FOUND, "there's no such world"))?;
    let Some(account) = q.account else {
        return Ok(Json(json!({ "editor": false })));
    };
    let key = d.rights_key(&world);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    Ok(Json(json!({ "editor": may_edit(&db, account, &key)? })))
}
