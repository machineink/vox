//! The sign-in methods linked to an account (ADR 0011 item 1, B3.1): Steam and Discord today,
//! passkeys (`passkeys`), Google and Apple when they arrive, several to one account.
//!
//! - **Linking happens while signed in** (`social::link`): a provider identity already linked to
//!   *another* account is refused and never merged; the browser keeps its own session.
//! - **The last sign-in method can't be unlinked.** A method is a linked identity, or the account's
//!   password while it has one (password sign-in goes with B3's retirement, and then this counts
//!   identities alone).
//! - Unlinking is recorded in the audit log, by URN.
//!
//! API (JSON, signed in): `GET /api/identities` (what is linked, since when, whether there is a
//! password) and `POST /api/identities/unlink {site}`.

#[allow(unused_imports)]
use super::*;

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

/// How many ways in an account has: its linked identities, its passkeys, and its password if it has one.
pub(crate) fn methods(db: &Connection, account: u64) -> i64 {
    let linked: i64 = db.query_row("SELECT COUNT(*) FROM identities WHERE account = ?1", params![account as i64], |r| r.get(0)).unwrap_or(0);
    let password: i64 = db.query_row("SELECT pass != '' FROM accounts WHERE id = ?1", params![account as i64], |r| r.get(0)).unwrap_or(0);
    linked + crate::passkeys::count(db, account) + password
}

/// `GET /api/identities`.
pub(super) async fn list(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db.prepare("SELECT site, created FROM identities WHERE account = ?1 ORDER BY site").map_err(oops)?;
    let rows: Vec<Value> = st.query_map(params![me as i64], |r| Ok(json!({ "site": r.get::<_, String>(0)?, "linked_at": r.get::<_, i64>(1)? }))).map_err(oops)?.flatten().collect();
    let password: bool = db.query_row("SELECT pass != '' FROM accounts WHERE id = ?1", params![me as i64], |r| r.get(0)).map_err(oops)?;
    Ok(Json(json!({ "identities": rows, "password": password, "may_unlink": methods(&db, me) > 1 })))
}

#[derive(Deserialize)]
pub(super) struct Unlink {
    site: String,
}

/// `POST /api/identities/unlink {site}`: takes a linked site off the account, unless it is the
/// only way in.
pub(super) async fn unlink(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Unlink>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::site::atomically(&db, || {
        let linked: i64 = db.query_row("SELECT COUNT(*) FROM identities WHERE account = ?1 AND site = ?2", params![me as i64, b.site], |r| r.get(0)).map_err(oops)?;
        if linked == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "that isn't linked to your account".into()));
        }
        // checked inside the transaction, under the same hold of the connection as the delete
        if methods(&db, me) <= 1 {
            return Err(ApiError(StatusCode::CONFLICT, "that's the only way you can sign in: add another first".into()));
        }
        db.execute("DELETE FROM identities WHERE account = ?1 AND site = ?2", params![me as i64, b.site]).map_err(oops)?;
        let urn = crate::urn::user(&db, me).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), "identity.unlink", &urn, &b.site)
    })?;
    Ok(Json(json!({ "unlinked": b.site })))
}
