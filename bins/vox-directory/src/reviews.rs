//! The content review agent's queue, the directory side (ADR 0014, C6).
//!
//! - **The agent is an account with the site role `review_agent`.** It reads what waits for review
//!   (`GET /api/reviews/queue`: releases in review, with what their listing claims, and packs
//!   waiting for a moderator) and files a review of one item through the same checked API (`POST
//!   /api/reviews`): the checklist version it used, its findings (each with a rule, what it saw, a
//!   confidence and evidence: a position, an asset hash, a script line or a screenshot) and a route.
//! - **Routes** (ADR 0014): a `clean` release goes live; a `failed` one is held, back to the
//!   content manager with the findings as reasons; a `flagged` one waits for a moderator. The agent
//!   holds and labels, never deletes. For a pack the review is kept for the moderators beside it;
//!   approving a pack stays theirs (`packs`).
//! - **Moderators decide with reasons** (`POST /api/admin/releases/review`, `releases`). Each
//!   decision is kept beside the agent's last review of the item, so the pairs become test cases
//!   for the next checklist (`GET /api/admin/review-cases`).
//! - The content manager reads the latest review and decision on their release: the statement of
//!   reasons ([`statement`]).
//!
//! The agent itself (its model provider, the data processing agreement, the checklists' text) is
//! the owner's; this keeps what it files.

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{ApiError, Directory, Res, bad, json_only, now};

/// The routes a review takes.
pub const ROUTES: &[&str] = &["clean", "flagged", "failed"];
/// The kinds of evidence a finding points at.
pub const EVIDENCE: &[&str] = &["position", "asset", "script", "screenshot"];
const FINDINGS_MOST: usize = 100;
const EVIDENCE_MOST: usize = 20;
/// Who reads the cases.
const MODERATORS: &[&str] = &["site_admin", "staff", "moderator"];

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

/// Makes the tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS reviews (
             id INTEGER PRIMARY KEY, item TEXT NOT NULL, checklist TEXT NOT NULL, route TEXT NOT NULL,
             findings TEXT NOT NULL, agent INTEGER NOT NULL, at INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS reviews_item ON reviews (item, id);
         CREATE TABLE IF NOT EXISTS review_decisions (
             id INTEGER PRIMARY KEY, item TEXT NOT NULL, review INTEGER, decision TEXT NOT NULL,
             reason TEXT NOT NULL, moderator INTEGER NOT NULL, at INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS review_decisions_item ON review_decisions (item, id);",
    )
    .map_err(|e| e.to_string())
}

/// What a finding points at.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    kind: String,
    /// a position (`x,y,z`), an asset's hash, `script:line`, or a screenshot's hash
    at: String,
}

/// One finding of the agent's.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// the checklist rule it is about
    rule: String,
    /// what it saw, in words the content manager reads
    says: String,
    /// how sure, from 0 to 1
    confidence: f64,
    #[serde(default)]
    evidence: Vec<Evidence>,
}

fn short(s: &str, most: usize, what: &str) -> Res<()> {
    let n = s.chars().count();
    if n == 0 || n > most || s.chars().any(|c| c.is_control() && c != '\n') {
        return Err(bad(format!("{what} is 1 to {most} characters")));
    }
    Ok(())
}

/// Checks findings from the agent: bounded, finite, of known kinds.
fn check_findings(f: &[Finding]) -> Res<()> {
    if f.len() > FINDINGS_MOST {
        return Err(bad(format!("at most {FINDINGS_MOST} findings")));
    }
    for x in f {
        short(&x.rule, 80, "a finding's rule")?;
        short(&x.says, 1000, "what a finding says")?;
        if !x.confidence.is_finite() || !(0.0..=1.0).contains(&x.confidence) {
            return Err(bad("a confidence is from 0 to 1"));
        }
        if x.evidence.len() > EVIDENCE_MOST {
            return Err(bad(format!("at most {EVIDENCE_MOST} pieces of evidence a finding")));
        }
        for e in &x.evidence {
            if !EVIDENCE.contains(&e.kind.as_str()) {
                return Err(bad("evidence is a position, an asset, a script or a screenshot"));
            }
            short(&e.at, 200, "where evidence points")?;
        }
    }
    Ok(())
}

/// A moderator's statement of reasons: 3 to 1000 characters.
pub(crate) fn check_reason(r: &str) -> Res<String> {
    let r = r.trim();
    let n = r.chars().count();
    if !(3..=1000).contains(&n) || r.chars().any(|c| c.is_control() && c != '\n') {
        return Err(bad("say why, in 3 to 1000 characters"));
    }
    Ok(r.to_string())
}

/// The latest review of `item`, if any, with its row id.
fn latest(db: &Connection, item: &str) -> Option<(i64, Value)> {
    db.query_row(
        "SELECT id, checklist, route, findings, at FROM reviews WHERE item = ?1 ORDER BY id DESC LIMIT 1",
        params![item],
        |r| {
            let findings: String = r.get(3)?;
            Ok((r.get::<_, i64>(0)?, json!({ "checklist": r.get::<_, String>(1)?, "route": r.get::<_, String>(2)?, "findings": serde_json::from_str::<Value>(&findings).unwrap_or(json!([])), "at": r.get::<_, i64>(4)? })))
        },
    )
    .optional()
    .ok()
    .flatten()
}

/// The latest review and moderator decision on `item` (Null where there is none): the statement
/// of reasons its content manager and the moderators read.
pub(crate) fn statement(db: &Connection, item: &str) -> (Value, Value) {
    let review = latest(db, item).map(|(_, v)| v).unwrap_or(Value::Null);
    let decision = db
        .query_row("SELECT decision, reason, at FROM review_decisions WHERE item = ?1 ORDER BY id DESC LIMIT 1", params![item], |r| {
            Ok(json!({ "decision": r.get::<_, String>(0)?, "reason": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)? }))
        })
        .optional()
        .ok()
        .flatten()
        .unwrap_or(Value::Null);
    (review, decision)
}

/// Keeps a moderator's decision on `item` beside the agent's latest review of it (in the caller's
/// transaction).
pub(crate) fn decided(db: &Connection, item: &str, decision: &str, reason: &str, moderator: u64) -> Res<()> {
    let review = latest(db, item).map(|(id, _)| id);
    db.execute(
        "INSERT INTO review_decisions (item, review, decision, reason, moderator, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![item, review, decision, reason, moderator as i64, now() as i64],
    )
    .map_err(oops)?;
    Ok(())
}

/// `GET /api/reviews/queue`: what waits for the agent: releases in review and packs pending.
pub(super) async fn queue(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    d.site_may(&h, &["review_agent"])?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let releases = crate::releases::to_review(&db)?;
    let packs: Vec<Value> = {
        let mut st = db.prepare("SELECT blake3, id, version, size, created FROM packs WHERE state = 'pending' ORDER BY created, blake3 LIMIT 200").map_err(oops)?;
        let rows: Vec<(String, String, String, i64, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
        rows.into_iter()
            .map(|(hash, id, version, size, created)| {
                let urn = crate::urn::of(&db, "pack", &hash);
                let review = urn.as_deref().and_then(|u| latest(&db, u)).map(|(_, v)| v).unwrap_or(Value::Null);
                json!({ "urn": urn, "blake3": hash, "id": id, "version": version, "size": size, "created": created, "review": review })
            })
            .collect()
    };
    Ok(Json(json!({ "releases": releases, "packs": packs })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct File {
    /// a release's or a pack's URN
    item: String,
    checklist: String,
    route: String,
    #[serde(default)]
    findings: Vec<Finding>,
}

/// `POST /api/reviews {item, checklist, route, findings}`: the agent files a review of one item
/// waiting for it, and the release takes the route.
pub(super) async fn file(State(d): State<Directory>, h: HeaderMap, Json(b): Json<File>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (agent, _) = d.site_may(&h, &["review_agent"])?;
    if !ROUTES.contains(&b.route.as_str()) {
        return Err(bad("a route is clean, flagged or failed"));
    }
    if !(1..=40).contains(&b.checklist.len()) || !b.checklist.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)) {
        return Err(bad("a checklist version is 1 to 40 letters, digits, dots, dashes or underscores"));
    }
    check_findings(&b.findings)?;
    if b.route != "clean" && b.findings.is_empty() {
        return Err(bad("a flagged or failed review says what it found"));
    }
    let findings = serde_json::to_string(&b.findings).map_err(oops)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let gone = || ApiError(StatusCode::NOT_FOUND, "there's no such item".into());
    let (kind, key) = crate::urn::find(&db, &b.item).ok_or_else(gone)?;
    crate::site::atomically(&db, || {
        match kind.as_str() {
            "release" => {
                let id = crate::releases::in_review(&db, &b.item)?;
                insert(&db, &b, &findings, agent)?;
                crate::releases::routed(&db, id, &b.item, &b.route, agent)?;
            }
            "pack" => {
                let pending = db.query_row("SELECT 1 FROM packs WHERE blake3 = ?1 AND state = 'pending'", params![key], |_| Ok(())).optional().map_err(oops)?.is_some();
                if !pending {
                    return Err(ApiError(StatusCode::CONFLICT, "that pack isn't waiting for review".into()));
                }
                insert(&db, &b, &findings, agent)?;
            }
            _ => return Err(gone()),
        }
        crate::site::audit(&db, Some(agent), "review.file", &b.item, &format!("{} {}", b.checklist, b.route))
    })?;
    let (review, decision) = statement(&db, &b.item);
    Ok(Json(json!({ "item": b.item, "review": review, "decision": decision })))
}

fn insert(db: &Connection, b: &File, findings: &str, agent: u64) -> Res<()> {
    db.execute(
        "INSERT INTO reviews (item, checklist, route, findings, agent, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![b.item, b.checklist, b.route, findings, agent as i64, now() as i64],
    )
    .map_err(oops)?;
    Ok(())
}

#[derive(Deserialize)]
pub(super) struct Cases {
    limit: Option<u32>,
}

/// `GET /api/admin/review-cases?limit=`: moderators' decisions, newest first, each with the agent's
/// review it answered: the test cases for the next checklist. Nobody is named in them.
pub(super) async fn cases(State(d): State<Directory>, h: HeaderMap, Query(q): Query<Cases>) -> Res<Json<Value>> {
    d.site_may(&h, MODERATORS)?;
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db
        .prepare(
            "SELECT d.item, d.decision, d.reason, d.at, r.checklist, r.route, r.findings
             FROM review_decisions d LEFT JOIN reviews r ON r.id = d.review ORDER BY d.id DESC LIMIT ?1",
        )
        .map_err(oops)?;
    type CaseRow = (String, String, String, i64, Option<String>, Option<String>, Option<String>);
    let rows: Vec<CaseRow> = st
        .query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
        .map_err(oops)?
        .collect::<Result<_, _>>()
        .map_err(oops)?;
    let list: Vec<Value> = rows
        .into_iter()
        .map(|(item, decision, reason, at, checklist, route, findings)| {
            let agent = route.map(|route| json!({ "checklist": checklist, "route": route, "findings": findings.and_then(|f| serde_json::from_str::<Value>(&f).ok()).unwrap_or(json!([])) }));
            json!({ "item": item, "decision": decision, "reason": reason, "at": at, "agent": agent })
        })
        .collect();
    Ok(Json(json!({ "cases": list })))
}
