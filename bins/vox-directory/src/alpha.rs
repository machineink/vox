//! Alpha codes (ADR 0009 item 4, B7): while the site setting `alpha_gate` is on, a new account
//! needs a code. Signing in is never gated, and neither is browsing public content.
//!
//! - **A code** is 100 random bits written as `xxxxx-xxxxx-xxxxx-xxxxx` (base32). Only its SHA-256
//!   is stored, so it can be shown once, at issue, and never again; a code has no URN (ADR 0010,
//!   "secrets get no URN"). It has uses, an expiry and an issuer.
//! - **Who issues:** staff and site admins without limit. A workspace owner issues up to the
//!   `alpha_quota_per_month` setting in any 30 days (an owner of a workspace that isn't their
//!   personal one, B9).
//! - **Spending** is atomic: one `UPDATE ... WHERE uses_left > 0 AND expires > now`, in the same
//!   transaction that makes the account, so a code never goes unspent for an account made with it
//!   nor spent for one that failed to be made.
//! - **Where a code is given:** `alpha` in the body of `POST /api/signup` and of the Steam ticket
//!   call; for Steam and Discord sign-in in the browser, `POST /api/alpha/hold {code}` checks it
//!   (without spending) and keeps it in a ten-minute cookie the sign-in's return reads. An invite
//!   link may carry one (`/?alpha=<code>` fills the sign-up form).
//!
//! API (JSON, signed in unless noted): `POST /api/alpha/codes {uses, days}` (the code, once),
//! `GET /api/alpha/codes` (yours, without the text), `POST /api/alpha/revoke {id}`,
//! `POST /api/alpha/hold {code}` (signed out is fine).

#[allow(unused_imports)]
use super::*;

/// The most uses one code may be given.
const USES_MOST: u32 = 100;
/// The most days one code may last.
const DAYS_MOST: u32 = 90;
/// The window a workspace owner's quota counts over, s.
const QUOTA_WINDOW: u64 = 30 * 24 * 3600;
/// Starts the cookie that holds a code across Steam's and Discord's round trip.
pub(crate) const COOKIE: &str = "vox_alpha";
/// Code checks one address may make in a window (the codes are long; this only bounds noise).
const TRIES_PER_ADDRESS: u32 = 20;

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

/// Makes the tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS alpha_codes (
             id INTEGER PRIMARY KEY, hash TEXT NOT NULL UNIQUE, issuer INTEGER NOT NULL,
             uses_total INTEGER NOT NULL, uses_left INTEGER NOT NULL, expires INTEGER NOT NULL, created INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS alpha_codes_issuer ON alpha_codes (issuer, created);
         CREATE TABLE IF NOT EXISTS alpha_redemptions (code INTEGER NOT NULL, account INTEGER NOT NULL, at INTEGER NOT NULL);",
    )
    .map_err(|e| e.to_string())
}

/// A new code: 20 base32 characters in four groups of five.
fn new_code() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("random");
    let n = u128::from_be_bytes(b);
    let chars: Vec<char> = (0..20).map(|i| ALPHABET[((n >> (i * 5)) & 31) as usize] as char).collect();
    chars.chunks(5).map(|g| g.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// What a person typed, as the code it names: lower case, without dashes or spaces. None when
/// it can't be a code at all (so nothing is looked up for it).
pub(crate) fn normal(typed: &str) -> Option<String> {
    let s: String = typed.chars().filter(|c| !matches!(c, '-' | ' ')).map(|c| c.to_ascii_lowercase()).collect();
    (s.len() == 20 && s.bytes().all(|b| ALPHABET.contains(&b))).then_some(s)
}

/// Is this a code that can be spent now (not spent, expired or revoked)? Doesn't spend it.
pub(crate) fn valid(db: &Connection, typed: &str) -> bool {
    let Some(code) = normal(typed) else { return false };
    db.query_row("SELECT 1 FROM alpha_codes WHERE hash = ?1 AND uses_left > 0 AND expires > ?2", params![sha(&code), now() as i64], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

/// Spends one use of the code for `account`: true when there was one. Run it in the transaction
/// that makes the account.
pub(crate) fn spend(db: &Connection, typed: &str, account: u64) -> bool {
    let Some(code) = normal(typed) else { return false };
    let hash = sha(&code);
    // a database error is "no": the account is not made, and nothing is spent in a rolled-back transaction
    let spent = db.execute("UPDATE alpha_codes SET uses_left = uses_left - 1 WHERE hash = ?1 AND uses_left > 0 AND expires > ?2", params![hash, now() as i64]);
    if spent != Ok(1) {
        return false;
    }
    // the record of who used it is part of spending: without it the spend fails too
    db.execute(
        "INSERT INTO alpha_redemptions (code, account, at) SELECT id, ?2, ?3 FROM alpha_codes WHERE hash = ?1",
        params![hash, account as i64, now() as i64],
    )
    .is_ok_and(|n| n == 1)
}

/// Is `account` an owner of a workspace they made or were given (not their personal one, which
/// everybody has)?
fn workspace_owner(db: &Connection, account: u64) -> bool {
    db.query_row(
        "SELECT 1 FROM workspace_members m JOIN workspaces w ON w.id = m.workspace
         WHERE m.account = ?1 AND w.personal = 0 AND (',' || m.roles || ',') LIKE '%,owner,%'",
        params![account as i64],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

/// May an account issue another code now? Staff and site admins always; a workspace owner while
/// they have issued fewer than the quota in the window.
fn may_issue(db: &Connection, account: u64, owner: bool, quota: u32) -> bool {
    if crate::site::has(db, account, "site_admin") || crate::site::has(db, account, "staff") {
        return true;
    }
    if !owner {
        return false;
    }
    let issued: i64 = db
        .query_row("SELECT COUNT(*) FROM alpha_codes WHERE issuer = ?1 AND created > ?2", params![account as i64, (now() - QUOTA_WINDOW) as i64], |r| r.get(0))
        .unwrap_or(i64::MAX);
    issued < i64::from(quota)
}

/// Why an account couldn't be made with a code.
pub(crate) enum Needs {
    /// the gate is on and no good code came
    Code,
}

/// The gate for a new account: with `alpha_gate` off, nothing is asked. With it on, `typed` must
/// be a code that spends. Run it where the account is made, in the same transaction.
pub(crate) fn admit(d: &Directory, db: &Connection, typed: Option<&str>, account: u64) -> Result<(), Needs> {
    if !d.setting_bool_in(db, "alpha_gate") {
        return Ok(());
    }
    if typed.is_some_and(|t| spend(db, t, account)) { Ok(()) } else { Err(Needs::Code) }
}

#[derive(Deserialize)]
pub(super) struct Issue {
    #[serde(default)]
    uses: Option<u32>,
    #[serde(default)]
    days: Option<u32>,
}

/// `POST /api/alpha/codes {uses, days}`: a new code, shown once.
pub(super) async fn issue(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Issue>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (account, _) = d.who(&h)?;
    let (uses, days) = (b.uses.unwrap_or(1), b.days.unwrap_or(14));
    if !(1..=USES_MOST).contains(&uses) || !(1..=DAYS_MOST).contains(&days) {
        return Err(bad(format!("1 to {USES_MOST} uses, lasting 1 to {DAYS_MOST} days")));
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let (id, code, expires) = crate::site::atomically(&db, || issue_code(d.setting_num_in(&db, "alpha_quota_per_month"), &db, account, uses, days))?;
    Ok(Json(json!({ "id": id, "code": code, "uses": uses, "expires": expires })))
}

/// Issues a code for `account`, within their quota (`quota`, the setting): its id, its text (shown
/// once) and when it runs out. Run it in a transaction: the check and the insert go together, so two
/// requests can't both take the last of a quota. An invite with a code (C5) issues one this way.
pub(crate) fn issue_code(quota: u32, db: &Connection, account: u64, uses: u32, days: u32) -> Res<(i64, String, u64)> {
    if !may_issue(db, account, workspace_owner(db, account), quota) {
        return Err(ApiError(StatusCode::FORBIDDEN, "you can't issue alpha codes (or you've used this month's)".into()));
    }
    let code = new_code();
    let t = now();
    let expires = t + u64::from(days) * 86400;
    db.execute(
        "INSERT INTO alpha_codes (hash, issuer, uses_total, uses_left, expires, created) VALUES (?1, ?2, ?3, ?3, ?4, ?5)",
        params![sha(&normal(&code).unwrap_or_default()), account as i64, uses, expires as i64, t as i64],
    )
    .map_err(oops)?;
    let id = db.last_insert_rowid();
    crate::site::audit(db, Some(account), "alpha.issue", &format!("alpha:{id}"), &format!("{uses} uses, {days} days"))?;
    Ok((id, code, expires))
}

/// `GET /api/alpha/codes`: the codes you issued, without their text.
pub(super) async fn mine(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (account, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db
        .prepare("SELECT id, uses_total, uses_left, expires, created FROM alpha_codes WHERE issuer = ?1 ORDER BY id DESC LIMIT 200")
        .map_err(oops)?;
    let rows: Vec<Value> = st
        .query_map(params![account as i64], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "uses": r.get::<_, i64>(1)?, "left": r.get::<_, i64>(2)?, "expires": r.get::<_, i64>(3)?, "created": r.get::<_, i64>(4)? }))
        })
        .map_err(oops)?
        .flatten()
        .collect();
    Ok(Json(json!({ "codes": rows })))
}

#[derive(Deserialize)]
pub(super) struct Revoke {
    id: i64,
}

/// `POST /api/alpha/revoke {id}`: ends a code you issued (staff: any). Uses already made stand.
pub(super) async fn revoke(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Revoke>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (account, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let staff = crate::site::has(&db, account, "site_admin") || crate::site::has(&db, account, "staff");
    crate::site::atomically(&db, || {
        let changed = db
            .execute(
                "UPDATE alpha_codes SET uses_left = 0 WHERE id = ?1 AND uses_left > 0 AND (issuer = ?2 OR ?3)",
                params![b.id, account as i64, staff],
            )
            .map_err(oops)?;
        if changed == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "no such code of yours".into()));
        }
        crate::site::audit(&db, Some(account), "alpha.revoke", &format!("alpha:{}", b.id), "")
    })?;
    Ok(Json(json!({ "revoked": true })))
}

#[derive(Deserialize)]
pub(super) struct Hold {
    code: String,
}

/// `POST /api/alpha/hold {code}`: for Steam and Discord sign-in, which leave the page and come
/// back: checks the code (without spending it) and keeps it in a ten-minute cookie that only the
/// sign-in's return reads. Signed out is fine; the answer says only yes or no.
pub(super) async fn hold(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, Json(b): Json<Hold>) -> Res<Response> {
    json_only(&h)?;
    if d.tried_up_to(&format!("alpha:{}", d.visitor(addr, &h)), TRIES_PER_ADDRESS) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "too many tries: wait a few minutes".into()));
    }
    let code = normal(&b.code).filter(|c| valid(&d.0.db.lock().unwrap_or_else(|e| e.into_inner()), c)).ok_or_else(|| bad("that isn't a good alpha code"))?;
    let secure = if d.0.secure { "; Secure" } else { "" };
    let cookie = format!("{COOKIE}={code}; Path=/auth; HttpOnly; SameSite=Lax; Max-Age=600{secure}");
    let cookie = HeaderValue::from_str(&cookie).map_err(oops)?;
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "held": true }))).into_response())
}

/// The code held in this browser's cookie, if any.
pub(crate) fn held(h: &HeaderMap) -> Option<String> {
    let c = h.get(header::COOKIE)?.to_str().ok()?;
    c.split(';').find_map(|p| p.trim().strip_prefix(&format!("{COOKIE}=")).map(String::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_have_the_shape_and_normalise() {
        let c = new_code();
        assert_eq!(c.len(), 23);
        assert_eq!(c.matches('-').count(), 3);
        assert_eq!(normal(&c).unwrap().len(), 20);
        assert_eq!(normal(&c.to_uppercase()), normal(&c));
        assert_eq!(normal(&c.replace('-', " ")), normal(&c));
        assert_ne!(new_code(), new_code());
        for bad in ["", "abc", "abcde-fghij-klmno-pqrs", "abcde-fghij-klmno-pqrs1", "abcde-fghij-klmno-pqrst-extra", "abcde-fghij-klmno-pqrs!"] {
            assert!(normal(bad).is_none(), "{bad}");
        }
    }

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE accounts (id INTEGER PRIMARY KEY, name TEXT);").unwrap();
        crate::site::migrate(&db).unwrap();
        migrate(&db).unwrap();
        db
    }

    #[test]
    fn a_workspace_owner_issues_up_to_the_quota_in_the_window() {
        let db = db();
        // not staff, not an owner: never
        assert!(!may_issue(&db, 1, false, 5));
        // an owner: until the quota is used
        for i in 0..3 {
            assert!(may_issue(&db, 1, true, 3), "{i}");
            db.execute("INSERT INTO alpha_codes (hash, issuer, uses_total, uses_left, expires, created) VALUES (?1, 1, 1, 1, 9999999999, ?2)", params![format!("h{i}"), now() as i64]).unwrap();
        }
        assert!(!may_issue(&db, 1, true, 3), "the quota is used");
        // codes older than the window don't count
        db.execute("UPDATE alpha_codes SET created = ?1", params![(now() - QUOTA_WINDOW - 10) as i64]).unwrap();
        assert!(may_issue(&db, 1, true, 3));
        // a quota of 0 means none
        assert!(!may_issue(&db, 1, true, 0));
        // staff are never limited
        db.execute("INSERT INTO site_roles (account, role) VALUES (2, 'staff')", []).unwrap();
        db.execute("UPDATE alpha_codes SET created = ?1, issuer = 2", params![now() as i64]).unwrap();
        assert!(may_issue(&db, 2, false, 0));
    }

    #[test]
    fn spending_is_once_per_use_and_stops_at_expiry() {
        let db = db();
        let c = new_code();
        let hash = sha(&normal(&c).unwrap());
        db.execute("INSERT INTO alpha_codes (hash, issuer, uses_total, uses_left, expires, created) VALUES (?1, 1, 2, 2, ?2, 0)", params![hash, (now() + 60) as i64]).unwrap();
        assert!(valid(&db, &c));
        assert!(spend(&db, &c, 10));
        assert!(spend(&db, &c.to_uppercase(), 11));
        assert!(!valid(&db, &c) && !spend(&db, &c, 12), "used up");
        let n: i64 = db.query_row("SELECT COUNT(*) FROM alpha_redemptions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        db.execute("UPDATE alpha_codes SET uses_left = 1, expires = ?1", params![now() as i64 - 1]).unwrap();
        assert!(!valid(&db, &c) && !spend(&db, &c, 13), "expired");
    }
}
