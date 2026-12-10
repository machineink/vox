//! Releases (ADR 0012, 0013, 0014; C3): the numbered versions of a listing that people launch.
//!
//! - **A release names its content by hash**: a world snapshot (`vox-format`, 32 hex digits), a
//!   signed pack (64 hex digits, one a member of the workspace uploaded and the moderators approved) or a structure version (32 hex
//!   digits, of a structure the listing's workspace owns). A world release may name the packs it
//!   uses.
//! - **Numbered per listing**, from 1, in the order they are made; a number is never given again,
//!   withdrawn or not.
//! - **States**: `draft` (changeable), `in_review`, `live`, `held` (a moderator stopped it) and
//!   `withdrawn`. A content manager releases alone (ADR 0012): submitting a draft puts it in review,
//!   and until the review agent exists (C6) it goes live at once unless the site setting
//!   `hold_releases` is on; then it waits in the moderators' queue, and a moderator sends it live or
//!   holds it. A content manager may withdraw a release that isn't already withdrawn.
//! - **Immutable once submitted**: the content, packs and rating of anything but a draft never
//!   change. The table refuses it too (a trigger), so no later code path can.
//! - **Rated as released** (ADR 0014): the listing's rating and descriptors when it is submitted,
//!   raised to the highest of its packs' live releases, so a world is rated at least as its packs
//!   (and takes their descriptors). A pack with no live release adds nothing.
//! - **Who sees a release**: the workspace's members, all of them; anyone else, a live release of a
//!   listing they may see, within their age, never 18+ (locked, as listings).
//! - `forked_from` and `fork_policy` are reserved (ADR 0013): kept empty for now.
//!
//! Members, and moderators, also see the latest agent review and moderator decision on a release
//! (the statement of reasons, `reviews`).
//!
//! API: `GET/POST /api/listings/{urn}/releases`, `GET/POST /api/releases/{urn}` (a draft's
//! content), `POST /api/releases/{urn}/submit`, `POST /api/releases/{urn}/withdraw`, and for
//! moderators `GET /api/admin/releases` (the queue) and `POST /api/admin/releases/review {release,
//! live, reason}`. Changes of state are audited.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::listings::{LOCKED, Listed, RATINGS};
use crate::workspaces::{Action, may};
use crate::{ApiError, Directory, Res, bad, json_only, now};

/// The most packs one world release may name.
const PACKS_MOST: usize = 64;
/// The most releases one listing may have.
const MOST_EACH: i64 = 1000;
/// Who works the moderators' queue.
const MODERATORS: &[&str] = &["site_admin", "staff", "moderator"];

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "there's no such release".into())
}

fn forbidden(why: &str) -> ApiError {
    ApiError(StatusCode::FORBIDDEN, why.into())
}

fn conflict(why: &str) -> ApiError {
    ApiError(StatusCode::CONFLICT, why.into())
}

/// Makes the table, and the trigger that keeps a submitted release as it was.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS releases (
             id INTEGER PRIMARY KEY, listing INTEGER NOT NULL, number INTEGER NOT NULL, content TEXT NOT NULL,
             packs TEXT NOT NULL, rating TEXT NOT NULL, rank INTEGER NOT NULL, descriptors TEXT NOT NULL,
             state TEXT NOT NULL, author INTEGER NOT NULL, created INTEGER NOT NULL,
             decider INTEGER, decided INTEGER, forked_from TEXT, fork_policy TEXT,
             UNIQUE (listing, number));
         CREATE INDEX IF NOT EXISTS releases_content ON releases (content, state);
         CREATE INDEX IF NOT EXISTS releases_state ON releases (state);
         CREATE TRIGGER IF NOT EXISTS releases_frozen BEFORE UPDATE OF listing, number, content, packs, rating, rank, descriptors ON releases
             WHEN OLD.state != 'draft'
             BEGIN SELECT RAISE(ABORT, 'a submitted release does not change'); END;",
    )
    .map_err(|e| e.to_string())
}

/// A release as stored.
struct Row {
    id: i64,
    listing: i64,
    number: i64,
    content: String,
    packs: String,
    rating: String,
    rank: usize,
    descriptors: String,
    state: String,
    created: i64,
    decided: Option<i64>,
}

const COLUMNS: &str = "id, listing, number, content, packs, rating, rank, descriptors, state, created, decided";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        listing: r.get(1)?,
        number: r.get(2)?,
        content: r.get(3)?,
        packs: r.get(4)?,
        rating: r.get(5)?,
        rank: r.get::<_, i64>(6)?.clamp(0, LOCKED as i64) as usize,
        descriptors: r.get(7)?,
        state: r.get(8)?,
        created: r.get(9)?,
        decided: r.get(10)?,
    })
}

fn load(db: &Connection, id: i64) -> Option<Row> {
    db.query_row(&format!("SELECT {COLUMNS} FROM releases WHERE id = ?1"), params![id], row).optional().ok().flatten()
}

fn by_urn(db: &Connection, urn: &str) -> Res<Row> {
    let (kind, key) = crate::urn::find(db, urn).ok_or_else(missing)?;
    if kind != "release" {
        return Err(missing());
    }
    load(db, key.parse().map_err(|_| missing())?).ok_or_else(missing)
}

fn member(db: &Connection, l: &Listed, viewer: Option<u64>) -> bool {
    viewer.is_some_and(|me| may(db, me, Action::ViewInternal, l.workspace))
}

/// May `viewer` see release `r` of listing `l` (which they may see)? Members, any; others, a live
/// one within their age and not locked.
fn visible(db: &Connection, l: &Listed, r: &Row, viewer: Option<u64>) -> bool {
    member(db, l, viewer) || (r.state == "live" && r.rank < LOCKED && r.rank <= crate::listings::ceiling(db, viewer, now()))
}

fn view(db: &Connection, r: &Row) -> Value {
    let packs: Value = serde_json::from_str(&r.packs).unwrap_or(json!([]));
    let descriptors: Value = serde_json::from_str(&r.descriptors).unwrap_or(json!([]));
    json!({
        "urn": crate::urn::of(db, "release", &r.id.to_string()),
        "listing": crate::urn::of(db, "listing", &r.listing.to_string()),
        "number": r.number,
        "content": r.content,
        "packs": packs,
        "rating": r.rating,
        "descriptors": descriptors,
        "state": r.state,
        "locked": r.rank >= LOCKED,
        "created": r.created,
        "decided": r.decided,
        "forked_from": Value::Null,
        "fork_policy": Value::Null,
    })
}

/// A release with the latest review and decision on it: for its workspace's members (their
/// statement of reasons) and the moderators.
fn with_reasons(db: &Connection, r: &Row) -> Value {
    let mut v = view(db, r);
    if let (Some(m), Some(urn)) = (v.as_object_mut(), crate::urn::of(db, "release", &r.id.to_string())) {
        let (review, decision) = crate::reviews::statement(db, &urn);
        m.insert("review".into(), review);
        m.insert("decision".into(), decision);
    }
    v
}

/// The row id of the release a URN names, if it is in review (for the review agent).
pub(crate) fn in_review(db: &Connection, urn: &str) -> Res<i64> {
    let r = by_urn(db, urn)?;
    if r.state == "in_review" { Ok(r.id) } else { Err(conflict(&format!("that release is {}, not in review", r.state))) }
}

/// The review agent's route for a release in review: clean goes live, failed is held (back to the
/// content manager with the findings as reasons), flagged waits for a moderator.
pub(crate) fn routed(db: &Connection, id: i64, urn: &str, route: &str, agent: u64) -> Res<()> {
    let to = match route {
        "clean" => "live",
        "failed" => "held",
        _ => return Ok(()),
    };
    let n = db.execute("UPDATE releases SET state = ?2, decider = ?3, decided = ?4 WHERE id = ?1 AND state = 'in_review'", params![id, to, agent as i64, now() as i64]).map_err(oops)?;
    if n == 0 {
        return Err(conflict("it changed meanwhile: look again"));
    }
    crate::site::audit(db, Some(agent), &format!("release.{to}"), urn, &format!("review agent: {route}"))
}

/// What the review agent reads of the releases in review: each with its listing's kind, title,
/// summary, rating and answers (the claimed rating it checks against), oldest first.
pub(crate) fn to_review(db: &Connection) -> Res<Vec<Value>> {
    let mut st = db.prepare(&format!("SELECT {COLUMNS} FROM releases WHERE state = 'in_review' ORDER BY created, id LIMIT 200")).map_err(oops)?;
    let rows: Vec<Row> = st.query_map([], row).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
    Ok(rows
        .iter()
        .map(|r| {
            let mut v = with_reasons(db, r);
            if let Some(m) = v.as_object_mut() {
                m.insert("listing_claims".into(), crate::listings::claims(db, r.listing).unwrap_or(Value::Null));
            }
            v
        })
        .collect())
}

/// A release's small card for `/urn/<urn>`, for a viewer who may see it.
pub(crate) fn card(db: &Connection, key: &str, viewer: Option<u64>) -> Option<Value> {
    let r = load(db, key.parse().ok()?)?;
    let l = crate::listings::seen_id(db, r.listing, viewer)?;
    visible(db, &l, &r, viewer).then(|| json!({ "listing": crate::urn::of(db, "listing", &r.listing.to_string()), "number": r.number, "rating": r.rating, "state": r.state }))
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Checks a release's content against its listing's kind: the shape of its hash, and for a pack or
/// a structure that it is one the workspace may release.
fn check_content(db: &Connection, l: &Listed, content: &str, packs: &[String]) -> Res<()> {
    if l.kind != "world" && !packs.is_empty() {
        return Err(bad("only a world release names packs"));
    }
    if packs.len() > PACKS_MOST {
        return Err(bad(format!("a world release names at most {PACKS_MOST} packs")));
    }
    if let Some(p) = packs.iter().find(|p| !hex(p, 64)) {
        return Err(bad(format!("{} isn't a pack's hash (64 hex digits)", p.chars().take(70).collect::<String>())));
    }
    match l.kind.as_str() {
        "world" if hex(content, 32) => Ok(()),
        "world" => Err(bad("a world release is its snapshot's hash (32 hex digits)")),
        "pack" if hex(content, 64) => {
            // approved, and uploaded by one of the workspace's members: nobody releases another's pack as theirs
            let ours = db
                .query_row(
                    "SELECT 1 FROM packs p JOIN workspace_members m ON m.account = p.owner WHERE p.blake3 = ?1 AND p.state = 'approved' AND m.workspace = ?2",
                    params![content, l.workspace],
                    |_| Ok(()),
                )
                .optional()
                .map_err(oops)?
                .is_some();
            if ours { Ok(()) } else { Err(bad("release a pack a member of this workspace uploaded, once the moderators have approved it")) }
        }
        "pack" => Err(bad("a pack release is the pack's hash (64 hex digits)")),
        "structure" if hex(content, 32) => {
            let ours = db
                .query_row(
                    "SELECT 1 FROM structure_versions v JOIN structure_workspaces w ON w.structure = v.structure WHERE v.version = ?1 AND w.workspace = ?2",
                    params![content, l.workspace],
                    |_| Ok(()),
                )
                .optional()
                .map_err(oops)?
                .is_some();
            if ours { Ok(()) } else { Err(bad("that isn't a version of a structure this workspace owns")) }
        }
        _ => Err(bad("a structure release is one of its versions (32 hex digits)")),
    }
}

/// The rating and descriptors a release of `l` naming `packs` gets now: the listing's, raised to
/// the highest live release of each pack, with their descriptors added.
fn rate(db: &Connection, l: &Listed, packs: &[String]) -> Res<(&'static str, usize, Vec<String>)> {
    let mut rank = l.rank;
    let mut descriptors = l.descriptors.clone();
    for p in packs {
        let found: Vec<(i64, String)> = {
            let mut st = db
                .prepare("SELECT r.rank, r.descriptors FROM releases r JOIN listings l ON l.id = r.listing WHERE r.content = ?1 AND r.state = 'live' AND l.kind = 'pack'")
                .map_err(oops)?;
            st.query_map(params![p], |r| Ok((r.get(0)?, r.get(1)?))).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?
        };
        for (r, d) in found {
            rank = rank.max(r.clamp(0, LOCKED as i64) as usize);
            for d in serde_json::from_str::<Vec<String>>(&d).unwrap_or_default() {
                if !descriptors.contains(&d) {
                    descriptors.push(d);
                }
            }
        }
    }
    Ok((RATINGS[rank], rank, descriptors))
}

fn clean_packs(packs: Option<Vec<String>>) -> Vec<String> {
    let mut packs = packs.unwrap_or_default();
    packs.sort();
    packs.dedup();
    packs
}

/// `GET /api/listings/{urn}/releases`: a listing's releases, newest first. Members see every
/// state; others the live ones they may see.
pub(super) async fn of_listing(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let viewer = d.account(&h).map(|(id, _)| id);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let l = crate::listings::seen(&db, &urn, viewer)?;
    let mut st = db.prepare(&format!("SELECT {COLUMNS} FROM releases WHERE listing = ?1 ORDER BY number DESC")).map_err(oops)?;
    let rows: Vec<Row> = st.query_map(params![l.id], row).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
    let inside = member(&db, &l, viewer);
    let list: Vec<Value> = rows.iter().filter(|r| visible(&db, &l, r, viewer)).map(|r| if inside { with_reasons(&db, r) } else { view(&db, r) }).collect();
    Ok(Json(json!({ "releases": list })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    content: String,
    #[serde(default)]
    packs: Option<Vec<String>>,
}

/// The listing a member is acting on, with the refusals in the right order: someone who can't see
/// it is told it isn't there; a member without the role is told so.
fn acting_on(db: &Connection, urn: &str, me: u64) -> Res<Listed> {
    let l = crate::listings::seen(db, urn, Some(me))?;
    if !member(db, &l, Some(me)) {
        return Err(ApiError(StatusCode::NOT_FOUND, "there's no such listing".into()));
    }
    if !may(db, me, Action::Release, l.workspace) {
        return Err(forbidden("only a content manager releases"));
    }
    Ok(l)
}

/// `POST /api/listings/{urn}/releases {content, packs?}`: a new draft with the next number.
pub(super) async fn create(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<Draft>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let packs = clean_packs(b.packs);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let l = acting_on(&db, &urn, me)?;
    check_content(&db, &l, &b.content, &packs)?;
    let (rating, rank, descriptors) = rate(&db, &l, &packs)?;
    let packs_json = serde_json::to_string(&packs).map_err(oops)?;
    let descriptors = serde_json::to_string(&descriptors).map_err(oops)?;
    let id = crate::site::atomically(&db, || {
        let (n, top): (i64, i64) = db.query_row("SELECT COUNT(*), COALESCE(MAX(number), 0) FROM releases WHERE listing = ?1", params![l.id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(oops)?;
        if n >= MOST_EACH {
            return Err(bad(format!("a listing has at most {MOST_EACH} releases")));
        }
        db.execute(
            "INSERT INTO releases (listing, number, content, packs, rating, rank, descriptors, state, author, created)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'draft', ?8, ?9)",
            params![l.id, top + 1, b.content, packs_json, rating, rank as i64, descriptors, me as i64, now() as i64],
        )
        .map_err(oops)?;
        let id = db.last_insert_rowid();
        let urn = crate::urn::of(&db, "release", &id.to_string()).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), "release.create", &urn, &format!("{} {}", top + 1, b.content))?;
        Ok(id)
    })?;
    Ok(Json(view(&db, &load(&db, id).ok_or_else(|| oops(()))?)))
}

/// `GET /api/releases/{urn}`: one release, for whoever may see it.
pub(super) async fn show(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let viewer = d.account(&h).map(|(id, _)| id);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let r = by_urn(&db, &urn)?;
    let l = crate::listings::seen_id(&db, r.listing, viewer).ok_or_else(missing)?;
    if !visible(&db, &l, &r, viewer) {
        return Err(missing());
    }
    Ok(Json(if member(&db, &l, viewer) { with_reasons(&db, &r) } else { view(&db, &r) }))
}

/// A world release `viewer` may launch or join (C4, sessions.rs): live, of a world listing, and one
/// they may see (their age, never 18+ for others). Its row id, its listing's URN and its content.
pub(crate) fn playable(db: &Connection, urn: &str, viewer: u64) -> Res<(i64, String, String)> {
    let r = by_urn(db, urn)?;
    let l = crate::listings::seen_id(db, r.listing, Some(viewer)).ok_or_else(missing)?;
    if !visible(db, &l, &r, Some(viewer)) {
        return Err(missing());
    }
    if l.kind != "world" || r.state != "live" {
        return Err(conflict("only a live world release is played"));
    }
    let listing = crate::urn::of(db, "listing", &l.id.to_string()).ok_or_else(|| oops(()))?;
    Ok((r.id, listing, r.content))
}

/// A world listing's draft a content manager is pinning a world's snapshot to (sessions.rs): its row
/// id and its listing's workspace.
pub(crate) fn world_draft(db: &Connection, urn: &str, me: u64) -> Res<(i64, i64)> {
    let (r, l) = release_acting_on(db, urn, me)?;
    if l.kind != "world" {
        return Err(bad("only a world release is pinned to a world"));
    }
    if r.state != "draft" {
        return Err(conflict("a submitted release does not change: make a new one"));
    }
    Ok((r.id, l.workspace))
}

/// Makes `content` (a pinned snapshot's root) a draft's content, unless it was submitted meanwhile.
pub(crate) fn set_draft_content(db: &Connection, id: i64, content: &str) -> Res<()> {
    let n = db.execute("UPDATE releases SET content = ?2 WHERE id = ?1 AND state = 'draft'", params![id, content]).map_err(oops)?;
    if n == 0 { Err(conflict("a submitted release does not change: make a new one")) } else { Ok(()) }
}

/// The release a content manager is acting on, and its listing.
fn release_acting_on(db: &Connection, urn: &str, me: u64) -> Res<(Row, Listed)> {
    let r = by_urn(db, urn)?;
    let l = crate::listings::seen_id(db, r.listing, Some(me)).filter(|l| member(db, l, Some(me))).ok_or_else(missing)?;
    if !may(db, me, Action::Release, l.workspace) {
        return Err(forbidden("only a content manager releases"));
    }
    Ok((r, l))
}

/// `POST /api/releases/{urn} {content, packs?}`: changes a draft. Anything submitted is refused.
pub(super) async fn change(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<Draft>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let packs = clean_packs(b.packs);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let (r, l) = release_acting_on(&db, &urn, me)?;
    if r.state != "draft" {
        return Err(conflict("a submitted release does not change: make a new one"));
    }
    check_content(&db, &l, &b.content, &packs)?;
    let (rating, rank, descriptors) = rate(&db, &l, &packs)?;
    let packs_json = serde_json::to_string(&packs).map_err(oops)?;
    let descriptors = serde_json::to_string(&descriptors).map_err(oops)?;
    crate::site::atomically(&db, || {
        // the state is checked again in the statement, so a submit in between can't be overwritten
        let n = db
            .execute(
                "UPDATE releases SET content = ?2, packs = ?3, rating = ?4, rank = ?5, descriptors = ?6 WHERE id = ?1 AND state = 'draft'",
                params![r.id, b.content, packs_json, rating, rank as i64, descriptors],
            )
            .map_err(oops)?;
        if n == 0 {
            return Err(conflict("a submitted release does not change: make a new one"));
        }
        crate::site::audit(&db, Some(me), "release.change", &urn, &b.content)
    })?;
    Ok(Json(view(&db, &load(&db, r.id).ok_or_else(|| oops(()))?)))
}

/// `POST /api/releases/{urn}/submit`: a draft goes to review with its rating as it is now, and
/// live at once unless `hold_releases` is on.
pub(super) async fn submit(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let (r, l) = release_acting_on(&db, &urn, me)?;
    if r.state != "draft" {
        return Err(conflict("only a draft is submitted"));
    }
    let packs: Vec<String> = serde_json::from_str(&r.packs).unwrap_or_default();
    // rated now: the listing's answers and the packs' releases may have changed since the draft
    let (rating, rank, descriptors) = rate(&db, &l, &packs)?;
    let descriptors = serde_json::to_string(&descriptors).map_err(oops)?;
    let hold = d.setting_bool_in(&db, "hold_releases");
    crate::site::atomically(&db, || {
        let t = now() as i64;
        let n = db
            .execute("UPDATE releases SET rating = ?2, rank = ?3, descriptors = ?4 WHERE id = ?1 AND state = 'draft'", params![r.id, rating, rank as i64, descriptors])
            .map_err(oops)?;
        if n == 0 {
            return Err(conflict("only a draft is submitted"));
        }
        db.execute("UPDATE releases SET state = 'in_review' WHERE id = ?1", params![r.id]).map_err(oops)?;
        crate::site::audit(&db, Some(me), "release.submit", &urn, rating)?;
        if !hold {
            // no review agent yet (C6): the content manager's word is the release
            db.execute("UPDATE releases SET state = 'live', decided = ?2 WHERE id = ?1", params![r.id, t]).map_err(oops)?;
            crate::site::audit(&db, Some(me), "release.live", &urn, "not held")?;
        }
        Ok(())
    })?;
    Ok(Json(view(&db, &load(&db, r.id).ok_or_else(|| oops(()))?)))
}

/// `POST /api/releases/{urn}/withdraw`: takes a release down for good. Its number stays used.
pub(super) async fn withdraw(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let (r, _) = release_acting_on(&db, &urn, me)?;
    crate::site::atomically(&db, || {
        let n = db.execute("UPDATE releases SET state = 'withdrawn', decided = ?2 WHERE id = ?1 AND state != 'withdrawn'", params![r.id, now() as i64]).map_err(oops)?;
        if n == 0 {
            return Err(conflict("it is withdrawn already"));
        }
        crate::site::audit(&db, Some(me), "release.withdraw", &urn, &r.state)
    })?;
    Ok(Json(view(&db, &load(&db, r.id).ok_or_else(|| oops(()))?)))
}

#[derive(Deserialize)]
pub(super) struct QueueQuery {
    state: Option<String>,
}

/// `GET /api/admin/releases?state=in_review|held`: the moderators' queue, oldest first.
pub(super) async fn queue(State(d): State<Directory>, h: HeaderMap, Query(q): Query<QueueQuery>) -> Res<Json<Value>> {
    d.site_may(&h, MODERATORS)?;
    let state = match q.state.as_deref().unwrap_or("in_review") {
        s @ ("in_review" | "held") => s,
        _ => return Err(bad("the queue is in_review or held")),
    };
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db.prepare(&format!("SELECT {COLUMNS} FROM releases WHERE state = ?1 ORDER BY created, id LIMIT 200")).map_err(oops)?;
    let rows: Vec<Row> = st.query_map(params![state], row).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
    let list: Vec<Value> = rows.iter().map(|r| with_reasons(&db, r)).collect();
    Ok(Json(json!({ "releases": list })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    release: String,
    live: bool,
    /// the statement of reasons the content manager reads (ADR 0014)
    reason: String,
}

/// `POST /api/admin/releases/review {release, live, reason}`: a moderator sends a release in
/// review (or held) live, or holds it, and says why. The decision is kept, with the agent's
/// findings it answered, as a test case for the checklist (`reviews`).
pub(super) async fn review(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Review>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.site_may(&h, MODERATORS)?;
    let reason = crate::reviews::check_reason(&b.reason)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let r = by_urn(&db, &b.release)?;
    let (to, from): (&str, &[&str]) = if b.live { ("live", &["in_review", "held"]) } else { ("held", &["in_review", "live"]) };
    if !from.contains(&r.state.as_str()) {
        return Err(conflict(&format!("a release that is {} can't be {to}", r.state)));
    }
    crate::site::atomically(&db, || {
        let n = db
            .execute("UPDATE releases SET state = ?2, decider = ?3, decided = ?4 WHERE id = ?1 AND state = ?5", params![r.id, to, me as i64, now() as i64, r.state])
            .map_err(oops)?;
        if n == 0 {
            return Err(conflict("it changed meanwhile: look again"));
        }
        crate::site::audit(&db, Some(me), &format!("release.{to}"), &b.release, "moderator")?;
        crate::reviews::decided(&db, &b.release, to, &reason, me)
    })?;
    Ok(Json(view(&db, &load(&db, r.id).ok_or_else(|| oops(()))?)))
}
