//! Quest progress, kept for the world servers (and read back by them).
//!
//! The directory only stores it. What a quest's `state` means is the world server's business, so
//! nothing here looks inside it beyond "a JSON object of at most [`STATE_MAX`] bytes".
//!
//! - One row per account and quest (`quest_progress`), with a `version` that counts writes.
//! - A write is compare-and-set: the caller says which version it read (`expect`, 0 for no row).
//!   If another server wrote in between, the answer is 409 with the current row, and the caller
//!   merges and tries again. Two worlds can then never overwrite each other's progress unseen.
//! - At most [`QUESTS_MAX`] rows per account, so a buggy or hostile world can't grow one account's
//!   rows without end.
//!
//! World servers only (with the world secret): `GET /api/world/quests?account=` and
//! `PUT /api/world/quests {account, quest, state, expect}`. There is no player-facing route: the
//! edge Worker refuses `/api/world/*`.

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::util::now;
use crate::{ApiError, Directory, Res, bad};

/// The most rows one account may have: a row for every quest a book can hold (finished ones keep
/// theirs) and the `_book` row of flags.
pub const QUESTS_MAX: usize = vox_core::quest::MAX_QUESTS + 1;
/// The longest a quest's `state` may be, as JSON text (bytes).
pub const STATE_MAX: usize = 2048;
/// The most rows a read returns (a little over [`QUESTS_MAX`], so a read never cuts a full set).
const READ_MAX: i64 = QUESTS_MAX as i64 + 8;

fn no(code: StatusCode, s: impl Into<String>) -> ApiError {
    ApiError(code, s.into())
}

fn oops<E>(_: E) -> ApiError {
    no(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again")
}

/// Makes the table.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS quest_progress (
             account INTEGER NOT NULL, quest TEXT NOT NULL, state TEXT NOT NULL,
             version INTEGER NOT NULL, updated INTEGER NOT NULL,
             PRIMARY KEY (account, quest));",
    )
    .map_err(|e| e.to_string())
}

/// Does this account exist? A SQL error is an error, not "no".
fn account_exists(db: &Connection, account: u64) -> Res<bool> {
    let found = db.query_row("SELECT 1 FROM accounts WHERE id = ?1", params![account as i64], |_| Ok(())).optional().map_err(oops)?;
    Ok(found.is_some())
}

#[derive(Deserialize)]
pub(crate) struct Whose {
    account: u64,
}

/// `GET /api/world/quests?account=`: the account's rows, at most [`READ_MAX`].
pub(crate) async fn list(State(d): State<Directory>, h: HeaderMap, Query(q): Query<Whose>) -> Res<Json<Value>> {
    d.from_world(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if !account_exists(&db, q.account)? {
        return Err(no(StatusCode::NOT_FOUND, "there's no such account"));
    }
    let mut st = db
        .prepare("SELECT quest, state, version FROM quest_progress WHERE account = ?1 ORDER BY quest LIMIT ?2")
        .map_err(oops)?;
    let rows = st
        .query_map(params![q.account as i64, READ_MAX], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
        .map_err(oops)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(oops)?;
    // A stored state is text we wrote from a JSON object; if it somehow isn't, send it as null
    // rather than failing the whole read.
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|(quest, state, version)| json!({ "quest": quest, "state": serde_json::from_str::<Value>(&state).unwrap_or(Value::Null), "version": version }))
        .collect();
    Ok(Json(json!({ "rows": rows })))
}

#[derive(Deserialize)]
pub(crate) struct Put {
    account: u64,
    quest: String,
    state: Value,
    /// the version the caller read; 0 when there was no row
    expect: u64,
}

/// `PUT /api/world/quests`: store `state` if the row is still at version `expect`.
pub(crate) async fn put(State(d): State<Directory>, h: HeaderMap, Json(p): Json<Put>) -> Res<(StatusCode, Json<Value>)> {
    d.from_world(&h)?;
    // `is_name` also takes `_book`, the name of a whole-book row.
    if !vox_core::dialogue::is_name(&p.quest) {
        return Err(bad("a quest is named in lower-case letters, digits and underscores"));
    }
    if !p.state.is_object() {
        return Err(bad("a quest's state is a JSON object"));
    }
    let text = serde_json::to_string(&p.state).map_err(oops)?;
    if text.len() > STATE_MAX {
        return Err(bad(format!("a quest's state is at most {STATE_MAX} bytes")));
    }
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if !account_exists(&db, p.account)? {
        return Err(no(StatusCode::NOT_FOUND, "there's no such account"));
    }
    let acct = p.account as i64;
    let tx = db.transaction().map_err(oops)?;
    let current: Option<(String, i64)> = tx
        .query_row("SELECT state, version FROM quest_progress WHERE account = ?1 AND quest = ?2", params![acct, p.quest], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(oops)?;
    let have = current.as_ref().map_or(0, |(_, v)| *v as u64);
    if have != p.expect {
        let (state, version) = current.unwrap_or_else(|| ("{}".into(), 0));
        let state = serde_json::from_str::<Value>(&state).unwrap_or(Value::Null);
        return Ok((StatusCode::CONFLICT, Json(json!({ "error": "the quest has changed: read it again", "state": state, "version": version }))));
    }
    let version = have + 1;
    if current.is_none() {
        let count: i64 = tx.query_row("SELECT COUNT(*) FROM quest_progress WHERE account = ?1", params![acct], |r| r.get(0)).map_err(oops)?;
        if count as usize >= QUESTS_MAX {
            return Err(bad(format!("an account has at most {QUESTS_MAX} quests")));
        }
        tx.execute(
            "INSERT INTO quest_progress (account, quest, state, version, updated) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![acct, p.quest, text, version as i64, now() as i64],
        )
        .map_err(oops)?;
    } else {
        tx.execute(
            "UPDATE quest_progress SET state = ?3, version = ?4, updated = ?5 WHERE account = ?1 AND quest = ?2",
            params![acct, p.quest, text, version as i64, now() as i64],
        )
        .map_err(oops)?;
    }
    tx.commit().map_err(oops)?;
    Ok((StatusCode::OK, Json(json!({ "version": version }))))
}
