//! Support bundles' admission and moderator reads (docs/design/support-bundles.md, section 6, with
//! the owner's decisions of 2026-12: moderators may read a bundle).
//!
//! The Worker stores the bundle in a private R2 bucket and never serves it; this module decides.
//! `POST /api/support/admit` (inside the container only; the Worker refuses it from outside) takes
//! the bundle's length and answers a new id, or 429 when the limiter says no. The id is `S-` and
//! eight Crockford base32 characters (40 random bits). The limiter counts by everyone, by the
//! visitor's address (guests) or by the account (signed in), and keeps no address or account id
//! beyond the window. `POST /api/support/may-read` (inside the container too; the Worker forwards
//! the visitor's cookie) answers yes only for a pack moderator, the same people who review packs.
//!
//! A bundle sent while signed in (the site's cookie, or the launcher's device credential) is tied
//! to that account: `admit` keeps its id, the account and its size and time in `support_bundles`
//! (a guest's is kept nowhere, as before). Its owner's own AI may then list, read and delete it
//! through the vox MCP server. The bytes stay in the Worker's bucket, so the directory hands the
//! server a one-minute, one-use **grant** for one bundle and one action (`oauth/reads.rs`:
//! `support_get`, `support_delete`, which check the token and its scope); the Worker trades the
//! grant back at `POST /api/support/grant` (inside the container only) before it serves or
//! deletes anything, and a delete's grant also drops the row. A bundle's row is dropped after 30
//! days with its bytes (the bucket's lifecycle).

use super::*;

/// The most a bundle may be: 2 MiB (the same cap as `vox_support::bundle::MAX_FILE`; the Worker
/// checks it first, this is the directory's own check).
pub const MAX_FILE: u64 = 2 * 1024 * 1024;

/// How many bundles a key may send: (in an hour, in a day). A guest is one address.
pub const GUEST: reports::Allowance = (2, 5);
/// One signed-in account.
pub const ACCOUNT: reports::Allowance = (5, 10);
/// Everyone together.
pub const EVERYONE: reports::Allowance = (40, 100);

/// The crockford base32 alphabet: no I, L, O or U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Whether `s` is an id this module makes: `S-` and eight characters of the alphabet.
pub fn id_ok(s: &str) -> bool {
    s.len() == 10 && s.starts_with("S-") && s[2..].bytes().all(|b| ALPHABET.contains(&b))
}

/// A new id: 40 random bits, five at a time, as eight characters.
pub fn new_id() -> Result<String, String> {
    let mut b = [0u8; 5];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    let mut bits = b.iter().fold(0u64, |n, &x| (n << 8) | x as u64);
    let mut out = String::from("S-");
    let mut chars = [0u8; 8];
    for c in chars.iter_mut().rev() {
        *c = ALPHABET[(bits & 31) as usize];
        bits >>= 5;
    }
    out.push_str(std::str::from_utf8(&chars).unwrap_or(""));
    Ok(out)
}

/// The key a guest's allowance is counted under. An IPv4 address is its own key. An IPv6 address
/// is keyed by its /64: a host holds a whole /64 and can rotate through it for nothing, so one
/// address is not one guest. An IPv4-mapped address (`::ffff:a.b.c.d`) is the IPv4 address.
pub fn guest_key(visitor: &str) -> String {
    match visitor.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let s = v6.segments();
                format!("{}/64", std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
        _ => visitor.to_string(),
    }
}

#[derive(Deserialize)]
pub struct Admit {
    /// the bundle's length in bytes, as the Worker counted it
    pub size: u64,
}

/// `POST /api/support/admit`: a new id for a bundle of `size` bytes, or 429 when the senders are
/// over their allowance. Counted before the Worker reads the body, so a refused sender costs
/// nothing but this call.
pub(crate) async fn admit(
    State(d): State<Directory>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    h: HeaderMap,
    Json(a): Json<Admit>,
) -> Res<Json<Value>> {
    json_only(&h)?;
    if a.size == 0 || a.size > MAX_FILE {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "a support bundle is 1 byte to 2 MiB".into()));
    }
    let mut keys = vec![("support:everyone".to_string(), EVERYONE)];
    // the site's cookie, or the launcher's device credential: a bundle is tied to either one's account
    let owner = d.account_or_device(&h);
    match owner.clone() {
        Some((id, _)) => keys.push((format!("support:account:{id}"), ACCOUNT)),
        None => keys.push((format!("support:guest:{}", guest_key(&d.visitor(addr, &h))), GUEST)),
    }
    if !d.0.support_sent.lock().unwrap_or_else(|e| e.into_inner()).allow(now(), &keys) {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "that's a lot of reports: try again later".into()));
    }
    let id = new_id().map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "no random numbers just now".into()))?;
    let mut evict: Vec<String> = vec![];
    if let Some((account, _)) = owner {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let t = now() as i64;
        let _ = db.execute("DELETE FROM support_bundles WHERE created < ?1", params![t - KEEP as i64]);
        evict = make_room(&db, account, a.size);
        db.execute("INSERT INTO support_bundles (id, account, created, size) VALUES (?1, ?2, ?3, ?4)", params![id, account as i64, t, a.size as i64])
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "couldn't note the bundle just now".into()))?;
    }
    Ok(Json(json!({ "id": id, "evict": evict })))
}

/// The most bundles one account keeps at once (the oldest go when a new one comes).
pub const KEEP_COUNT: usize = 20;
/// The most bytes one account's bundles hold together.
pub const KEEP_BYTES: u64 = 24 * 1024 * 1024;

/// Drops the oldest of `account`'s bundles until one of `size` bytes fits under the count and byte
/// caps; answers the ids dropped, for the Worker to delete from the bucket.
fn make_room(db: &Connection, account: u64, size: u64) -> Vec<String> {
    let Ok(mut q) = db.prepare("SELECT id, size FROM support_bundles WHERE account = ?1 ORDER BY created ASC, rowid ASC") else {
        return vec![];
    };
    let rows: Vec<(String, u64)> = q
        .query_map(params![account as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as u64)))
        .map(|r| r.filter_map(Result::ok).collect())
        .unwrap_or_default();
    let (mut count, mut bytes) = (rows.len(), rows.iter().map(|r| r.1).sum::<u64>());
    let mut out = vec![];
    for (id, n) in rows {
        if count < KEEP_COUNT && bytes + size <= KEEP_BYTES {
            break;
        }
        let _ = db.execute("DELETE FROM support_bundles WHERE id = ?1", params![id]);
        count -= 1;
        bytes -= n;
        out.push(id);
    }
    out
}

/// How long a bundle's row is kept, s: the bucket's 30 days.
const KEEP: u64 = 30 * 24 * 3600;
/// How long a grant lasts, s.
const GRANT_LIFETIME: u64 = 60;
/// Grants held at once; past it the oldest are dropped.
const GRANTS_MOST: usize = 256;

/// What a grant lets one bundle's owner's AI do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grant {
    pub id: String,
    pub action: &'static str,
    pub expires: u64,
}

/// A person's bundles, newest first, for the vox MCP server's list.
pub(crate) fn of_account(db: &Connection, account: u64) -> Vec<Value> {
    let Ok(mut q) = db.prepare("SELECT id, created, size FROM support_bundles WHERE account = ?1 AND created >= ?2 ORDER BY created DESC LIMIT 100") else {
        return vec![];
    };
    let rows = q.query_map(params![account as i64, now().saturating_sub(KEEP) as i64], |r| {
        Ok(json!({ "id": r.get::<_, String>(0)?, "sent": r.get::<_, i64>(1)?, "bytes": r.get::<_, i64>(2)? }))
    });
    rows.map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
}

/// A grant for `account`'s own bundle `id` to be read (`support_get`) or deleted
/// (`support_delete`). The same answer for a bundle that is not theirs and one that isn't there.
pub(crate) fn grant(d: &Directory, db: &Connection, account: u64, read: &str, id: Option<&String>) -> Result<Value, (StatusCode, String)> {
    let id = id.map(String::as_str).unwrap_or_default();
    if !id_ok(id) {
        return Err((StatusCode::BAD_REQUEST, "id is a support bundle id, like S-ABCD1234".into()));
    }
    let owned: Option<i64> =
        db.query_row("SELECT account FROM support_bundles WHERE id = ?1 AND created >= ?2", params![id, now().saturating_sub(KEEP) as i64], |r| r.get(0)).optional().ok().flatten();
    if owned != Some(account as i64) {
        return Err((StatusCode::NOT_FOUND, "no such bundle of yours (it may have expired)".into()));
    }
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "no random numbers just now".to_string()))?;
    let grant: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let action = if read == "support_delete" { "delete" } else { "get" };
    let t = now();
    let mut held = d.0.support_grants.lock().unwrap_or_else(|e| e.into_inner());
    held.retain(|_, g| g.expires > t);
    if held.len() >= GRANTS_MOST {
        return Err((StatusCode::TOO_MANY_REQUESTS, "too many requests for now; wait a minute".into()));
    }
    held.insert(grant.clone(), Grant { id: id.to_string(), action, expires: t + GRANT_LIFETIME });
    Ok(json!({ "grant": grant, "id": id, "action": action, "expires_in": GRANT_LIFETIME }))
}

#[derive(Deserialize)]
pub struct UseGrant {
    pub grant: String,
    pub id: String,
    pub action: String,
}

/// `POST /api/support/grant`: the Worker's check before it serves or deletes a bundle for a
/// grant. 200 once, only for that bundle and that action while it lasts; a delete also drops the
/// row. Anything else is the same 403.
pub(crate) async fn use_grant(State(d): State<Directory>, h: HeaderMap, Json(u): Json<UseGrant>) -> Res<Json<Value>> {
    json_only(&h)?;
    let no = || ApiError(StatusCode::FORBIDDEN, "that grant is not good for this".into());
    let mut held = d.0.support_grants.lock().unwrap_or_else(|e| e.into_inner());
    let g = held.get(&u.grant).cloned().ok_or_else(no)?;
    if g.expires <= now() || g.id != u.id || g.action != u.action {
        // a wrong ask spends the grant too: it is for one thing, once
        held.remove(&u.grant);
        return Err(no());
    }
    held.remove(&u.grant);
    drop(held);
    if g.action == "delete" {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let _ = db.execute("DELETE FROM support_bundles WHERE id = ?1", params![g.id]);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct MayRead {
    pub id: String,
}

/// `POST /api/support/may-read`: 200 for a pack moderator asking about a bundle id, 403 for any
/// other signed-in account, 401 with no session. The id is checked, not looked up: no bundle's
/// existence or owner is ever stored here.
pub(crate) async fn may_read(State(d): State<Directory>, h: HeaderMap, Json(r): Json<MayRead>) -> Res<Json<Value>> {
    json_only(&h)?;
    if !id_ok(&r.id) {
        return Err(bad("not a support bundle id"));
    }
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if !packs::is_moderator(&db, me)? {
        return Err(ApiError(StatusCode::FORBIDDEN, "only moderators read support bundles".into()));
    }
    Ok(Json(json!({ "read": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundles(rows: &[(&str, i64, i64)]) -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE support_bundles (id TEXT PRIMARY KEY, account INTEGER NOT NULL, created INTEGER NOT NULL, size INTEGER NOT NULL);").unwrap();
        for (id, at, size) in rows {
            db.execute("INSERT INTO support_bundles VALUES (?1, 7, ?2, ?3)", params![id, at, size]).unwrap();
        }
        db
    }

    #[test]
    fn the_oldest_bundles_go_when_the_count_or_the_bytes_are_over() {
        let many: Vec<(String, i64, i64)> = (0..KEEP_COUNT as i64).map(|i| (format!("S-{i:08}"), 100 + i, 1000)).collect();
        let rows: Vec<(&str, i64, i64)> = many.iter().map(|(a, b, c)| (a.as_str(), *b, *c)).collect();
        let db = bundles(&rows);
        assert_eq!(make_room(&db, 7, 1000), vec!["S-00000000".to_string()], "the twenty-first pushes out the oldest");
        assert!(make_room(&db, 8, 1000).is_empty(), "another account has room");
        // by bytes: two big ones and a small one; a 2 MiB newcomer under 24 MiB drops from the oldest
        let big = 11 * 1024 * 1024;
        let db = bundles(&[("S-AAAAAAAA", 1, big), ("S-BBBBBBBB", 2, big), ("S-CCCCCCCC", 3, 10)]);
        assert_eq!(make_room(&db, 7, 2 * 1024 * 1024), vec!["S-AAAAAAAA".to_string()]);
        assert_eq!(of_account_all(&db), 2, "the dropped one's row is gone");
    }

    fn of_account_all(db: &Connection) -> i64 {
        db.query_row("SELECT count(*) FROM support_bundles", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn ids_have_the_shape_we_make_and_no_other() {
        for _ in 0..200 {
            let id = new_id().expect("random");
            assert!(id_ok(&id), "{id}");
            assert_eq!(id.len(), 10);
        }
        assert!(id_ok("S-ABCDEFGH"));
        assert!(id_ok("S-23456789"));
        assert!(!id_ok("S-ABCDEFG"), "seven characters");
        assert!(!id_ok("S-ABCDEFGHJ"), "nine characters");
        assert!(!id_ok("s-ABCDEFGH"), "lower case prefix");
        assert!(!id_ok("S-ABCDEFGI"), "I is not in the alphabet");
        assert!(!id_ok("S-ABCDEFGL"), "L is not in the alphabet");
        assert!(!id_ok("S-ABCDEFGO"), "O is not in the alphabet");
        assert!(!id_ok("S-ABCDEFGU"), "U is not in the alphabet");
        assert!(!id_ok("S-ABCDEF/H"), "a slash");
        assert!(!id_ok("S-ABCDEFG\n"), "a line break");
    }

    #[test]
    fn a_guest_ipv6_address_is_counted_by_its_slash_64() {
        assert_eq!(guest_key("203.0.113.9"), "203.0.113.9", "IPv4 is unchanged");
        assert_eq!(guest_key("::ffff:203.0.113.9"), "203.0.113.9", "a mapped IPv4 address is the IPv4 address");
        let a = guest_key("2001:db8:1:2:aaaa:bbbb:cccc:1");
        assert_eq!(a, "2001:db8:1:2::/64");
        assert_eq!(a, guest_key("2001:db8:1:2:ffff::7"), "one /64 is one guest");
        assert_ne!(a, guest_key("2001:db8:1:3::1"), "another /64 is another guest");
        // the limiter sees the same key for every address in the /64
        let mut l = reports::Limiter::default();
        let t = 4_000_000;
        let keyed = |v: &str| vec![("support:everyone".to_string(), EVERYONE), (format!("support:guest:{}", guest_key(v)), GUEST)];
        assert!(l.allow(t, &keyed("2001:db8:1:2::1")));
        assert!(l.allow(t, &keyed("2001:db8:1:2::2")));
        assert!(!l.allow(t, &keyed("2001:db8:1:2:ffff::3")), "the third in the /64 is over the guest hour");
    }

    #[test]
    fn the_limiter_allows_two_guest_bundles_an_hour_and_five_a_day() {
        let mut l = reports::Limiter::default();
        let guest = |ip: &str| vec![("support:everyone".to_string(), EVERYONE), (format!("support:guest:{ip}"), GUEST)];
        let t = 2_000_000;
        assert!(l.allow(t, &guest("1.2.3.4")));
        assert!(l.allow(t, &guest("1.2.3.4")));
        assert!(!l.allow(t, &guest("1.2.3.4")), "two an hour");
        assert!(l.allow(t, &guest("5.6.7.8")), "another address has its own");
        assert!(l.allow(t + 3600, &guest("1.2.3.4")), "an hour on");
        assert!(l.allow(t + 3600, &guest("1.2.3.4")));
        assert!(l.allow(t + 7200, &guest("1.2.3.4")), "the fifth of the day");
        assert!(!l.allow(t + 7200, &guest("1.2.3.4")), "five a day");
        assert!(l.allow(t + 24 * 3600 + 1, &guest("1.2.3.4")), "the next day");
    }

    #[test]
    fn an_account_gets_five_an_hour_and_ten_a_day_and_everyone_is_capped() {
        let mut l = reports::Limiter::default();
        let acct = |n: u64| vec![("support:everyone".to_string(), EVERYONE), (format!("support:account:{n}"), ACCOUNT)];
        let t = 3_000_000;
        for _ in 0..ACCOUNT.0 {
            assert!(l.allow(t, &acct(1)));
        }
        assert!(!l.allow(t, &acct(1)), "five an hour");
        for _ in 0..(ACCOUNT.1 - ACCOUNT.0) {
            assert!(l.allow(t + 3600, &acct(1)));
        }
        assert!(!l.allow(t + 3600, &acct(1)), "ten a day");
        // everyone's ceiling holds whoever asks
        let mut l = reports::Limiter::default();
        for n in 0..EVERYONE.0 as u64 {
            assert!(l.allow(t, &[("support:everyone".to_string(), EVERYONE), (format!("support:account:{n}"), ACCOUNT)]));
        }
        assert!(!l.allow(t, &[("support:everyone".to_string(), EVERYONE), ("support:account:999".to_string(), ACCOUNT)]));
    }
}
