//! Reads for the APIs that act for a person (task C7a): the vox MCP server (`bins/vox-mcp`) shows
//! someone their own account, workspaces and the listings they may see, and gets them here.
//!
//! Each read is introspection (A7) with an answer: the API sends its own secret as the bearer and
//! the person's access token in the form, and the directory checks the token exactly as
//! introspection does (meant for this API, signed, unexpired, its sign-in still live) before it
//! answers for the token's account, within the token's scopes. So the token only ever goes back to
//! the server that issued it, never on to another API (ADR 0015 section 6), and the API can't read
//! anyone who hasn't signed in to it: its secret alone opens nothing.
//!
//! `POST /api/oauth/reads/{read}` with `token=<access token>` (and, for `listings`, optional `kind`,
//! `limit` and `offset`):
//!
//! | read | scope | answer |
//! | --- | --- | --- |
//! | `me` | `vox:profile` | `{"urn", "name", "tag"}` |
//! | `workspaces` | `vox:workspaces.read` | `{"workspaces": [...]}`, as `GET /api/workspaces` |
//! | `listings` | `vox:listings.read` | `{"listings": [...]}`, as `GET /api/listings` for that person |
//! | `support_list` | `vox:support.read` | `{"bundles": [{id, sent, bytes}]}`: the support bundles sent while signed in as them |
//! | `support_get` | `vox:support.read` | with `id`: `{"grant"}` to read that bundle of theirs once (support.rs) |
//! | `support_delete` | `vox:support.delete` | with `id`: `{"grant"}` to delete that bundle of theirs once |
//!
//! A token that isn't live answers 401 `{"error": "invalid_token"}`; one without the read's
//! scope answers 403 `{"error": "insufficient_scope", "scope": ...}`, so the API can pass the
//! challenge on to its client.

use super::introspect::{answer, caller, live, refuse_caller};
use super::*;
use axum::extract::Path;

/// The reads, each with the scope it needs.
pub(crate) const READS: &[(&str, &str)] = &[("me", "vox:profile"), ("workspaces", "vox:workspaces.read"), ("listings", "vox:listings.read"),
    ("support_list", "vox:support.read"),
    ("support_get", "vox:support.read"),
    ("support_delete", "vox:support.delete"),
];

/// Reads for one person, per API, in `WINDOW`: far above what a chat asks for.
const READS_PER_PERSON: u32 = 300;

fn refuse(status: StatusCode, error: &'static str, more: Value) -> Response {
    let mut v = json!({ "error": error });
    if let (Some(v), Some(more)) = (v.as_object_mut(), more.as_object()) {
        v.extend(more.clone());
    }
    (status, [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))], Json(v)).into_response()
}

fn number(f: &HashMap<String, String>, name: &str) -> Result<Option<u32>, String> {
    match f.get(name).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) => v.parse().map(Some).map_err(|_| format!("{name} is a whole number")),
    }
}

/// `POST /api/oauth/reads/{read}`.
pub(crate) async fn read(State(d): State<Directory>, ConnectInfo(addr): ConnectInfo<SocketAddr>, h: HeaderMap, Path(what): Path<String>, body: axum::body::Bytes) -> Response {
    let Some(o) = d.oauth() else { return not_on() };
    let Some(callers) = o.introspect.get() else { return not_on() };
    let secret = h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(vox_oauth::bearer);
    let Some(resource) = secret.and_then(|s| caller(callers, s)) else {
        // only wrong secrets count against an address: every person's reads come from the API's
        if d.tried_up_to(&format!("oread:{}", d.visitor(addr, &h)), REQUESTS_PER_ADDRESS) {
            return oerr(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many requests from this address: wait a few minutes").into_response();
        }
        return refuse_caller();
    };
    let Some(&(_, scope)) = READS.iter().find(|(r, _)| *r == what) else {
        return refuse(StatusCode::NOT_FOUND, "invalid_request", json!({ "error_description": "there's no such read" }));
    };
    let f = match form(&h, &body) {
        Ok(f) => f,
        Err(e) => return e.into_response(),
    };
    let Some(token) = f.get("token").filter(|t| !t.is_empty()) else {
        return oerr(StatusCode::BAD_REQUEST, "invalid_request", "send the token").into_response();
    };
    let Some(l) = live(&d, o, resource, token) else {
        return refuse(StatusCode::UNAUTHORIZED, "invalid_token", json!({}));
    };
    if !l.scopes.iter().any(|s| s == scope) {
        return refuse(StatusCode::FORBIDDEN, "insufficient_scope", json!({ "scope": scope }));
    }
    if d.tried_up_to(&format!("oread:{resource}:{}", l.account), READS_PER_PERSON) {
        return oerr(StatusCode::TOO_MANY_REQUESTS, "temporarily_unavailable", "too many reads for this person: wait a few minutes").into_response();
    }
    let (kind, limit, offset) = match (number(&f, "limit"), number(&f, "offset")) {
        (Ok(limit), Ok(offset)) => (f.get("kind").filter(|k| !k.is_empty()).cloned(), limit, offset),
        (Err(e), _) | (_, Err(e)) => return refuse(StatusCode::BAD_REQUEST, "invalid_request", json!({ "error_description": e })),
    };
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let said = match what.as_str() {
        "me" => Ok(json!({
            "urn": l.said["sub"],
            "name": db.query_row("SELECT name FROM accounts WHERE id = ?1", params![l.account as i64], |r| r.get::<_, String>(0)).ok(),
            "tag": crate::names::tag_of(&db, l.account),
        })),
        "workspaces" => crate::workspaces::of_account(&db, l.account).map(|w| json!({ "workspaces": w })),
        "support_list" => Ok(json!({ "bundles": crate::support::of_account(&db, l.account) })),
        "support_get" | "support_delete" => crate::support::grant(&d, &db, l.account, &what, f.get("id")).map_err(|(s, m)| ApiError(s, m)),
        _ => crate::listings::browse_for(&db, Some(l.account), kind.as_deref(), limit, offset).map(|l| json!({ "listings": l })),
    };
    match said {
        Ok(v) => answer(v),
        Err(e) => refuse(e.0, "invalid_request", json!({ "error_description": e.1 })),
    }
}
