//! URNs (ADR 0010): every individual resource gets `urn:vox:<type>:<id>` for life, a random
//! 128-bit id in lower-case base32, never a row number or a name. The `urns` table is the
//! registry: integer keys stay private join keys inside the database, and anything that leaves
//! it (tokens, API answers, the audit log) names a resource by its URN.
//!
//! Only accounts (`user`) have URNs so far: OAuth access tokens name their subject by one. Every
//! account gets its URN when the database opens or, for one made since, the first time it is
//! asked for. More types join as their tables arrive.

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
#[allow(dead_code)]
pub(super) fn is_urn(s: &str, kind: &str) -> bool {
    s.strip_prefix("urn:vox:")
        .and_then(|r| r.strip_prefix(kind))
        .and_then(|r| r.strip_prefix(':'))
        .is_some_and(|id| id.len() == 26 && id.bytes().all(|b| ALPHABET.contains(&b)))
}

/// Makes the registry and gives every account that has none its URN.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS urns (
             urn TEXT PRIMARY KEY, kind TEXT NOT NULL, local INTEGER NOT NULL, created INTEGER NOT NULL,
             tombstoned INTEGER, UNIQUE (kind, local));",
    )
    .map_err(|e| e.to_string())?;
    let missing: Vec<i64> = {
        let mut q = db
            .prepare("SELECT id FROM accounts WHERE id NOT IN (SELECT local FROM urns WHERE kind = 'user')")
            .map_err(|e| e.to_string())?;
        q.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?.filter_map(Result::ok).collect()
    };
    for account in missing {
        user(db, account as u64).ok_or("couldn't give an account its URN")?;
    }
    Ok(())
}

/// The URN of `account`, made the first time it is asked for. None only when the database
/// refuses the write.
pub(super) fn user(db: &Connection, account: u64) -> Option<String> {
    let found: Option<String> = db
        .query_row("SELECT urn FROM urns WHERE kind = 'user' AND local = ?1", params![account as i64], |r| r.get(0))
        .optional()
        .ok()?;
    if found.is_some() {
        return found;
    }
    let urn = format!("urn:vox:user:{}", random_id());
    db.execute(
        "INSERT INTO urns (urn, kind, local, created) VALUES (?1, 'user', ?2, ?3)",
        params![urn, account as i64, now() as i64],
    )
    .ok()?;
    Some(urn)
}

/// The account a user URN names, unless it is unknown or tombstoned.
#[allow(dead_code)]
pub(super) fn account_of(db: &Connection, urn: &str) -> Option<u64> {
    db.query_row("SELECT local FROM urns WHERE urn = ?1 AND kind = 'user' AND tombstoned IS NULL", params![urn], |r| {
        r.get::<_, i64>(0)
    })
    .optional()
    .ok()
    .flatten()
    .map(|a| a as u64)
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
}
