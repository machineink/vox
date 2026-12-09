//! Site roles, site settings and the audit log (ADR 0009, B8).
//!
//! - **Roles** are site-wide and separate from workspace roles: `site_admin` (edits settings and
//!   roles), `staff` (reads the settings and the audit log; issues alpha codes without limit,
//!   B7), `moderator` and `review_agent` (the content review agent's account, C6: it reads the
//!   review queue and files findings, nothing else). Operators make the first site admins with `--site-admin <name>`; a site
//!   admin grants and revokes the rest at `/admin`.
//! - **Settings** are a fixed list with a type, a default and bounds ([`SETTINGS`]): nothing is
//!   stored for a setting nobody changed, and an unknown key or a value of the wrong kind or
//!   outside its bounds is refused. Features read them with [`Directory::setting_bool`] and
//!   [`Directory::setting_num`], so adding a switch is one line here.
//! - **The audit log** records every change to a setting or a role: when, who (by URN, ADR 0010;
//!   `operator` for the command line), what, which target and a short detail. It is append-only:
//!   there is no call that edits or deletes an entry.
//!
//! API (JSON, signed in): `GET /api/admin/settings`, `PUT /api/admin/settings {key, value}`,
//! `GET /api/admin/audit?before=<id>&limit=<n>`, `GET /api/admin/roles`, `POST /api/admin/roles
//! {name, role, grant}`. Site admins may do all of it; staff may read the settings and the log.

#[allow(unused_imports)]
use super::*;

/// What a setting holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool(bool),
    /// a whole number: default, least, most
    Num(u32, u32, u32),
}

/// Every setting there is: key, what it does, and its default. Features name their switches here.
pub const SETTINGS: &[(&str, &str, Kind)] = &[
    ("alpha_gate", "Creating an account needs an alpha code", Kind::Bool(false)),
    ("alpha_quota_per_month", "Alpha codes a workspace owner may issue each month", Kind::Num(5, 0, 1000)),
    ("invites_per_day", "Invites one account may send in a day", Kind::Num(20, 0, 1000)),
    ("age_gate", "Creating an account asks for a birth month", Kind::Bool(false)),
    ("require_verified_email", "Playing, inviting and publishing need a verified email", Kind::Bool(false)),
    ("free_content", "Everyone may launch and join everything (alpha and beta)", Kind::Bool(true)),
    ("free_sessions", "Sessions one account may run at once while content is free", Kind::Num(1, 0, 20)),
    ("hold_releases", "Releases wait for a moderator before they go live", Kind::Bool(false)),
];

/// The roles a site account may hold.
pub const ROLES: &[&str] = &["site_admin", "staff", "moderator", "review_agent"];

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

fn no(code: StatusCode, s: impl Into<String>) -> ApiError {
    ApiError(code, s.into())
}

/// Makes the tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS site_roles (
             account INTEGER NOT NULL, role TEXT NOT NULL, PRIMARY KEY (account, role));
         CREATE TABLE IF NOT EXISTS site_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS audit_log (
             id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, actor TEXT NOT NULL,
             action TEXT NOT NULL, target TEXT NOT NULL, detail TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())
}

/// What every new account gets, in the transaction that makes it: its URN (ADR 0010, from the
/// moment it is made), its tag (ADR 0011) and its personal workspace (ADR 0012).
pub(crate) fn new_account(db: &Connection, account: u64) {
    let _ = crate::urn::user(db, account);
    if crate::names::assign(db, account).is_none() {
        tracing::warn!("vox-directory: couldn't give account {account} a tag");
    }
    if let Ok(name) = db.query_row("SELECT name FROM accounts WHERE id = ?1", params![account as i64], |r| r.get::<_, String>(0)) {
        let _ = crate::workspaces::personal(db, account, &name);
    }
}

/// The roles `account` holds.
pub(crate) fn roles(db: &Connection, account: u64) -> Vec<String> {
    let Ok(mut st) = db.prepare("SELECT role FROM site_roles WHERE account = ?1 ORDER BY role") else { return vec![] };
    st.query_map(params![account as i64], |r| r.get(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// Does `account` hold `role`?
pub(crate) fn has(db: &Connection, account: u64, role: &str) -> bool {
    db.query_row("SELECT 1 FROM site_roles WHERE account = ?1 AND role = ?2", params![account as i64, role], |_| Ok(())).optional().ok().flatten().is_some()
}

/// Appends to the audit log. `actor` is an account (by its URN) or None for the operators'
/// command line. Failing to write is reported to the caller, so a change isn't made unrecorded.
pub(crate) fn audit(db: &Connection, actor: Option<u64>, action: &str, target: &str, detail: &str) -> Result<(), ApiError> {
    let who = match actor {
        Some(a) => crate::urn::user(db, a).ok_or_else(|| oops(()))?,
        None => "operator".to_string(),
    };
    db.execute(
        "INSERT INTO audit_log (at, actor, action, target, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![now() as i64, who, action, target, detail],
    )
    .map_err(oops)?;
    Ok(())
}

/// Runs `work` as one transaction: all of it or none, and never a transaction left open on the
/// shared connection (a failed COMMIT is rolled back too).
pub(crate) fn atomically<T>(db: &Connection, work: impl FnOnce() -> Res<T>) -> Res<T> {
    db.execute_batch("BEGIN IMMEDIATE").map_err(oops)?;
    let done = work().and_then(|v| db.execute_batch("COMMIT").map(|_| v).map_err(oops));
    if done.is_err() {
        let _ = db.execute_batch("ROLLBACK");
    }
    done
}

fn find(key: &str) -> Option<&'static (&'static str, &'static str, Kind)> {
    SETTINGS.iter().find(|s| s.0 == key)
}

/// The value of `key` as stored, else its default, as JSON.
fn current(db: &Connection, key: &str, kind: Kind) -> Value {
    let stored: Option<String> = db.query_row("SELECT value FROM site_settings WHERE key = ?1", params![key], |r| r.get(0)).optional().ok().flatten();
    match kind {
        Kind::Bool(d) => json!(stored.map_or(d, |s| s == "true")),
        Kind::Num(d, lo, hi) => json!(stored.and_then(|s| s.parse::<u32>().ok()).filter(|n| (lo..=hi).contains(n)).unwrap_or(d)),
    }
}

impl Directory {
    /// Makes `name` a site admin (from the operators), recorded in the audit log.
    pub fn add_site_admin(&self, name: &str) -> Result<String, String> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (id, name) = crate::people::named(&db, name).map_err(|e| e.1)?;
        atomically(&db, || {
            let added = db.execute("INSERT OR IGNORE INTO site_roles (account, role) VALUES (?1, 'site_admin')", params![id as i64]).map_err(oops)?;
            if added > 0 {
                let urn = crate::urn::user(&db, id).ok_or_else(|| oops(()))?;
                audit(&db, None, "role.grant", &urn, "site_admin")?;
            }
            Ok(())
        })
        .map_err(|e| e.1)?;
        Ok(format!("{name} administers the site"))
    }

    /// A true/false setting (its default when nobody changed it). An unknown key is false.
    pub fn setting_bool(&self, key: &str) -> bool {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        self.setting_bool_in(&db, key)
    }

    pub(crate) fn setting_bool_in(&self, db: &Connection, key: &str) -> bool {
        matches!(find(key), Some((_, _, k @ Kind::Bool(_))) if current(db, key, *k) == json!(true))
    }

    /// [`Directory::setting_num`] for a caller that already holds the database.
    pub(crate) fn setting_num_in(&self, db: &Connection, key: &str) -> u32 {
        match find(key) {
            Some((_, _, k @ Kind::Num(..))) => current(db, key, *k).as_u64().unwrap_or(0) as u32,
            _ => 0,
        }
    }

    /// A numeric setting (its default when nobody changed it). An unknown key is 0.
    pub fn setting_num(&self, key: &str) -> u32 {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        match find(key) {
            Some((_, _, k @ Kind::Num(..))) => current(&db, key, *k).as_u64().unwrap_or(0) as u32,
            _ => 0,
        }
    }

    /// The signed-in account's site roles, or 403 unless it holds one of `any`. (Checked on its own
    /// hold of the lock: an admin revoked in the instant before their own request runs may finish
    /// that one request, as with any session check.)
    pub(crate) fn site_may(&self, h: &HeaderMap, any: &[&str]) -> Res<(u64, Vec<String>)> {
        let (account, _) = self.who(h)?;
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let mine = roles(&db, account);
        if mine.iter().any(|r| any.contains(&r.as_str())) { Ok((account, mine)) } else { Err(no(StatusCode::FORBIDDEN, "you don't have a role for that")) }
    }
}

/// `GET /api/admin/settings`: every setting with its value and default.
pub(super) async fn settings(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    d.site_may(&h, &["site_admin", "staff"])?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let list: Vec<Value> = SETTINGS
        .iter()
        .map(|(key, says, kind)| match kind {
            Kind::Bool(def) => json!({ "key": key, "says": says, "kind": "bool", "default": def, "value": current(&db, key, *kind) }),
            Kind::Num(def, lo, hi) => json!({ "key": key, "says": says, "kind": "number", "default": def, "least": lo, "most": hi, "value": current(&db, key, *kind) }),
        })
        .collect();
    Ok(Json(json!({ "settings": list })))
}

#[derive(Deserialize)]
pub(super) struct SetSetting {
    key: String,
    value: Value,
}

/// `PUT /api/admin/settings {key, value}`: changes one setting, audited.
pub(super) async fn set_setting(State(d): State<Directory>, h: HeaderMap, Json(b): Json<SetSetting>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (admin, _) = d.site_may(&h, &["site_admin"])?;
    let (key, _, kind) = find(&b.key).ok_or_else(|| bad("there's no such setting"))?;
    let stored = match (kind, &b.value) {
        (Kind::Bool(_), Value::Bool(v)) => v.to_string(),
        (Kind::Num(_, lo, hi), Value::Number(n)) => {
            let v = n.as_u64().filter(|v| (u64::from(*lo)..=u64::from(*hi)).contains(v)).ok_or_else(|| bad(format!("that's a whole number from {lo} to {hi}")))?;
            v.to_string()
        }
        _ => return Err(bad("that isn't the kind of value this setting holds")),
    };
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let before = current(&db, key, *kind);
    // the change and its record stand or fall together
    atomically(&db, || {
        db.execute("INSERT INTO site_settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", params![key, stored]).map_err(oops)?;
        audit(&db, Some(admin), "setting.set", key, &format!("{before} -> {stored}"))
    })?;
    Ok(Json(json!({ "key": key, "value": current(&db, key, *kind) })))
}

#[derive(Deserialize)]
pub(super) struct AuditQuery {
    before: Option<i64>,
    limit: Option<i64>,
}

/// `GET /api/admin/audit?before=<id>&limit=<n>`: the log, newest first, up to 100 at a time.
pub(super) async fn audit_log(State(d): State<Directory>, h: HeaderMap, axum::extract::Query(q): axum::extract::Query<AuditQuery>) -> Res<Json<Value>> {
    d.site_may(&h, &["site_admin", "staff"])?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db
        .prepare("SELECT id, at, actor, action, target, detail FROM audit_log WHERE id < ?1 ORDER BY id DESC LIMIT ?2")
        .map_err(oops)?;
    let rows: Vec<Value> = st
        .query_map(params![q.before.unwrap_or(i64::MAX), q.limit.unwrap_or(50).clamp(1, 100)], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "actor": r.get::<_, String>(2)?,
                       "action": r.get::<_, String>(3)?, "target": r.get::<_, String>(4)?, "detail": r.get::<_, String>(5)? }))
        })
        .map_err(oops)?
        .flatten()
        .collect();
    Ok(Json(json!({ "entries": rows })))
}

/// `GET /api/admin/roles`: who holds which site role.
pub(super) async fn list_roles(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    d.site_may(&h, &["site_admin", "staff"])?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db.prepare("SELECT r.account, a.name, r.role FROM site_roles r JOIN accounts a ON a.id = r.account ORDER BY a.name, r.role").map_err(oops)?;
    let rows: Vec<(i64, String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(oops)?.flatten().collect();
    let list: Vec<Value> = rows
        .into_iter()
        .map(|(id, name, role)| json!({ "account": crate::urn::user(&db, id as u64), "name": name, "role": role }))
        .collect();
    Ok(Json(json!({ "roles": list })))
}

#[derive(Deserialize)]
pub(super) struct SetRole {
    name: String,
    role: String,
    grant: bool,
}

/// `POST /api/admin/roles {name, role, grant}`: gives or takes a site role, audited. The last
/// site admin can't be removed, so the site is never left with nobody to run it.
pub(super) async fn set_role(State(d): State<Directory>, h: HeaderMap, Json(b): Json<SetRole>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (admin, _) = d.site_may(&h, &["site_admin"])?;
    if !ROLES.contains(&b.role.as_str()) {
        return Err(bad("there's no such role"));
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let (target, _) = crate::people::named(&db, &b.name)?;
    if !b.grant && b.role == "site_admin" {
        let admins: i64 = db.query_row("SELECT COUNT(*) FROM site_roles WHERE role = 'site_admin'", [], |r| r.get(0)).map_err(oops)?;
        if admins <= 1 && has(&db, target, "site_admin") {
            return Err(no(StatusCode::CONFLICT, "the site keeps at least one admin"));
        }
    }
    let urn = crate::urn::user(&db, target).ok_or_else(|| oops(()))?;
    atomically(&db, || {
        let changed = if b.grant {
            db.execute("INSERT OR IGNORE INTO site_roles (account, role) VALUES (?1, ?2)", params![target as i64, b.role])
        } else {
            db.execute("DELETE FROM site_roles WHERE account = ?1 AND role = ?2", params![target as i64, b.role])
        }
        .map_err(oops)?;
        if changed > 0 { audit(&db, Some(admin), if b.grant { "role.grant" } else { "role.revoke" }, &urn, &b.role) } else { Ok(()) }
    })?;
    Ok(Json(json!({ "account": urn, "role": b.role, "granted": b.grant })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_is_inside_its_bounds() {
        for (key, _, kind) in SETTINGS {
            if let Kind::Num(d, lo, hi) = kind {
                assert!((lo..=hi).contains(&d), "{key}");
            }
        }
        let mut keys: Vec<_> = SETTINGS.iter().map(|s| s.0).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SETTINGS.len(), "a key twice");
    }
}
