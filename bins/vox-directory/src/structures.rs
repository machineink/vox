//! Structures and who may do what with them (the rules are `vox_core::entitle`; this keeps the
//! records and answers for them).
//!
//! A structure is a name, its maker and **versions**: each a hash naming an immutable blob
//! (docs/design/world-format.md, *Structures*); the newest is its head.
//!
//! **A workspace owns it** (ADR 0012, B9.3b; `structure_workspaces`): any member may use it, its
//! builders save versions, its admins share it with named accounts, its content managers open it
//! to everyone (use or copy, never edit), its owners delete it and move it to another workspace
//! they own. A structure is made, or copied, into the maker's personal workspace unless they name
//! one where they may upload; structures made before workspaces were folded into their owner's
//! personal workspace once, so a personal structure behaves as it always did. Shares hold **use**
//! (place it), **copy** (make one of your own) or **edit** (save new versions).
//!
//! - Players (signed in): `POST /api/structures` make one, `GET /api/structures` the ones their
//!   workspaces own or are shared with them, `GET /api/structures/{id}`, `POST …/version` (edit),
//!   `…/grant`, `…/public`, `…/copy`, `…/delete`, `…/workspace` (move).
//! - World servers (with the world secret): `GET /api/world/structures/{id}?account=&version=`
//!   says whether that account may place that version, before the world places it.
//!
//! Someone with no right to a structure is told it doesn't exist, not that it's forbidden:
//! its existence is the owner's business.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use vox_core::entitle::{Entitlements, Right};

use crate::workspaces::{Action, may};
use crate::{ApiError, Directory, Res, bad, json_only, now};

/// Done once: structures made before workspaces put in their owner's personal workspace.
const FOLDED: &str = "structures_in_workspaces";
/// The entitlements' owner: no account (ids start at 1). What a workspace's members may do comes
/// from their roles, not from being this owner; the entitlements keep the shares and the public.
const NOBODY: u64 = 0;

/// How many structures one account may own (made or copied).
pub const MAX_OWNED: i64 = 200;
/// How many versions a structure keeps in its history.
pub const MAX_VERSIONS: i64 = 500;

fn no(code: StatusCode, s: impl Into<String>) -> ApiError {
    ApiError(code, s.into())
}

fn oops<E>(_: E) -> ApiError {
    no(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again")
}

fn missing() -> ApiError {
    no(StatusCode::NOT_FOUND, "there's no such structure")
}

/// A version is the hash of its blob: 32 lower-case hex digits.
fn check_version(v: &str) -> Res<String> {
    if v.len() == 32 && v.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        Ok(v.to_string())
    } else {
        Err(bad("a version is the 32 hex digits of its hash"))
    }
}

fn check_name(n: &str) -> Res<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 48 || n.chars().any(|c| c.is_control()) {
        return Err(bad("a structure's name is 1 to 48 characters"));
    }
    Ok(n.to_string())
}

fn parse_right(s: &str) -> Res<Right> {
    Right::parse(s).ok_or_else(|| bad("a right is use, copy or edit"))
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS structure_workspaces (structure INTEGER PRIMARY KEY, workspace INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS structure_workspaces_workspace ON structure_workspaces (workspace);",
    )
    .map_err(|e| e.to_string())
}

/// Once: every structure goes to its owner's personal workspace. Returns whether it ran.
pub(super) fn fold(db: &Connection) -> Result<bool, String> {
    let e = |e: rusqlite::Error| e.to_string();
    if db.query_row("SELECT value FROM counters WHERE name = ?1", [FOLDED], |r| r.get::<_, i64>(0)).optional().map_err(e)?.is_some() {
        return Ok(false);
    }
    let tx = db.unchecked_transaction().map_err(e)?;
    tx.execute_batch(
        "INSERT OR IGNORE INTO structure_workspaces (structure, workspace)
             SELECT s.id, m.workspace FROM structures s
             JOIN workspace_members m ON m.account = s.owner
             JOIN workspaces w ON w.id = m.workspace AND w.personal = 1;",
    )
    .map_err(e)?;
    tx.execute("INSERT INTO counters (name, value) VALUES (?1, 1)", [FOLDED]).map_err(e)?;
    tx.commit().map_err(e)?;
    Ok(true)
}

/// The personal workspace of `account`.
fn personal(db: &Connection, account: u64) -> Res<i64> {
    db.query_row(
        "SELECT w.id FROM workspaces w JOIN workspace_members m ON m.workspace = w.id WHERE w.personal = 1 AND m.account = ?1",
        params![account as i64],
        |r| r.get(0),
    )
    .map_err(oops)
}

/// The workspace a URN names, if `account` may do `action` there; otherwise it looks like none.
fn workspace_named(db: &Connection, urn: &str, account: u64, action: Action) -> Res<i64> {
    let gone = || no(StatusCode::NOT_FOUND, "there's no such workspace");
    let ws: i64 = match crate::urn::find(db, urn) {
        Some((kind, k)) if kind == "workspace" => k.parse().map_err(|_| gone())?,
        _ => return Err(gone()),
    };
    if may(db, account, action, ws) { Ok(ws) } else { Err(gone()) }
}

/// A structure as one account holds it: what its shares and the public give, and what its
/// workspace gives that account.
pub(crate) struct Held {
    pub(crate) name: String,
    pub(crate) version: String,
    e: Entitlements,
    workspace: Option<i64>,
    /// as a member of the workspace: use, or edit for its builders
    member: Option<Right>,
    /// may share it (an admin), open it to everyone (a content manager), delete and move it (an owner)
    share: bool,
    publish: bool,
    delete: bool,
}

impl Held {
    /// The most the account may do: the larger of its share, the public's, and its membership.
    fn right(&self, account: Option<u64>) -> Option<Right> {
        self.e.right_of(account).max(self.member)
    }

    fn allows(&self, account: Option<u64>, need: Right) -> bool {
        self.right(account).is_some_and(|r| r >= need)
    }
}

/// A structure as `account` holds it; 404 if there's no such structure.
fn load(db: &Connection, id: i64, account: Option<u64>) -> Res<Held> {
    let row: Option<(Option<String>, String, String, Option<i64>)> = db
        .query_row(
            "SELECT s.public, s.name, s.version, sw.workspace FROM structures s
             LEFT JOIN structure_workspaces sw ON sw.structure = s.id WHERE s.id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(oops)?;
    let (public, name, version, workspace) = row.ok_or_else(missing)?;
    let mut e = Entitlements::new(NOBODY);
    e.public = public.as_deref().and_then(Right::parse);
    let mut st = db.prepare("SELECT account, right FROM structure_grants WHERE structure = ?1").map_err(oops)?;
    let rows = st.query_map(params![id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(oops)?;
    for (a, r) in rows.flatten() {
        if let Some(r) = Right::parse(&r) {
            e.grants.insert(a as u64, r);
        }
    }
    let can = |action| matches!((account, workspace), (Some(a), Some(w)) if may(db, a, action, w));
    let member = if can(Action::Edit) {
        Some(Right::Edit)
    } else if can(Action::Play) {
        Some(Right::Use)
    } else {
        None
    };
    Ok(Held { name, version, e, workspace, member, share: can(Action::ManageMembers), publish: can(Action::SetVisibility), delete: can(Action::Delete) })
}

/// The structure, if `account` may do at least `need` with it: 404 if not (or there's none).
pub(crate) fn allowed(db: &Connection, id: i64, account: Option<u64>, need: Right) -> Res<Held> {
    let held = load(db, id, account)?;
    if held.allows(account, need) { Ok(held) } else { Err(missing()) }
}

/// Puts structure `id` in `workspace`.
fn put_in(db: &Connection, id: i64, workspace: i64) -> Res<()> {
    db.execute(
        "INSERT INTO structure_workspaces (structure, workspace) VALUES (?1, ?2) ON CONFLICT(structure) DO UPDATE SET workspace = ?2",
        params![id, workspace],
    )
    .map_err(oops)?;
    Ok(())
}

fn owned_count(db: &Connection, owner: u64) -> Res<i64> {
    db.query_row("SELECT COUNT(*) FROM structures WHERE owner = ?1", params![owner as i64], |r| r.get(0)).map_err(oops)
}

#[derive(Deserialize)]
pub(crate) struct Make {
    name: String,
    version: String,
    /// the workspace to make it in, by URN (one where you may upload); yours if left out
    workspace: Option<String>,
}

/// Make a structure from a version (a blob already stored), in the maker's personal workspace or
/// one they name where they may upload.
pub(crate) async fn make(State(d): State<Directory>, h: HeaderMap, Json(m): Json<Make>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    crate::email::require(&d, me)?;
    let (name, version) = (check_name(&m.name)?, check_version(&m.version)?);
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let tx = db.transaction().map_err(oops)?;
    let workspace = match &m.workspace {
        Some(urn) => workspace_named(&tx, urn, me, Action::Upload)?,
        None => personal(&tx, me)?,
    };
    if owned_count(&tx, me)? >= MAX_OWNED {
        return Err(bad(format!("you have {MAX_OWNED} structures already")));
    }
    let t = now() as i64;
    tx.execute(
        "INSERT INTO structures (name, owner, public, version, derived_from, created, updated) VALUES (?1, ?2, NULL, ?3, NULL, ?4, ?4)",
        params![name, me as i64, version, t],
    )
    .map_err(oops)?;
    let id = tx.last_insert_rowid();
    crate::urn::of(&tx, "structure", &id.to_string()).ok_or_else(|| oops(()))?;
    put_in(&tx, id, workspace)?;
    tx.execute("INSERT INTO structure_versions (structure, version, author, at) VALUES (?1, ?2, ?3, ?4)", params![id, version, me as i64, t]).map_err(oops)?;
    tx.commit().map_err(oops)?;
    Ok(Json(json!({ "id": id, "name": name, "version": version })))
}

/// The structures your workspaces own and the ones shared with you.
pub(crate) async fn mine(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db
        .prepare(
            "SELECT s.id, a.name, s.derived_from FROM structures s
             JOIN accounts a ON a.id = s.owner
             LEFT JOIN structure_workspaces sw ON sw.structure = s.id
             WHERE s.id IN (SELECT structure FROM structure_grants WHERE account = ?1)
                OR sw.workspace IN (SELECT workspace FROM workspace_members WHERE account = ?1)
             ORDER BY s.name COLLATE NOCASE, s.id",
        )
        .map_err(oops)?;
    let rows: Vec<(i64, String, Option<i64>)> = st.query_map(params![me as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(oops)?.flatten().collect();
    let mut list = Vec::new();
    for (id, maker, derived) in rows {
        let held = load(&db, id, Some(me))?;
        let mut v = json!({
            "id": id, "name": held.name, "version": held.version, "owner": maker,
            "right": held.right(Some(me)).map_or("none", Right::name), "public": held.e.public.map(Right::name), "derived_from": derived,
        });
        if held.member.is_some() {
            v["workspace"] = json!(held.workspace.and_then(|w| crate::urn::of(&db, "workspace", &w.to_string())));
        }
        list.push(v);
    }
    Ok(Json(json!({ "structures": list })))
}

/// One structure: what you may do with it; its versions if you may edit; who it's shared with
/// if you may share it; its workspace if you're a member.
pub(crate) async fn show(State(d): State<Directory>, h: HeaderMap, Path(id): Path<i64>) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let held = allowed(&db, id, Some(me), Right::Use)?;
    let right = held.right(Some(me)).map_or("none", Right::name);
    let mut out = json!({
        "id": id, "name": held.name, "version": held.version, "right": right, "public": held.e.public.map(Right::name),
        "may": { "share": held.share, "publish": held.publish, "delete": held.delete },
    });
    if held.member.is_some() {
        out["workspace"] = json!(held.workspace.and_then(|w| crate::urn::of(&db, "workspace", &w.to_string())));
    }
    if held.allows(Some(me), Right::Edit) {
        let mut st = db.prepare("SELECT v.version, a.name, v.at FROM structure_versions v JOIN accounts a ON a.id = v.author WHERE v.structure = ?1 ORDER BY v.at, v.rowid").map_err(oops)?;
        let versions: Vec<Value> = st
            .query_map(params![id], |r| Ok(json!({ "version": r.get::<_, String>(0)?, "by": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)? })))
            .map_err(oops)?
            .flatten()
            .collect();
        out["versions"] = json!(versions);
    }
    if held.share {
        let mut st = db.prepare("SELECT a.name, g.right FROM structure_grants g JOIN accounts a ON a.id = g.account WHERE g.structure = ?1 ORDER BY a.name COLLATE NOCASE").map_err(oops)?;
        let grants: Vec<Value> = st
            .query_map(params![id], |r| Ok(json!({ "name": r.get::<_, String>(0)?, "right": r.get::<_, String>(1)? })))
            .map_err(oops)?
            .flatten()
            .collect();
        out["grants"] = json!(grants);
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
pub(crate) struct NewVersion {
    id: i64,
    version: String,
}

/// Save a new version (needs edit): the structure's head moves to it; instances placed from
/// the old versions keep theirs.
pub(crate) async fn version(State(d): State<Directory>, h: HeaderMap, Json(v): Json<NewVersion>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    crate::email::require(&d, me)?;
    let version = check_version(&v.version)?;
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let tx = db.transaction().map_err(oops)?;
    allowed(&tx, v.id, Some(me), Right::Edit)?;
    let have: i64 = tx.query_row("SELECT COUNT(*) FROM structure_versions WHERE structure = ?1", params![v.id], |r| r.get(0)).map_err(oops)?;
    let known: Option<i64> = tx.query_row("SELECT 1 FROM structure_versions WHERE structure = ?1 AND version = ?2", params![v.id, version], |r| r.get(0)).optional().map_err(oops)?;
    if known.is_none() {
        if have >= MAX_VERSIONS {
            return Err(bad(format!("a structure keeps {MAX_VERSIONS} versions")));
        }
        tx.execute("INSERT INTO structure_versions (structure, version, author, at) VALUES (?1, ?2, ?3, ?4)", params![v.id, version, me as i64, now() as i64]).map_err(oops)?;
    }
    // saving a version it already had makes that the head again (going back)
    tx.execute("UPDATE structures SET version = ?1, updated = ?2 WHERE id = ?3", params![version, now() as i64, v.id]).map_err(oops)?;
    tx.commit().map_err(oops)?;
    Ok(Json(json!({ "id": v.id, "version": version })))
}

#[derive(Deserialize)]
pub(crate) struct Grant {
    id: i64,
    /// an account's name
    to: String,
    /// use, copy, edit; or null to take it away
    right: Option<String>,
}

/// Give someone a right, or take theirs away (an admin of the structure's workspace).
pub(crate) async fn grant(State(d): State<Directory>, h: HeaderMap, Json(g): Json<Grant>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let right = g.right.as_deref().map(parse_right).transpose()?;
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let tx = db.transaction().map_err(oops)?;
    let mut held = allowed(&tx, g.id, Some(me), Right::Use)?;
    if !held.share {
        return Err(bad("only an admin of the structure's workspace shares it"));
    }
    let (to, to_name) = crate::people::named(&tx, &g.to)?;
    // a builder of its workspace edits it already: a share would say less than they have
    if load(&tx, g.id, Some(to))?.member == Some(Right::Edit) {
        return Err(bad("they edit it through its workspace already"));
    }
    held.e.grant(Some(NOBODY), to, right).map_err(|w| bad(w.to_string()))?;
    match right {
        Some(r) => tx.execute(
            "INSERT INTO structure_grants (structure, account, right) VALUES (?1, ?2, ?3) ON CONFLICT(structure, account) DO UPDATE SET right = ?3",
            params![g.id, to as i64, r.name()],
        ),
        None => tx.execute("DELETE FROM structure_grants WHERE structure = ?1 AND account = ?2", params![g.id, to as i64]),
    }
    .map_err(oops)?;
    tx.commit().map_err(oops)?;
    Ok(Json(json!({ "id": g.id, "to": to_name, "right": right.map(Right::name) })))
}

#[derive(Deserialize)]
pub(crate) struct Public {
    id: i64,
    /// use or copy; or null to close it
    right: Option<String>,
}

/// Open a structure to every signed-in account to use or copy, or close it again (a content
/// manager of its workspace; never to edit).
pub(crate) async fn public(State(d): State<Directory>, h: HeaderMap, Json(p): Json<Public>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    crate::email::require(&d, me)?;
    let right = p.right.as_deref().map(parse_right).transpose()?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut held = allowed(&db, p.id, Some(me), Right::Use)?;
    if !held.publish {
        return Err(bad("only a content manager of the structure's workspace opens it to everyone"));
    }
    held.e.set_public(Some(NOBODY), right).map_err(|w| bad(w.to_string()))?;
    db.execute("UPDATE structures SET public = ?1 WHERE id = ?2", params![right.map(Right::name), p.id]).map_err(oops)?;
    Ok(Json(json!({ "id": p.id, "public": right.map(Right::name) })))
}

#[derive(Deserialize)]
pub(crate) struct Copy {
    id: i64,
    /// the copy's name (the original's by default)
    name: Option<String>,
}

/// Make a structure of your own from one you may copy: the same head version, in your personal
/// workspace, with a note of where it came from. It's yours to change; the original is unaffected.
pub(crate) async fn copy(State(d): State<Directory>, h: HeaderMap, Json(c): Json<Copy>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    crate::email::require(&d, me)?;
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let tx = db.transaction().map_err(oops)?;
    let Held { name: original, version, .. } = allowed(&tx, c.id, Some(me), Right::Copy)?;
    let name = match &c.name {
        Some(n) => check_name(n)?,
        None => original,
    };
    if owned_count(&tx, me)? >= MAX_OWNED {
        return Err(bad(format!("you have {MAX_OWNED} structures already")));
    }
    let t = now() as i64;
    tx.execute(
        "INSERT INTO structures (name, owner, public, version, derived_from, created, updated) VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?5)",
        params![name, me as i64, version, c.id, t],
    )
    .map_err(oops)?;
    let id = tx.last_insert_rowid();
    crate::urn::of(&tx, "structure", &id.to_string()).ok_or_else(|| oops(()))?;
    put_in(&tx, id, personal(&tx, me)?)?;
    tx.execute("INSERT INTO structure_versions (structure, version, author, at) VALUES (?1, ?2, ?3, ?4)", params![id, version, me as i64, t]).map_err(oops)?;
    tx.commit().map_err(oops)?;
    Ok(Json(json!({ "id": id, "name": name, "version": version, "derived_from": c.id })))
}

#[derive(Deserialize)]
pub(crate) struct Delete {
    id: i64,
}

/// Delete a structure (an owner of its workspace). Copies others made keep their own record.
pub(crate) async fn delete(State(d): State<Directory>, h: HeaderMap, Json(x): Json<Delete>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let tx = db.transaction().map_err(oops)?;
    let held = allowed(&tx, x.id, Some(me), Right::Use)?;
    if !held.delete {
        return Err(bad("only an owner of the structure's workspace deletes it"));
    }
    tx.execute("DELETE FROM structure_grants WHERE structure = ?1", params![x.id]).map_err(oops)?;
    tx.execute("DELETE FROM structure_workspaces WHERE structure = ?1", params![x.id]).map_err(oops)?;
    tx.execute("DELETE FROM structure_versions WHERE structure = ?1", params![x.id]).map_err(oops)?;
    tx.execute("UPDATE structures SET derived_from = NULL WHERE derived_from = ?1", params![x.id]).map_err(oops)?;
    tx.execute("DELETE FROM structures WHERE id = ?1", params![x.id]).map_err(oops)?;
    crate::urn::tombstone(&tx, "structure", &x.id.to_string());
    tx.commit().map_err(oops)?;
    Ok(Json(json!({ "deleted": x.id })))
}

#[derive(Deserialize)]
pub(crate) struct Move {
    id: i64,
    /// the workspace to move it to, by URN
    workspace: String,
}

/// Move a structure to another workspace: an owner of both. Its shares and openness go with it.
pub(crate) async fn move_to(State(d): State<Directory>, h: HeaderMap, Json(m): Json<Move>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let held = allowed(&db, m.id, Some(me), Right::Use)?;
    if !held.workspace.is_some_and(|w| may(&db, me, Action::Transfer, w)) {
        return Err(no(StatusCode::FORBIDDEN, "only an owner of the structure's workspace moves it"));
    }
    let to = workspace_named(&db, &m.workspace, me, Action::Transfer)?;
    let urn = crate::urn::of(&db, "structure", &m.id.to_string()).ok_or_else(|| oops(()))?;
    crate::site::atomically(&db, || {
        put_in(&db, m.id, to)?;
        crate::site::audit(&db, Some(me), "structure.move", &urn, &m.workspace)
    })?;
    Ok(Json(json!({ "id": m.id, "workspace": m.workspace })))
}

#[derive(Deserialize)]
pub(crate) struct Ask {
    /// the signed-in account placing it (none: a guest)
    account: Option<u64>,
    /// a version to place (the head if left out)
    version: Option<String>,
}

/// For a world server (with the world secret): may this account place this structure, and
/// which version? A world asks before placing one. 404 when the account has no right to it.
pub(crate) async fn check(State(d): State<Directory>, h: HeaderMap, Path(id): Path<i64>, Query(q): Query<Ask>) -> Res<Json<Value>> {
    d.from_world(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let held = allowed(&db, id, q.account, Right::Use)?;
    let (name, head) = (held.name.clone(), held.version.clone());
    let version = match &q.version {
        Some(v) => {
            let v = check_version(v)?;
            let known: Option<i64> = db.query_row("SELECT 1 FROM structure_versions WHERE structure = ?1 AND version = ?2", params![id, v], |r| r.get(0)).optional().map_err(oops)?;
            // only those who may edit see (or place) the older versions: others get the head
            if known.is_none() || !held.allows(q.account, Right::Edit) && v != head {
                return Err(missing());
            }
            v
        }
        None => head,
    };
    let right = held.right(q.account).map_or("none", Right::name);
    Ok(Json(json!({ "id": id, "name": name, "version": version, "right": right })))
}
