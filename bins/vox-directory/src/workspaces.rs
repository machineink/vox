//! Workspaces (ADR 0012, B9): teams that own worlds, packs, structures and listings.
//!
//! - **Every account has a personal workspace**, made with the account (and for those that
//!   existed, when the database opens). Only its owner is in it, and nobody is added.
//! - **Roles are composable and imply nothing.** A member holds any set of `owner`, `admin`,
//!   `content_manager` and `builder`; what they may do is the union of what each role allows
//!   ([`allows`]). An admin releases only if they also hold content manager. Code asks for an
//!   [`Action`], never for a role name, through [`may`].
//! - **A workspace's maker holds all four roles** (somebody has to be able to add the first member),
//!   and may drop the ones they don't want. An owner who is not also an admin can only give and
//!   take the owner role.
//! - **A workspace always keeps one owner.** The last owner can't be removed, demoted or leave.
//!   Only an owner gives or takes the owner role, and an admin can't touch an owner's roles.
//! - **Anyone in a workspace may play and see its internal content** ([`Action::Play`],
//!   [`Action::ViewInternal`]) with no role at all.
//! - A workspace has a URN (`urn:vox:workspace:...`, ADR 0010); the API names it by that, never
//!   by its row id. Member changes are written to the audit log (`site`).
//!
//! API (JSON, signed in): `GET /api/workspaces`, `POST /api/workspaces {name}`, `GET
//! /api/workspaces/{urn}`, `POST /api/workspaces/{urn}/members {name, roles}` (adds, or replaces
//! the roles of a member) and `POST /api/workspaces/{urn}/members/remove {name}`. A workspace
//! that isn't yours looks like one that doesn't exist.

#[allow(unused_imports)]
use super::*;
use axum::extract::Path;

/// The roles a member may hold.
pub const ROLES: &[&str] = &["owner", "admin", "content_manager", "builder"];
/// What a workspace's maker holds: every role, since none implies another and somebody has to be
/// able to add the first member. They may drop the ones they don't want, if another owner stays.
const ALL_ROLES: &str = "owner,admin,content_manager,builder";
/// The most workspaces one account may be in (its personal one included).
const MOST_EACH: i64 = 20;
/// The most members one workspace may have.
const MEMBERS_MOST: i64 = 200;

/// What somebody may try to do in a workspace. Handlers ask [`may`] for one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// play in its worlds, and see what is internal to it: any member
    Play,
    ViewInternal,
    /// edit working copies, upload packs and structures
    Edit,
    Upload,
    /// listings, visibility, ratings, releases (alone, without approval), featured releases
    ManageListings,
    SetVisibility,
    ManageRatings,
    Release,
    Feature,
    /// members, roles except owner, invites, settings
    ManageMembers,
    Invite,
    Settings,
    /// billing, transfer, delete, and giving the owner role
    Billing,
    Transfer,
    Delete,
    GrantOwner,
}

/// Does a member holding `role` (alone) allow `action`? The table of ADR 0012.
pub fn allows(role: &str, action: Action) -> bool {
    use Action::*;
    match role {
        "owner" => matches!(action, Billing | Transfer | Delete | GrantOwner),
        "admin" => matches!(action, ManageMembers | Invite | Settings),
        "content_manager" => matches!(action, ManageListings | SetVisibility | ManageRatings | Release | Feature),
        "builder" => matches!(action, Edit | Upload),
        _ => false,
    }
}

/// May someone holding `roles` do `action`? The union of what each role allows; a member with no
/// role may only play and see what is internal. Never looks at a role's name beyond the table.
pub fn permits(roles: &[String], member: bool, action: Action) -> bool {
    if !member {
        return false;
    }
    matches!(action, Action::Play | Action::ViewInternal) || roles.iter().any(|r| allows(r, action))
}

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "there's no such workspace".into())
}

/// Makes the tables and gives every account without one its personal workspace.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS workspaces (
             id INTEGER PRIMARY KEY, name TEXT NOT NULL, personal INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS workspace_members (
             workspace INTEGER NOT NULL, account INTEGER NOT NULL, roles TEXT NOT NULL, joined INTEGER NOT NULL,
             PRIMARY KEY (workspace, account));
         CREATE INDEX IF NOT EXISTS workspace_members_account ON workspace_members (account);",
    )
    .map_err(|e| e.to_string())?;
    let without: Vec<(i64, String)> = {
        let mut q = db
            .prepare(
                "SELECT a.id, a.name FROM accounts a WHERE NOT EXISTS (
                     SELECT 1 FROM workspace_members m JOIN workspaces w ON w.id = m.workspace WHERE m.account = a.id AND w.personal = 1)",
            )
            .map_err(|e| e.to_string())?;
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e: rusqlite::Error| e.to_string())?
    };
    for (account, name) in without {
        personal(db, account as u64, &name).ok_or("couldn't make a personal workspace")?;
    }
    Ok(())
}

/// Makes the personal workspace of `account`, named `name`, with its URN. None if the database
/// refuses.
pub(crate) fn personal(db: &Connection, account: u64, name: &str) -> Option<String> {
    db.execute("INSERT INTO workspaces (name, personal, created) VALUES (?1, 1, ?2)", params![name, now() as i64]).ok()?;
    let id = db.last_insert_rowid();
    db.execute("INSERT INTO workspace_members (workspace, account, roles, joined) VALUES (?1, ?2, ?3, ?4)", params![id, account as i64, ALL_ROLES, now() as i64]).ok()?;
    crate::urn::of(db, "workspace", &id.to_string())
}

fn split(roles: &str) -> Vec<String> {
    roles.split(',').filter(|r| !r.is_empty()).map(String::from).collect()
}

/// The roles `account` holds in workspace `id`, or None when it isn't a member.
pub fn roles_of(db: &Connection, id: i64, account: u64) -> Option<Vec<String>> {
    db.query_row("SELECT roles FROM workspace_members WHERE workspace = ?1 AND account = ?2", params![id, account as i64], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .map(|r| split(&r))
}

/// The one function every handler asks (ADR 0012): may `account` do `action` in workspace `id`?
/// Roles are read from the database now, never from a cache, so a removed member loses their
/// access on the next call.
pub fn may(db: &Connection, account: u64, action: Action, id: i64) -> bool {
    let roles = roles_of(db, id, account);
    permits(roles.as_deref().unwrap_or(&[]), roles.is_some(), action)
}

/// The workspace a URN names, if it's a live workspace.
fn by_urn(db: &Connection, urn: &str) -> Res<i64> {
    let (kind, key) = crate::urn::find(db, urn).ok_or_else(missing)?;
    if kind != "workspace" {
        return Err(missing());
    }
    key.parse().map_err(|_| missing())
}

/// Checks roles as asked for: known, no repeats, in the table's order.
fn clean_roles(asked: &[String]) -> Res<Vec<&'static str>> {
    let mut out = Vec::new();
    for r in asked {
        let known = ROLES.iter().find(|k| **k == r.as_str()).ok_or_else(|| bad("the roles are owner, admin, content_manager and builder"))?;
        if !out.contains(known) {
            out.push(*known);
        }
    }
    out.sort_by_key(|r| ROLES.iter().position(|k| k == r));
    Ok(out)
}

fn check_workspace_name(n: &str) -> Res<String> {
    let n = n.trim();
    if !(3..=40).contains(&n.chars().count()) || n.chars().any(char::is_control) {
        return Err(bad("a workspace's name is 3 to 40 characters"));
    }
    Ok(n.to_string())
}

/// `GET /api/workspaces`: the workspaces you are in.
pub(super) async fn mine(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    Ok(Json(json!({ "workspaces": of_account(&db, me)? })))
}

/// The workspaces `account` is in, with its roles in each: for `/api/workspaces` and the vox MCP
/// server's reads (`oauth/reads.rs`).
pub(crate) fn of_account(db: &Connection, account: u64) -> Res<Vec<Value>> {
    let mut st = db
        .prepare("SELECT w.id, w.name, w.personal, m.roles FROM workspace_members m JOIN workspaces w ON w.id = m.workspace WHERE m.account = ?1 ORDER BY w.personal DESC, w.name")
        .map_err(oops)?;
    let rows: Vec<(i64, String, i64, String)> = st.query_map(params![account as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
    Ok(rows
        .into_iter()
        .map(|(id, name, personal, roles)| json!({ "urn": crate::urn::of(db, "workspace", &id.to_string()), "name": name, "personal": personal == 1, "roles": split(&roles) }))
        .collect())
}

#[derive(Deserialize)]
pub(super) struct NewWorkspace {
    name: String,
}

/// `POST /api/workspaces {name}`: a new workspace you own.
pub(super) async fn create(State(d): State<Directory>, h: HeaderMap, Json(b): Json<NewWorkspace>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let name = check_workspace_name(&b.name)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let urn = crate::site::atomically(&db, || {
        let n: i64 = db.query_row("SELECT COUNT(*) FROM workspace_members WHERE account = ?1", params![me as i64], |r| r.get(0)).map_err(oops)?;
        if n >= MOST_EACH {
            return Err(bad(format!("you are in {MOST_EACH} workspaces already")));
        }
        db.execute("INSERT INTO workspaces (name, personal, created) VALUES (?1, 0, ?2)", params![name, now() as i64]).map_err(oops)?;
        let id = db.last_insert_rowid();
        db.execute("INSERT INTO workspace_members (workspace, account, roles, joined) VALUES (?1, ?2, ?3, ?4)", params![id, me as i64, ALL_ROLES, now() as i64]).map_err(oops)?;
        let urn = crate::urn::of(&db, "workspace", &id.to_string()).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), "workspace.create", &urn, "")?;
        Ok(urn)
    })?;
    Ok(Json(json!({ "urn": urn, "name": name, "roles": ROLES })))
}

/// `GET /api/workspaces/{urn}`: its name and members, for a member.
pub(super) async fn show(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let id = by_urn(&db, &urn)?;
    let my_roles = roles_of(&db, id, me).ok_or_else(missing)?;
    let (name, personal): (String, i64) = db.query_row("SELECT name, personal FROM workspaces WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(oops)?;
    let mut st = db
        .prepare("SELECT a.id, a.name, m.roles, m.joined FROM workspace_members m JOIN accounts a ON a.id = m.account WHERE m.workspace = ?1 ORDER BY m.joined, a.name")
        .map_err(oops)?;
    let rows: Vec<(i64, String, String, i64)> = st.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
    let members: Vec<Value> = rows
        .into_iter()
        .map(|(a, name, roles, joined)| json!({ "account": crate::urn::user(&db, a as u64), "name": name, "roles": split(&roles), "joined": joined }))
        .collect();
    Ok(Json(json!({ "urn": urn, "name": name, "personal": personal == 1, "roles": my_roles, "members": members })))
}

#[derive(Deserialize)]
pub(super) struct SetMember {
    name: String,
    roles: Vec<String>,
}

/// `POST /api/workspaces/{urn}/members {name, roles}`: adds a member, or replaces a member's
/// roles. Admins manage members and every role but owner; only owners give or take owner, and the
/// last owner stays.
pub(super) async fn set_member(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<SetMember>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let roles = clean_roles(&b.roles)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let id = by_urn(&db, &urn)?;
    // a non-member is told the workspace isn't there
    roles_of(&db, id, me).ok_or_else(missing)?;
    let forbidden = |why: &str| ApiError(StatusCode::FORBIDDEN, why.into());
    let personal: i64 = db.query_row("SELECT personal FROM workspaces WHERE id = ?1", params![id], |r| r.get(0)).map_err(oops)?;
    if personal == 1 {
        return Err(bad("a personal workspace is yours alone"));
    }
    let (target, _) = crate::people::named(&db, &b.name)?;
    let before = roles_of(&db, id, target);
    let touches_owner = roles.contains(&"owner") || before.as_ref().is_some_and(|r| r.iter().any(|x| x == "owner"));
    if touches_owner && !may(&db, me, Action::GrantOwner, id) {
        return Err(forbidden("only an owner gives, or changes, the owner role"));
    }
    // managing members is the admin's; an owner who isn't an admin may only give or take the owner role
    let rest = |r: &[String]| -> Vec<String> { r.iter().filter(|x| *x != "owner").cloned().collect() };
    let rest_after: Vec<String> = roles.iter().filter(|r| **r != "owner").map(|r| r.to_string()).collect();
    // (adding someone with no role, or only owner, to nothing before is managing members too, unless owner is given)
    let only_owner_changes = before.as_ref().map_or(roles.contains(&"owner"), |b| rest(b) == rest_after);
    if !may(&db, me, Action::ManageMembers, id) && !(may(&db, me, Action::GrantOwner, id) && only_owner_changes) {
        return Err(forbidden("only admins manage members (an owner gives and takes the owner role)"));
    }
    crate::site::atomically(&db, || {
        if before.is_none() {
            let n: i64 = db.query_row("SELECT COUNT(*) FROM workspace_members WHERE workspace = ?1", params![id], |r| r.get(0)).map_err(oops)?;
            if n >= MEMBERS_MOST {
                return Err(bad(format!("{MEMBERS_MOST} members is the most")));
            }
            let theirs: i64 = db.query_row("SELECT COUNT(*) FROM workspace_members WHERE account = ?1", params![target as i64], |r| r.get(0)).map_err(oops)?;
            if theirs >= MOST_EACH {
                return Err(bad("they are in as many workspaces as there can be"));
            }
        }
        // the last owner stays: checked inside the transaction, under the same hold of the connection
        if before.as_ref().is_some_and(|r| r.iter().any(|x| x == "owner")) && !roles.contains(&"owner") && owners(&db, id) <= 1 {
            return Err(ApiError(StatusCode::CONFLICT, "a workspace keeps at least one owner".into()));
        }
        db.execute(
            "INSERT INTO workspace_members (workspace, account, roles, joined) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (workspace, account) DO UPDATE SET roles = excluded.roles",
            params![id, target as i64, roles.join(","), now() as i64],
        )
        .map_err(oops)?;
        let who = crate::urn::user(&db, target).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), if before.is_some() { "workspace.member.roles" } else { "workspace.member.add" }, &urn, &format!("{who}: {}", roles.join(",")))
    })?;
    Ok(Json(json!({ "name": b.name.trim(), "roles": roles })))
}

/// Adds `account` to workspace `id` with no role (they play and see what is internal), as an
/// accepted invite does (C5). False when they were a member already. Refused for a personal
/// workspace, and past either limit.
pub(crate) fn join(db: &Connection, id: i64, account: u64) -> Res<bool> {
    if roles_of(db, id, account).is_some() {
        return Ok(false);
    }
    let personal: i64 = db.query_row("SELECT personal FROM workspaces WHERE id = ?1", params![id], |r| r.get(0)).map_err(|_| missing())?;
    if personal == 1 {
        return Err(bad("a personal workspace is its owner's alone"));
    }
    let n: i64 = db.query_row("SELECT COUNT(*) FROM workspace_members WHERE workspace = ?1", params![id], |r| r.get(0)).map_err(oops)?;
    if n >= MEMBERS_MOST {
        return Err(bad(format!("{MEMBERS_MOST} members is the most")));
    }
    let theirs: i64 = db.query_row("SELECT COUNT(*) FROM workspace_members WHERE account = ?1", params![account as i64], |r| r.get(0)).map_err(oops)?;
    if theirs >= MOST_EACH {
        return Err(bad("you are in as many workspaces as there can be"));
    }
    db.execute("INSERT INTO workspace_members (workspace, account, roles, joined) VALUES (?1, ?2, '', ?3)", params![id, account as i64, now() as i64])
        .map_err(oops)?;
    Ok(true)
}

/// A live workspace's row id by URN (for invites).
pub(crate) fn id_of(db: &Connection, urn: &str) -> Res<i64> {
    by_urn(db, urn)
}

fn owners(db: &Connection, id: i64) -> i64 {
    db.query_row("SELECT COUNT(*) FROM workspace_members WHERE workspace = ?1 AND (',' || roles || ',') LIKE '%,owner,%'", params![id], |r| r.get(0)).unwrap_or(0)
}

#[derive(Deserialize)]
pub(super) struct Remove {
    name: String,
}

/// `POST /api/workspaces/{urn}/members/remove {name}`: removes a member (admins), or yourself
/// leaving. An admin can't remove an owner, and the last owner can't go.
pub(super) async fn remove_member(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<Remove>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let id = by_urn(&db, &urn)?;
    roles_of(&db, id, me).ok_or_else(missing)?;
    let personal: i64 = db.query_row("SELECT personal FROM workspaces WHERE id = ?1", params![id], |r| r.get(0)).map_err(oops)?;
    if personal == 1 {
        return Err(bad("a personal workspace is yours alone"));
    }
    let (target, _) = crate::people::named(&db, &b.name)?;
    let theirs = roles_of(&db, id, target).ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "they aren't a member".into()))?;
    let leaving = target == me;
    // removing is the admin's; an owner who isn't an admin may remove only another who holds nothing but owner
    let owner_alone = !theirs.is_empty() && theirs.iter().all(|r| r == "owner");
    if !leaving && !may(&db, me, Action::ManageMembers, id) && !(may(&db, me, Action::GrantOwner, id) && owner_alone) {
        return Err(ApiError(StatusCode::FORBIDDEN, "only admins remove members".into()));
    }
    if !leaving && theirs.iter().any(|r| r == "owner") && !may(&db, me, Action::GrantOwner, id) {
        return Err(ApiError(StatusCode::FORBIDDEN, "only an owner removes an owner".into()));
    }
    crate::site::atomically(&db, || {
        if theirs.iter().any(|r| r == "owner") && owners(&db, id) <= 1 {
            return Err(ApiError(StatusCode::CONFLICT, "a workspace keeps at least one owner".into()));
        }
        db.execute("DELETE FROM workspace_members WHERE workspace = ?1 AND account = ?2", params![id, target as i64]).map_err(oops)?;
        let who = crate::urn::user(&db, target).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), if leaving { "workspace.member.leave" } else { "workspace.member.remove" }, &urn, &who)
    })?;
    Ok(Json(json!({ "removed": b.name.trim() })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(r: &[&str]) -> Vec<String> {
        r.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn roles_are_a_union_and_imply_nothing() {
        use Action::*;
        // an admin manages members but does not release, and may not publish or build
        let admin = roles(&["admin"]);
        assert!(permits(&admin, true, ManageMembers));
        assert!(!permits(&admin, true, Release) && !permits(&admin, true, Upload) && !permits(&admin, true, Billing));
        // with content manager too, they release
        let both = roles(&["admin", "content_manager"]);
        assert!(permits(&both, true, Release) && permits(&both, true, ManageMembers));
        assert!(!permits(&both, true, Edit));
        // an owner bills and gives owner, but doesn't manage members or release unless they also hold those
        let owner = roles(&["owner"]);
        assert!(permits(&owner, true, Billing) && permits(&owner, true, GrantOwner));
        assert!(!permits(&owner, true, ManageMembers) && !permits(&owner, true, Release) && !permits(&owner, true, Edit));
        // a builder builds and uploads only
        let builder = roles(&["builder"]);
        assert!(permits(&builder, true, Edit) && permits(&builder, true, Upload));
        assert!(!permits(&builder, true, Release) && !permits(&builder, true, SetVisibility));
        // any member plays and sees internal content; a stranger nothing, whatever roles they claim
        assert!(permits(&[], true, Play) && permits(&[], true, ViewInternal));
        assert!(!permits(&[], true, Edit));
        assert!(!permits(&owner, false, Play) && !permits(&owner, false, Billing));
        // an unknown role allows nothing
        assert!(!permits(&roles(&["god"]), true, Billing));
    }

    #[test]
    fn every_action_is_allowed_by_exactly_the_roles_the_adr_names() {
        use Action::*;
        let all = [Play, ViewInternal, Edit, Upload, ManageListings, SetVisibility, ManageRatings, Release, Feature, ManageMembers, Invite, Settings, Billing, Transfer, Delete, GrantOwner];
        for a in all {
            let by: Vec<&str> = ROLES.iter().copied().filter(|r| allows(r, a)).collect();
            match a {
                Play | ViewInternal => assert!(by.is_empty(), "{a:?} needs no role"),
                _ => assert_eq!(by.len(), 1, "{a:?} belongs to one role: {by:?}"),
            }
        }
    }

    #[test]
    fn roles_are_cleaned() {
        assert_eq!(clean_roles(&roles(&["builder", "admin", "builder"])).ok().unwrap(), ["admin", "builder"]);
        assert!(clean_roles(&roles(&["boss"])).is_err());
        assert!(clean_roles(&[]).ok().unwrap().is_empty());
    }
}
