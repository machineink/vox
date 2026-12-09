//! Entitlements as plumbing (ADR 0013, C1): what an account may launch, join and run.
//!
//! - **A grant** is held by an account or a workspace (by URN): what (`world.launch`,
//!   `world.join`, `world.fork`, `sessions.concurrent`), an optional scope (a resource's URN, or for
//!   `sessions.concurrent` how many), a source (`admin` here; `free`, `promo` and stores later) and
//!   a window (starts, ends). A workspace's grants hold for each of its members.
//! - **Free by default.** While the site setting `free_content` is on (it is, through alpha and
//!   beta), every account holds `world.launch` and `world.join` on everything, and may run
//!   `free_sessions` sessions at once. Turning paid or creator content on later is data: switch the
//!   setting off and grant.
//! - **Checked from the first day.** Launching and joining (C4) ask [`Directory::holds`], and the
//!   number of sessions [`Directory::sessions_allowed`], whatever the setting says.
//! - **Nothing is sold.** `products` is reserved and stays empty; `world.fork` can be granted but
//!   nothing asks for it yet.
//! - A grant has a URN (`urn:vox:entitlement:...`) and is never deleted: revoking stamps it, and
//!   both are written to the audit log (`site`).
//!
//! API (JSON, signed in): `GET /api/me/entitlements[?grant=<grant>&scope=<URN>]` (with `grant`,
//! also whether the account holds it, so a page can offer Play or not); for site admins (staff read):
//! `GET /api/admin/entitlements?holder=<name or URN>`, `POST /api/admin/entitlements
//! {holder, grant, scope?, ends?}` and `POST /api/admin/entitlements/revoke {entitlement}`.

#[allow(unused_imports)]
use super::*;

/// What can be granted.
pub const GRANTS: &[&str] = &["world.launch", "world.join", "world.fork", "sessions.concurrent"];
/// What everyone holds while `free_content` is on.
const FREE: &[&str] = &["world.launch", "world.join"];
/// The most sessions one grant may allow at once.
const SESSIONS_MOST: u32 = 100;
/// The longest a grant may run: ten years.
const LONGEST: u64 = 10 * 365 * 24 * 3600;

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

/// Makes the tables. `products` is reserved for selling grants and stays empty (ADR 0013).
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS entitlements (
             id INTEGER PRIMARY KEY, holder TEXT NOT NULL, what TEXT NOT NULL, scope TEXT NOT NULL DEFAULT '',
             source TEXT NOT NULL, starts INTEGER NOT NULL, ends INTEGER, revoked INTEGER, created INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS entitlements_holder ON entitlements (holder, what);
         CREATE TABLE IF NOT EXISTS products (
             id INTEGER PRIMARY KEY, name TEXT NOT NULL, grants TEXT NOT NULL, created INTEGER NOT NULL);",
    )
    .map_err(|e| e.to_string())
}

/// The URNs whose grants hold for `account`: its own and each of its workspaces'.
fn holders_of(db: &Connection, account: u64) -> Vec<String> {
    let mut out: Vec<String> = crate::urn::user(db, account).into_iter().collect();
    let ids: Vec<i64> = db
        .prepare("SELECT workspace FROM workspace_members WHERE account = ?1")
        .and_then(|mut q| q.query_map(params![account as i64], |r| r.get(0))?.collect())
        .unwrap_or_default();
    out.extend(ids.into_iter().filter_map(|id| crate::urn::of(db, "workspace", &id.to_string())));
    out
}

/// The live grants of `what` held for `account`: their scopes.
fn live_scopes(db: &Connection, account: u64, what: &str) -> Vec<String> {
    let t = now() as i64;
    let mut out = Vec::new();
    for holder in holders_of(db, account) {
        let rows: Vec<String> = db
            .prepare(
                "SELECT scope FROM entitlements
                 WHERE holder = ?1 AND what = ?2 AND revoked IS NULL AND starts <= ?3 AND (ends IS NULL OR ends > ?3)",
            )
            .and_then(|mut q| q.query_map(params![holder, what, t], |r| r.get(0))?.collect())
            .unwrap_or_default();
        out.extend(rows);
    }
    out
}

impl Directory {
    /// Does `account` hold `what`, on `scope` (a resource's URN) when given? A grant without a
    /// scope covers everything; one with a scope covers that resource only.
    pub(crate) fn holds(&self, db: &Connection, account: u64, what: &str, scope: Option<&str>) -> bool {
        if FREE.contains(&what) && self.setting_bool_in(db, "free_content") {
            return true;
        }
        live_scopes(db, account, what).iter().any(|s| s.is_empty() || Some(s.as_str()) == scope)
    }

    /// How many sessions `account` may run at once: the most any grant (or the free default)
    /// allows.
    pub(crate) fn sessions_allowed(&self, db: &Connection, account: u64) -> u32 {
        let free = if self.setting_bool_in(db, "free_content") { self.setting_num_in(db, "free_sessions") } else { 0 };
        live_scopes(db, account, "sessions.concurrent").iter().filter_map(|s| s.parse::<u32>().ok()).fold(free, u32::max)
    }
}

/// One grant as the API shows it.
fn shown(db: &Connection, r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let id: i64 = r.get(0)?;
    let scope: String = r.get(3)?;
    Ok(json!({
        "entitlement": crate::urn::of(db, "entitlement", &id.to_string()),
        "holder": r.get::<_, String>(1)?,
        "grant": r.get::<_, String>(2)?,
        "scope": if scope.is_empty() { Value::Null } else { json!(scope) },
        "source": r.get::<_, String>(4)?,
        "starts": r.get::<_, i64>(5)?,
        "ends": r.get::<_, Option<i64>>(6)?,
        "revoked": r.get::<_, Option<i64>>(7)?,
    }))
}

const COLUMNS: &str = "id, holder, what, scope, source, starts, ends, revoked";

#[derive(Deserialize)]
pub(super) struct MineQuery {
    grant: Option<String>,
    scope: Option<String>,
}

/// `GET /api/me/entitlements[?grant=&scope=]`: what the signed-in account holds now, its own and
/// through its workspaces, whether everything is free, and with `grant`, whether it holds that.
pub(super) async fn mine(State(d): State<Directory>, h: HeaderMap, axum::extract::Query(q): axum::extract::Query<MineQuery>) -> Res<Json<Value>> {
    let (account, _) = d.who(&h)?;
    if q.grant.as_deref().is_some_and(|g| !GRANTS.contains(&g)) {
        return Err(bad(format!("a grant is one of {}", GRANTS.join(", "))));
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let t = now() as i64;
    let mut grants = Vec::new();
    for holder in holders_of(&db, account) {
        let mut q = db
            .prepare(&format!(
                "SELECT {COLUMNS} FROM entitlements
                 WHERE holder = ?1 AND revoked IS NULL AND starts <= ?2 AND (ends IS NULL OR ends > ?2) ORDER BY id"
            ))
            .map_err(oops)?;
        let rows: Vec<Value> = q.query_map(params![holder, t], |r| shown(&db, r)).map_err(oops)?.flatten().collect();
        grants.extend(rows);
    }
    let mut v = json!({
        "free": d.setting_bool_in(&db, "free_content"),
        "sessions": d.sessions_allowed(&db, account),
        "grants": grants,
    });
    if let Some(g) = &q.grant {
        v["holds"] = json!(d.holds(&db, account, g, q.scope.as_deref().map(str::trim).filter(|s| !s.is_empty())));
    }
    Ok(Json(v))
}

/// The URN a holder is named by: a workspace's or user's URN as given, or an account's name.
fn holder_urn(db: &Connection, holder: &str) -> Res<String> {
    let holder = holder.trim();
    if holder.starts_with("urn:") {
        return match crate::urn::find(db, holder) {
            Some((kind, _)) if kind == "user" || kind == "workspace" => Ok(holder.to_string()),
            _ => Err(ApiError(StatusCode::NOT_FOUND, "there's no such account or workspace".into())),
        };
    }
    let (account, _) = crate::people::named(db, holder)?;
    crate::urn::user(db, account).ok_or_else(|| oops(()))
}

#[derive(Deserialize)]
pub(super) struct HolderQuery {
    holder: String,
}

/// `GET /api/admin/entitlements?holder=<name or URN>`: every grant a holder was given, revoked and
/// ended ones too, newest first.
pub(super) async fn list(State(d): State<Directory>, h: HeaderMap, axum::extract::Query(q): axum::extract::Query<HolderQuery>) -> Res<Json<Value>> {
    d.site_may(&h, &["site_admin", "staff"])?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let holder = holder_urn(&db, &q.holder)?;
    let mut st = db.prepare(&format!("SELECT {COLUMNS} FROM entitlements WHERE holder = ?1 ORDER BY id DESC LIMIT 200")).map_err(oops)?;
    let rows: Vec<Value> = st.query_map(params![holder], |r| shown(&db, r)).map_err(oops)?.flatten().collect();
    Ok(Json(json!({ "holder": holder, "grants": rows })))
}

#[derive(Deserialize)]
pub(super) struct Give {
    holder: String,
    grant: String,
    scope: Option<String>,
    ends: Option<u64>,
}

/// The scope as stored: a count for `sessions.concurrent`, else empty or a live resource's URN
/// that is neither an account nor a workspace.
fn clean_scope(db: &Connection, what: &str, scope: Option<&str>) -> Res<String> {
    let scope = scope.map(str::trim).filter(|s| !s.is_empty());
    if what == "sessions.concurrent" {
        let n = scope.and_then(|s| s.parse::<u32>().ok()).filter(|n| (1..=SESSIONS_MOST).contains(n));
        return n.map(|n| n.to_string()).ok_or_else(|| bad(format!("sessions.concurrent needs a count from 1 to {SESSIONS_MOST} as its scope")));
    }
    let Some(s) = scope else { return Ok(String::new()) };
    match crate::urn::find(db, s) {
        Some((kind, _)) if kind != "user" && kind != "workspace" && kind != "entitlement" => Ok(s.to_string()),
        _ => Err(bad("the scope is the URN of something there is to launch, join or fork")),
    }
}

/// `POST /api/admin/entitlements {holder, grant, scope?, ends?}`: grants, from now, audited.
pub(super) async fn give(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Give>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (admin, _) = d.site_may(&h, &["site_admin"])?;
    let what = GRANTS.iter().find(|g| **g == b.grant).ok_or_else(|| bad(format!("a grant is one of {}", GRANTS.join(", "))))?;
    let t = now();
    if let Some(e) = b.ends
        && (e <= t || e > t + LONGEST)
    {
        return Err(bad("a grant ends after now and within ten years"));
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let holder = holder_urn(&db, &b.holder)?;
    let scope = clean_scope(&db, what, b.scope.as_deref())?;
    let urn = crate::site::atomically(&db, || {
        db.execute(
            "INSERT INTO entitlements (holder, what, scope, source, starts, ends, created) VALUES (?1, ?2, ?3, 'admin', ?4, ?5, ?4)",
            params![holder, what, scope, t as i64, b.ends.map(|e| e as i64)],
        )
        .map_err(oops)?;
        let id = db.last_insert_rowid();
        let urn = crate::urn::of(&db, "entitlement", &id.to_string()).ok_or_else(|| oops(()))?;
        let until = b.ends.map_or("no end".to_string(), |e| format!("until {e}"));
        let on = if scope.is_empty() { String::new() } else { format!(" on {scope}") };
        crate::site::audit(&db, Some(admin), "entitlement.grant", &holder, &format!("{what}{on}, {until} ({urn})"))?;
        Ok(urn)
    })?;
    Ok(Json(json!({ "entitlement": urn, "holder": holder, "grant": what, "scope": if scope.is_empty() { Value::Null } else { json!(scope) }, "ends": b.ends })))
}

#[derive(Deserialize)]
pub(super) struct Revoke {
    entitlement: String,
}

/// `POST /api/admin/entitlements/revoke {entitlement}`: ends a grant now, audited. Revoking one
/// already revoked changes nothing.
pub(super) async fn revoke(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Revoke>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (admin, _) = d.site_may(&h, &["site_admin"])?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let missing = || ApiError(StatusCode::NOT_FOUND, "there's no such grant".into());
    let id: i64 = match crate::urn::find(&db, b.entitlement.trim()) {
        Some((kind, key)) if kind == "entitlement" => key.parse().map_err(|_| missing())?,
        _ => return Err(missing()),
    };
    let holder: String = db.query_row("SELECT holder FROM entitlements WHERE id = ?1", params![id], |r| r.get(0)).optional().map_err(oops)?.ok_or_else(missing)?;
    let revoked = crate::site::atomically(&db, || {
        let changed = db.execute("UPDATE entitlements SET revoked = ?2 WHERE id = ?1 AND revoked IS NULL", params![id, now() as i64]).map_err(oops)?;
        if changed > 0 {
            crate::site::audit(&db, Some(admin), "entitlement.revoke", &holder, b.entitlement.trim())?;
        }
        Ok(changed > 0)
    })?;
    Ok(Json(json!({ "entitlement": b.entitlement.trim(), "revoked": revoked })))
}
