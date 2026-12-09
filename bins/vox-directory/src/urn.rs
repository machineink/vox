//! URNs (ADR 0010): every individual resource gets `urn:vox:<type>:<id>` for life, a random
//! 128-bit id in lower-case base32, never a row number or a name. The `urns` table is the
//! registry: integer keys stay private join keys inside the database, and anything that leaves
//! it (tokens, API answers, the audit log) names a resource by its URN.
//!
//! Accounts, crews, structures, packs and listed worlds have them: each gets its URN in the same
//! transaction that makes it (the creating handler calls [`of`]), the ones that already existed
//! when the database opens, and any other the first time it is asked for. A deleted resource's URN
//! is tombstoned, never reused. The responder at `GET /urn/<urn>` ([`resolve`]) answers for
//! whoever may see the resource, and the same 404 for one that is unknown, gone or hidden.

#[allow(unused_imports)]
use super::*;

/// RFC 4648 base32, lower case: no padding, nothing that needs escaping in a URL.
const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// 128 random bits as 26 base32 letters and digits.
fn random_id() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("random");
    let n = u128::from_be_bytes(b);
    // 26 five-bit groups cover 130 bits; the top two are always zero
    (0..26).rev().map(|i| ALPHABET[((n >> (i * 5)) & 31) as usize] as char).collect()
}

/// Does `s` have the shape of a URN of `kind` (`urn:vox:user:` and 26 base32 characters)?
pub(crate) fn is_urn(s: &str, kind: &str) -> bool {
    s.strip_prefix("urn:vox:")
        .and_then(|r| r.strip_prefix(kind))
        .and_then(|r| r.strip_prefix(':'))
        .is_some_and(|id| id.len() == 26 && id.bytes().all(|b| ALPHABET.contains(&b)))
}

/// The kinds of resource that have URNs (ADR 0010); more are added as their tables arrive.
pub(crate) const KINDS: &[&str] = &["user", "workspace", "crew", "listing", "release", "world", "session", "pack", "structure", "entitlement", "product"];

/// Makes the registry, moves an older one to the current shape, and gives every resource that has
/// none its URN: accounts, crews, structures and packs.
///
/// The registry keys a resource by `key` text (an integer row id in decimal, or a text id such as
/// a world's or a pack's hash), unique within its kind. Databases made by the first version of
/// the registry, which had an integer `local` column only, are rebuilt in place with every URN
/// kept.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    let err = |e: rusqlite::Error| e.to_string();
    let has = |table: &str, column: &str| -> Result<bool, String> {
        db.query_row("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2", params![table, column], |r| r.get::<_, i64>(0)).map(|n| n > 0).map_err(|e| e.to_string())
    };
    if has("urns", "local")? && !has("urns", "key")? {
        // the first shape: rebuild, keeping every URN (all of it or none: a failure rolls back)
        let rebuilt = db.execute_batch(
            "BEGIN IMMEDIATE;
             CREATE TABLE urns_new (
                 urn TEXT PRIMARY KEY, kind TEXT NOT NULL, key TEXT NOT NULL, created INTEGER NOT NULL,
                 tombstoned INTEGER, UNIQUE (kind, key));
             INSERT INTO urns_new (urn, kind, key, created, tombstoned)
                 SELECT urn, kind, CASE WHEN tombstoned IS NULL THEN CAST(local AS TEXT) ELSE 'gone:' || urn END, created, tombstoned FROM urns;
             DROP TABLE urns;
             ALTER TABLE urns_new RENAME TO urns;
             COMMIT;",
        );
        if let Err(e) = rebuilt {
            let _ = db.execute_batch("ROLLBACK");
            return Err(e.to_string());
        }
    }
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS urns (
             urn TEXT PRIMARY KEY, kind TEXT NOT NULL, key TEXT NOT NULL, created INTEGER NOT NULL,
             tombstoned INTEGER, UNIQUE (kind, key));",
    )
    .map_err(err)?;
    // every resource that exists now and has no URN (a table that isn't there has none to name)
    for (kind, table, column) in [("user", "accounts", "id"), ("crew", "crews", "id"), ("structure", "structures", "id"), ("pack", "packs", "blake3")] {
        if !has(table, column)? {
            continue;
        }
        let missing: Vec<String> = {
            let mut q = db
                .prepare(&format!("SELECT CAST({column} AS TEXT) FROM {table} WHERE CAST({column} AS TEXT) NOT IN (SELECT key FROM urns WHERE kind = ?1)"))
                .map_err(err)?;
            q.query_map(params![kind], |r| r.get(0)).map_err(err)?.collect::<Result<_, _>>().map_err(err)?
        };
        for key in missing {
            of(db, kind, &key).ok_or("couldn't give a resource its URN")?;
        }
    }
    Ok(())
}

/// The URN of the resource of `kind` known by `key`, made the first time it is asked for. None
/// only when the database refuses the write, or the kind isn't one.
pub(crate) fn of(db: &Connection, kind: &str, key: &str) -> Option<String> {
    if !KINDS.contains(&kind) {
        return None;
    }
    let found: Option<String> = db.query_row("SELECT urn FROM urns WHERE kind = ?1 AND key = ?2", params![kind, key], |r| r.get(0)).optional().ok()?;
    if found.is_some() {
        return found;
    }
    let urn = format!("urn:vox:{kind}:{}", random_id());
    db.execute("INSERT INTO urns (urn, kind, key, created) VALUES (?1, ?2, ?3, ?4)", params![urn, kind, key, now() as i64]).ok()?;
    Some(urn)
}

/// The URN of `account`.
pub(crate) fn user(db: &Connection, account: u64) -> Option<String> {
    of(db, "user", &account.to_string())
}

/// Marks the resource's URN as gone. The URN stays in the registry and is never given out again.
/// Its key is released too: SQLite hands a deleted row's id to the next row made, and that is a new
/// resource with a URN of its own.
pub(crate) fn tombstone(db: &Connection, kind: &str, key: &str) {
    let _ = db.execute(
        "UPDATE urns SET tombstoned = ?3, key = 'gone:' || urn WHERE kind = ?1 AND key = ?2 AND tombstoned IS NULL",
        params![kind, key, now() as i64],
    );
}

/// What a URN names: its kind and key, unless it is unknown or tombstoned (the two look the same).
pub(crate) fn find(db: &Connection, urn: &str) -> Option<(String, String)> {
    let shape = KINDS.iter().any(|k| is_urn(urn, k));
    if !shape {
        return None;
    }
    db.query_row("SELECT kind, key FROM urns WHERE urn = ?1 AND tombstoned IS NULL", params![urn], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten()
}

/// The account a user URN names, unless it is unknown or tombstoned.
#[allow(dead_code)]
pub(super) fn account_of(db: &Connection, urn: &str) -> Option<u64> {
    find(db, urn).filter(|(kind, _)| kind == "user").and_then(|(_, key)| key.parse().ok())
}

/// A resource's small public card, and the page that shows it (when it has one), for `viewer`
/// (None: signed out). None when the viewer may not see it. What may be seen is each module's own
/// rule: a person to themselves and their friends, a crew to its members, a structure to whoever
/// holds a right to use it, a pack once approved (or to its uploader and the moderators), a listing
/// to whoever its visibility and rating let see it (a release too, once live), a listed world to everyone.
fn card(d: &Directory, db: &Connection, kind: &str, key: &str, urn: &str, viewer: Option<u64>) -> Option<(Value, Option<String>)> {
    let base = |extra: Value| {
        let mut v = json!({ "urn": urn, "type": kind });
        if let (Some(m), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            m.extend(e.clone());
        }
        v
    };
    match kind {
        "user" => {
            let id: u64 = key.parse().ok()?;
            let me = viewer?;
            if me != id && !crate::people::friends(db, me, id) {
                return None;
            }
            let name: String = db.query_row("SELECT name FROM accounts WHERE id = ?1", params![id as i64], |r| r.get(0)).ok()?;
            Some((base(json!({ "name": name })), None))
        }
        "crew" => {
            let id: i64 = key.parse().ok()?;
            let me = viewer?;
            db.query_row("SELECT 1 FROM crew_members WHERE crew = ?1 AND account = ?2", params![id, me as i64], |_| Ok(())).ok()?;
            let (name, crew_kind): (String, String) = db.query_row("SELECT name, kind FROM crews WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?))).ok()?;
            Some((base(json!({ "name": name, "kind": crew_kind })), Some("/friends".into())))
        }
        "structure" => {
            let id: i64 = key.parse().ok()?;
            let held = crate::structures::allowed(db, id, viewer, vox_core::entitle::Right::Use).ok()?;
            Some((base(json!({ "name": held.name })), None))
        }
        "pack" => {
            let (owner, state, pack, version): (i64, String, String, String) =
                db.query_row("SELECT owner, state, id, version FROM packs WHERE blake3 = ?1", params![key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).ok()?;
            let allowed = state == "approved" || viewer.is_some_and(|me| me as i64 == owner || crate::packs::is_moderator(db, me).unwrap_or(false));
            allowed.then(|| (base(json!({ "id": pack, "version": version })), None))
        }
        "listing" => Some((base(crate::listings::card(db, key, viewer)?), None)),
        "release" => Some((base(crate::releases::card(db, key, viewer)?), None)),
        "world" => {
            let w = d.listed(key)?;
            Some((base(json!({ "id": w.id, "name": w.name })), Some(format!("/play?world={}", w.id))))
        }
        _ => None,
    }
}

/// `GET /urn/<urn>`: what a URN names, for whoever may see it. A browser (one that prefers HTML)
/// goes to the resource's page when it has one; everyone else gets the card as JSON. A URN that
/// is unknown, gone, or hidden from this viewer answers one and the same 404, so asking reveals
/// nothing about what exists.
pub(super) async fn resolve(State(d): State<Directory>, h: HeaderMap, axum::extract::Path(urn): axum::extract::Path<String>) -> Response {
    let nothing = || (StatusCode::NOT_FOUND, [(header::CACHE_CONTROL, "no-store")], Json(json!({ "error": "there's nothing here" }))).into_response();
    let viewer = d.account(&h).map(|(id, _)| id);
    let found = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        find(&db, &urn).and_then(|(kind, key)| card(&d, &db, &kind, &key, &urn, viewer))
    };
    let Some((card, page)) = found else { return nothing() };
    let wants_html = h.get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(|a| a.contains("text/html") && !a.contains("application/json"));
    // what is seen depends on who looks, so no shared cache keeps it
    let private = (header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    match page.filter(|_| wants_html).and_then(|p| HeaderValue::from_str(&p).ok()) {
        Some(to) => (StatusCode::SEE_OTHER, [(header::LOCATION, to), private]).into_response(),
        None => ([private], Json(card)).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_26_base32_characters_and_differ() {
        let a = random_id();
        let b = random_id();
        assert_eq!(a.len(), 26);
        assert_ne!(a, b);
        // the top two of 130 bits are zero, so the first character is one of the first eight
        assert!(b"abcdefgh".contains(&a.as_bytes()[0]), "{a}");
        assert!(is_urn(&format!("urn:vox:user:{a}"), "user"));
    }

    #[test]
    fn shapes_that_are_not_urns() {
        assert!(!is_urn("urn:vox:user:", "user"));
        assert!(!is_urn("urn:vox:crew:aaaaaaaaaaaaaaaaaaaaaaaaaa", "user"));
        assert!(!is_urn("urn:vox:user:AAAAAAAAAAAAAAAAAAAAAAAAAA", "user"));
        assert!(!is_urn("urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaa1", "user"));
        assert!(is_urn("urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaa2", "user"));
    }

    #[test]
    fn a_user_keeps_one_urn_and_old_accounts_get_theirs() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE accounts (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO accounts VALUES (1, 'a'), (2, 'b');")
            .unwrap();
        migrate(&db).unwrap();
        let one = user(&db, 1).unwrap();
        assert!(is_urn(&one, "user"));
        assert_eq!(user(&db, 1).unwrap(), one);
        assert_ne!(user(&db, 2).unwrap(), one);
        assert_eq!(account_of(&db, &one), Some(1));
        // running it again changes nothing
        migrate(&db).unwrap();
        assert_eq!(user(&db, 1).unwrap(), one);
        db.execute("UPDATE urns SET tombstoned = 1 WHERE urn = ?1", params![one]).unwrap();
        assert_eq!(account_of(&db, &one), None);
    }

    #[test]
    fn an_older_registry_is_rebuilt_with_every_urn_kept() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE accounts (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO accounts VALUES (1, 'a'), (2, 'b');
             CREATE TABLE urns (urn TEXT PRIMARY KEY, kind TEXT NOT NULL, local INTEGER NOT NULL, created INTEGER NOT NULL, tombstoned INTEGER, UNIQUE (kind, local));
             INSERT INTO urns VALUES ('urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaaa', 'user', 1, 5, NULL), ('urn:vox:user:bbbbbbbbbbbbbbbbbbbbbbbbbb', 'user', 2, 6, 7);",
        )
        .unwrap();
        migrate(&db).unwrap();
        assert_eq!(user(&db, 1).as_deref(), Some("urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaaa"));
        // a tombstone survives the rebuild, and is not handed out again
        assert_eq!(account_of(&db, "urn:vox:user:bbbbbbbbbbbbbbbbbbbbbbbbbb"), None);
        assert_eq!(find(&db, "urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaaa"), Some(("user".into(), "1".into())));
        migrate(&db).unwrap();
        assert_eq!(user(&db, 1).as_deref(), Some("urn:vox:user:aaaaaaaaaaaaaaaaaaaaaaaaaa"));
    }

    #[test]
    fn only_known_kinds_get_urns() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        assert!(of(&db, "thing", "1").is_none());
        assert!(of(&db, "world", "void").is_some_and(|u| is_urn(&u, "world")));
        assert!(find(&db, "urn:vox:thing:aaaaaaaaaaaaaaaaaaaaaaaaaa").is_none());
    }

    #[test]
    fn a_reused_row_id_is_a_new_resource_with_a_new_urn() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        let first = of(&db, "structure", "7").unwrap();
        tombstone(&db, "structure", "7");
        assert_eq!(find(&db, &first), None);
        let second = of(&db, "structure", "7").unwrap();
        assert_ne!(first, second, "a URN is never reused");
        assert_eq!(find(&db, &second), Some(("structure".into(), "7".into())));
        assert_eq!(find(&db, &first), None, "the old one stays gone");
        // tombstoning twice, or something that was never there, changes nothing
        tombstone(&db, "structure", "7");
        tombstone(&db, "structure", "99");
        assert_eq!(find(&db, &second), None);
    }
}
