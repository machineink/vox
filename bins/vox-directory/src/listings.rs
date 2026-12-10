//! Listings and their ratings (ADR 0012, 0014; C2): what a workspace offers to people, and who
//! may see it.
//!
//! A listing is a workspace's entry in the catalogue: a kind (`world`, `pack` or `structure`), a
//! title and summary, a **visibility** and a **rating**. Its content comes in releases (C3); the
//! listing is what people find.
//!
//! - **Visibility** (ADR 0012): `internal` (the workspace's members), `private` (members, and the
//!   accounts and crews it is shared with) or `public` (everyone, signed out too).
//! - **Rating** (ADR 0014): `everyone`, `13_plus`, `16_plus` or `18_plus`, with descriptors. The
//!   content manager answers a questionnaire ([`Answers`]); the answers are kept and the rating is
//!   derived from them ([`rate`]), raised (never lowered) by `at_least` when they know better.
//! - **Who sees what** ([`visible`]): members of the workspace see all its listings. Everyone
//!   else sees a listing only if its visibility lets them and its rating is at most their age
//!   allows ([`ceiling`]): signed out, `everyone` only; signed in, from the account's birth month
//!   (B6), and an account with none counts as 13, the youngest anyone may make an account.
//!   `18_plus` is **locked**: hidden from everyone but members until age verification exists. It
//!   is kept, not deleted, and opens when that exists.
//! - **Featured** listings come first when browsing. Featuring is site curation, so site admins
//!   and staff set it, not the workspace.
//!
//! A listing that may not be seen answers like one that doesn't exist.
//!
//! API: `GET /api/listings?kind=&limit=&offset=` (browse: public listings and private ones shared
//! with you, featured first), `GET /api/listings/{urn}`, `POST /api/listings/{urn}` (change),
//! `POST /api/listings/{urn}/shares {name | crew, share}`, `GET /api/workspaces/{urn}/listings`
//! (members), `POST /api/workspaces/{urn}/listings` (content managers) and `POST
//! /api/admin/listings/feature {listing, featured}` (site admins and staff). Changes are audited.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::workspaces::{Action, may};
use crate::{ApiError, Directory, Res, bad, json_only, now};

/// The kinds of thing a listing offers.
pub const KINDS: &[&str] = &["world", "pack", "structure"];
/// The visibilities, narrowest first.
pub const VISIBILITIES: &[&str] = &["internal", "private", "public"];
/// The ratings, lowest first: a rating's place here is its rank.
pub const RATINGS: &[&str] = &["everyone", "13_plus", "16_plus", "18_plus"];
/// The rank of `18_plus`, locked until age verification exists.
pub(crate) const LOCKED: usize = 3;
/// The most listings one workspace may have.
const MOST_EACH: i64 = 500;
/// The most accounts and crews one listing may be shared with.
const SHARES_MOST: i64 = 200;
/// The most listings one browse answers with.
const PAGE_MOST: u32 = 100;

fn oops<E>(_: E) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "try again".into())
}

fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "there's no such listing".into())
}

fn forbidden(why: &str) -> ApiError {
    ApiError(StatusCode::FORBIDDEN, why.into())
}

/// Makes the tables.
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS listings (
             id INTEGER PRIMARY KEY, workspace INTEGER NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
             summary TEXT NOT NULL, visibility TEXT NOT NULL, rating TEXT NOT NULL, rank INTEGER NOT NULL,
             answers TEXT NOT NULL, at_least TEXT, descriptors TEXT NOT NULL, featured INTEGER NOT NULL DEFAULT 0,
             created INTEGER NOT NULL, updated INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS listings_workspace ON listings (workspace);
         CREATE INDEX IF NOT EXISTS listings_browse ON listings (visibility, featured, updated);
         CREATE TABLE IF NOT EXISTS listing_shares (
             listing INTEGER NOT NULL, holder TEXT NOT NULL, PRIMARY KEY (listing, holder));",
    )
    .map_err(|e| e.to_string())
}

/// The questionnaire a content manager answers for a rating (ADR 0014). Every question is
/// answered; nothing is assumed.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    /// `none`, `mild` (cartoon, no injury shown), `realistic` or `graphic`
    pub violence: String,
    /// `none`, `mild` (spooky) or `intense` (horror)
    pub scary: String,
    /// rude jokes, toilet humour
    pub crude_humour: bool,
    /// players can talk to each other in it
    pub user_chat: bool,
    /// players' own builds or uploads appear in it
    pub user_content: bool,
    /// it runs scripts
    pub scripts: bool,
}

/// The rating and descriptors the answers give, raised to `at_least` when that is higher. This is
/// a first cut of the table for the owner to tune; the answers are kept, so a change here can
/// re-rate every listing.
pub fn rate(a: &Answers, at_least: Option<&str>) -> Result<(&'static str, Vec<&'static str>), String> {
    let violence = match a.violence.as_str() {
        "none" | "mild" => 0,
        "realistic" => 2,
        "graphic" => 3,
        _ => return Err("violence is none, mild, realistic or graphic".into()),
    };
    let scary = match a.scary.as_str() {
        "none" => 0,
        "mild" => 1,
        "intense" => 2,
        _ => return Err("scary is none, mild or intense".into()),
    };
    let floor = match at_least {
        None => 0,
        Some(r) => RATINGS.iter().position(|k| *k == r).ok_or("at_least is everyone, 13_plus, 16_plus or 18_plus")?,
    };
    let rank = violence.max(scary).max(usize::from(a.crude_humour)).max(floor);
    let mut descriptors = Vec::new();
    if a.violence != "none" {
        descriptors.push("violence");
    }
    if a.scary != "none" {
        descriptors.push("scary");
    }
    for (on, d) in [(a.crude_humour, "crude_humour"), (a.user_chat, "user_chat"), (a.user_content, "user_content"), (a.scripts, "scripts")] {
        if on {
            descriptors.push(d);
        }
    }
    Ok((RATINGS[rank], descriptors))
}

/// The highest rating rank `viewer` may see (never the locked one). Signed out: `everyone` only.
/// Signed in: from the birth month; without one, 13 (the youngest anyone may make an account).
pub(crate) fn ceiling(db: &Connection, viewer: Option<u64>, at: u64) -> usize {
    let Some(me) = viewer else { return 0 };
    let birth: Option<String> = db.query_row("SELECT birth_month FROM accounts WHERE id = ?1", params![me as i64], |r| r.get(0)).optional().ok().flatten().flatten();
    match birth.as_deref() {
        None => 1,
        Some(b) if crate::gate::old_enough(b, 16, at) => 2,
        Some(b) if crate::gate::old_enough(b, 13, at) => 1,
        Some(_) => 0,
    }
}

/// A listing as stored.
struct Row {
    id: i64,
    workspace: i64,
    kind: String,
    title: String,
    summary: String,
    visibility: String,
    rating: String,
    rank: usize,
    answers: String,
    at_least: Option<String>,
    descriptors: String,
    featured: bool,
    created: i64,
    updated: i64,
}

const COLUMNS: &str = "id, workspace, kind, title, summary, visibility, rating, rank, answers, at_least, descriptors, featured, created, updated";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        workspace: r.get(1)?,
        kind: r.get(2)?,
        title: r.get(3)?,
        summary: r.get(4)?,
        visibility: r.get(5)?,
        rating: r.get(6)?,
        rank: r.get::<_, i64>(7)?.clamp(0, LOCKED as i64) as usize,
        answers: r.get(8)?,
        at_least: r.get(9)?,
        descriptors: r.get(10)?,
        featured: r.get::<_, i64>(11)? != 0,
        created: r.get(12)?,
        updated: r.get(13)?,
    })
}

fn load(db: &Connection, id: i64) -> Option<Row> {
    db.query_row(&format!("SELECT {COLUMNS} FROM listings WHERE id = ?1"), params![id], row).optional().ok().flatten()
}

/// The listing a URN names, if it is one and still there.
fn by_urn(db: &Connection, urn: &str) -> Res<Row> {
    let (kind, key) = crate::urn::find(db, urn).ok_or_else(missing)?;
    if kind != "listing" {
        return Err(missing());
    }
    load(db, key.parse().map_err(|_| missing())?).ok_or_else(missing)
}

/// The workspace a URN names, if it is one.
fn workspace_by_urn(db: &Connection, urn: &str) -> Res<i64> {
    let gone = || ApiError(StatusCode::NOT_FOUND, "there's no such workspace".into());
    let (kind, key) = crate::urn::find(db, urn).ok_or_else(gone)?;
    if kind != "workspace" {
        return Err(gone());
    }
    key.parse().map_err(|_| gone())
}

/// Is `listing` shared with `account`, by name or through a crew it is in?
fn shared_with(db: &Connection, listing: i64, account: u64) -> bool {
    let me = crate::urn::user(db, account).unwrap_or_default();
    db.query_row(
        "SELECT 1 FROM listing_shares s WHERE s.listing = ?1 AND (s.holder = ?2 OR s.holder IN (
             SELECT u.urn FROM urns u JOIN crew_members c ON u.kind = 'crew' AND u.key = CAST(c.crew AS TEXT)
             WHERE c.account = ?3 AND u.tombstoned IS NULL))",
        params![listing, me, account as i64],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

/// May `viewer` (None: signed out) see `l`? Members of its workspace always; anyone else when its
/// visibility lets them, its rating is within their age, and it isn't locked.
fn visible(db: &Connection, l: &Row, viewer: Option<u64>) -> bool {
    if viewer.is_some_and(|me| may(db, me, Action::ViewInternal, l.workspace)) {
        return true;
    }
    if l.rank >= LOCKED || l.rank > ceiling(db, viewer, now()) {
        return false;
    }
    match l.visibility.as_str() {
        "public" => true,
        "private" => viewer.is_some_and(|me| shared_with(db, l.id, me)),
        _ => false,
    }
}

/// A listing as anyone who may see it sees it.
fn public_view(db: &Connection, l: &Row) -> Value {
    let descriptors: Value = serde_json::from_str(&l.descriptors).unwrap_or(json!([]));
    json!({
        "urn": crate::urn::of(db, "listing", &l.id.to_string()),
        "workspace": crate::urn::of(db, "workspace", &l.workspace.to_string()),
        "kind": l.kind,
        "title": l.title,
        "summary": l.summary,
        "visibility": l.visibility,
        "rating": l.rating,
        "descriptors": descriptors,
        "featured": l.featured,
        "locked": l.rank >= LOCKED,
        "created": l.created,
        "updated": l.updated,
    })
}

/// A listing as its workspace's members see it: also the answers, and who it is shared with.
fn member_view(db: &Connection, l: &Row) -> Res<Value> {
    let mut v = public_view(db, l);
    let answers: Value = serde_json::from_str(&l.answers).unwrap_or(Value::Null);
    let mut st = db.prepare("SELECT holder FROM listing_shares WHERE listing = ?1 ORDER BY holder").map_err(oops)?;
    let holders: Vec<String> = st.query_map(params![l.id], |r| r.get(0)).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
    let shares: Vec<Value> = holders.iter().map(|h| json!({ "holder": h, "name": holder_name(db, h) })).collect();
    if let Some(m) = v.as_object_mut() {
        m.insert("answers".into(), answers);
        m.insert("at_least".into(), json!(l.at_least));
        m.insert("shares".into(), json!(shares));
    }
    Ok(v)
}

/// The name an account or crew URN goes by, for the members' view.
fn holder_name(db: &Connection, holder: &str) -> Option<String> {
    let (kind, key) = crate::urn::find(db, holder)?;
    let id: i64 = key.parse().ok()?;
    let sql = match kind.as_str() {
        "user" => "SELECT name FROM accounts WHERE id = ?1",
        "crew" => "SELECT name FROM crews WHERE id = ?1",
        _ => return None,
    };
    db.query_row(sql, params![id], |r| r.get(0)).ok()
}

/// What releases (C3) need to know of a listing.
pub(crate) struct Listed {
    pub id: i64,
    pub workspace: i64,
    pub kind: String,
    pub rank: usize,
    pub descriptors: Vec<String>,
}

fn listed(l: &Row) -> Listed {
    Listed { id: l.id, workspace: l.workspace, kind: l.kind.clone(), rank: l.rank, descriptors: serde_json::from_str(&l.descriptors).unwrap_or_default() }
}

/// The listing a URN names, if `viewer` may see it; otherwise the same 404 as one that isn't there.
pub(crate) fn seen(db: &Connection, urn: &str, viewer: Option<u64>) -> Res<Listed> {
    let l = by_urn(db, urn)?;
    if visible(db, &l, viewer) { Ok(listed(&l)) } else { Err(missing()) }
}

/// The listing with row id `id`, if `viewer` may see it.
pub(crate) fn seen_id(db: &Connection, id: i64, viewer: Option<u64>) -> Option<Listed> {
    load(db, id).filter(|l| visible(db, l, viewer)).map(|l| listed(&l))
}

/// What a listing claims, for the review agent: kind, title, summary, rating, descriptors and
/// the questionnaire's answers it checks the content against.
pub(crate) fn claims(db: &Connection, id: i64) -> Option<Value> {
    let l = load(db, id)?;
    let descriptors: Value = serde_json::from_str(&l.descriptors).unwrap_or(json!([]));
    let answers: Value = serde_json::from_str(&l.answers).unwrap_or(Value::Null);
    Some(json!({ "kind": l.kind, "title": l.title, "summary": l.summary, "rating": l.rating, "descriptors": descriptors, "answers": answers }))
}

/// A listing's small card for `/urn/<urn>`, for a viewer who may see it.
pub(crate) fn card(db: &Connection, key: &str, viewer: Option<u64>) -> Option<Value> {
    let l = load(db, key.parse().ok()?)?;
    visible(db, &l, viewer).then(|| json!({ "title": l.title, "kind": l.kind, "rating": l.rating, "locked": l.rank >= LOCKED }))
}

fn check_title(t: &str) -> Res<String> {
    let t = t.trim();
    if !(3..=80).contains(&t.chars().count()) || t.chars().any(char::is_control) {
        return Err(bad("a listing's title is 3 to 80 characters"));
    }
    Ok(t.to_string())
}

fn check_summary(s: &str) -> Res<String> {
    let s = s.trim();
    if s.chars().count() > 1000 || s.chars().any(|c| c.is_control() && c != '\n') {
        return Err(bad("a listing's summary is at most 1000 characters"));
    }
    Ok(s.to_string())
}

fn check_in<'a>(v: &str, allowed: &[&'a str], what: &str) -> Res<&'a str> {
    allowed.iter().find(|k| **k == v).copied().ok_or_else(|| bad(format!("{what} is {}", allowed.join(", "))))
}

#[derive(Deserialize)]
pub(super) struct Browse {
    kind: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
}

/// `GET /api/listings?kind=&limit=&offset=`: the catalogue, featured first, then the newest
/// changed. Public listings and the private ones shared with you, within your age.
pub(super) async fn browse(State(d): State<Directory>, h: HeaderMap, Query(q): Query<Browse>) -> Res<Json<Value>> {
    let viewer = d.account(&h).map(|(id, _)| id);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    Ok(Json(json!({ "listings": browse_for(&db, viewer, q.kind.as_deref(), q.limit, q.offset)? })))
}

/// The listings `viewer` may see, featured first: for `/api/listings` and the vox MCP server's
/// reads (`oauth/reads.rs`).
pub(crate) fn browse_for(db: &Connection, viewer: Option<u64>, kind: Option<&str>, limit: Option<u32>, offset: Option<u32>) -> Res<Vec<Value>> {
    let kind = kind.map(|k| check_in(k, KINDS, "kind")).transpose()?;
    let limit = limit.unwrap_or(50).clamp(1, PAGE_MOST);
    let offset = offset.unwrap_or(0).min(100_000);
    let most = ceiling(db, viewer, now()).min(LOCKED - 1) as i64;
    let me_urn = viewer.and_then(|me| crate::urn::user(db, me));
    let mut st = db
        .prepare(&format!(
            "SELECT {COLUMNS} FROM listings l WHERE (?1 IS NULL OR l.kind = ?1) AND l.rank <= ?2 AND (
                 l.visibility = 'public' OR (l.visibility = 'private' AND ?3 IS NOT NULL AND EXISTS (
                     SELECT 1 FROM listing_shares s WHERE s.listing = l.id AND (s.holder = ?3 OR s.holder IN (
                         SELECT u.urn FROM urns u JOIN crew_members c ON u.kind = 'crew' AND u.key = CAST(c.crew AS TEXT)
                         WHERE c.account = ?4 AND u.tombstoned IS NULL)))))
             ORDER BY l.featured DESC, l.updated DESC, l.id DESC LIMIT ?5 OFFSET ?6"
        ))
        .map_err(oops)?;
    let rows: Vec<Row> = st
        .query_map(params![kind, most, me_urn, viewer.map(|v| v as i64), limit, offset], row)
        .map_err(oops)?
        .collect::<Result<_, _>>()
        .map_err(oops)?;
    Ok(rows.iter().map(|l| public_view(db, l)).collect())
}

/// `GET /api/listings/{urn}`: one listing, for whoever may see it (members get the answers and
/// shares too).
pub(super) async fn show(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let viewer = d.account(&h).map(|(id, _)| id);
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let l = by_urn(&db, &urn)?;
    if !visible(&db, &l, viewer) {
        return Err(missing());
    }
    if viewer.is_some_and(|me| may(&db, me, Action::ViewInternal, l.workspace)) { Ok(Json(member_view(&db, &l)?)) } else { Ok(Json(public_view(&db, &l))) }
}

/// `GET /api/workspaces/{urn}/listings`: every listing of a workspace, for its members.
pub(super) async fn of_workspace(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let ws = workspace_by_urn(&db, &urn)?;
    if !may(&db, me, Action::ViewInternal, ws) {
        return Err(ApiError(StatusCode::NOT_FOUND, "there's no such workspace".into()));
    }
    let mut st = db.prepare(&format!("SELECT {COLUMNS} FROM listings WHERE workspace = ?1 ORDER BY updated DESC, id DESC")).map_err(oops)?;
    let rows: Vec<Row> = st.query_map(params![ws], row).map_err(oops)?.collect::<Result<_, _>>().map_err(oops)?;
    let list: Vec<Value> = rows.iter().map(|l| member_view(&db, l)).collect::<Res<_>>()?;
    Ok(Json(json!({ "listings": list })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NewListing {
    kind: String,
    title: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    visibility: Option<String>,
    answers: Answers,
    #[serde(default)]
    at_least: Option<String>,
}

/// `POST /api/workspaces/{urn}/listings {kind, title, summary, visibility, answers, at_least}`: a
/// new listing, by a content manager. Internal unless asked otherwise.
pub(super) async fn create(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<NewListing>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let kind = check_in(&b.kind, KINDS, "kind")?;
    let title = check_title(&b.title)?;
    let summary = check_summary(&b.summary)?;
    let visibility = check_in(b.visibility.as_deref().unwrap_or("internal"), VISIBILITIES, "visibility")?;
    let at_least = b.at_least.as_deref().map(|r| check_in(r, RATINGS, "at_least")).transpose()?;
    let (rating, descriptors) = rate(&b.answers, at_least).map_err(bad)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let ws = workspace_by_urn(&db, &urn)?;
    if !may(&db, me, Action::ViewInternal, ws) {
        return Err(ApiError(StatusCode::NOT_FOUND, "there's no such workspace".into()));
    }
    if !may(&db, me, Action::ManageListings, ws) || !may(&db, me, Action::ManageRatings, ws) {
        return Err(forbidden("only a content manager makes listings"));
    }
    if visibility != "internal" && !may(&db, me, Action::SetVisibility, ws) {
        return Err(forbidden("only a content manager sets a listing's visibility"));
    }
    let answers = serde_json::to_string(&b.answers).map_err(oops)?;
    let descriptors = serde_json::to_string(&descriptors).map_err(oops)?;
    let rank = RATINGS.iter().position(|r| *r == rating).unwrap_or(LOCKED) as i64;
    let id = crate::site::atomically(&db, || {
        let n: i64 = db.query_row("SELECT COUNT(*) FROM listings WHERE workspace = ?1", params![ws], |r| r.get(0)).map_err(oops)?;
        if n >= MOST_EACH {
            return Err(bad(format!("a workspace has at most {MOST_EACH} listings")));
        }
        let t = now() as i64;
        db.execute(
            "INSERT INTO listings (workspace, kind, title, summary, visibility, rating, rank, answers, at_least, descriptors, featured, created, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?11)",
            params![ws, kind, title, summary, visibility, rating, rank, answers, at_least, descriptors, t],
        )
        .map_err(oops)?;
        let id = db.last_insert_rowid();
        let urn = crate::urn::of(&db, "listing", &id.to_string()).ok_or_else(|| oops(()))?;
        crate::site::audit(&db, Some(me), "listing.create", &urn, &format!("{kind} {visibility} {rating}"))?;
        Ok(id)
    })?;
    let l = load(&db, id).ok_or_else(|| oops(()))?;
    Ok(Json(member_view(&db, &l)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    title: Option<String>,
    summary: Option<String>,
    visibility: Option<String>,
    answers: Option<Answers>,
    /// raise the rating to at least this; an empty string takes the floor away
    at_least: Option<String>,
}

/// `POST /api/listings/{urn} {title?, summary?, visibility?, answers?, at_least?}`: changes a
/// listing. The title and summary need ManageListings, the visibility SetVisibility, the answers
/// and floor ManageRatings: all a content manager's.
pub(super) async fn change(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<Change>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let title = b.title.as_deref().map(check_title).transpose()?;
    let summary = b.summary.as_deref().map(check_summary).transpose()?;
    let visibility = b.visibility.as_deref().map(|v| check_in(v, VISIBILITIES, "visibility")).transpose()?;
    let floor_asked = b.at_least.as_deref().map(|r| if r.is_empty() { Ok(None) } else { check_in(r, RATINGS, "at_least").map(Some) }).transpose()?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let l = by_urn(&db, &urn)?;
    if !may(&db, me, Action::ViewInternal, l.workspace) {
        return Err(missing());
    }
    let need = |on: bool, action: Action, why: &str| if on && !may(&db, me, action, l.workspace) { Err(forbidden(why)) } else { Ok(()) };
    need(title.is_some() || summary.is_some(), Action::ManageListings, "only a content manager changes a listing")?;
    need(visibility.is_some(), Action::SetVisibility, "only a content manager sets a listing's visibility")?;
    need(b.answers.is_some() || floor_asked.is_some(), Action::ManageRatings, "only a content manager rates a listing")?;
    let mut changed = Vec::new();
    let title = title.inspect(|_| changed.push("title")).unwrap_or(l.title.clone());
    let summary = summary.inspect(|_| changed.push("summary")).unwrap_or(l.summary.clone());
    let visibility = visibility.inspect(|_| changed.push("visibility")).map(String::from).unwrap_or(l.visibility.clone());
    let answers = match &b.answers {
        Some(a) => {
            changed.push("answers");
            a.clone()
        }
        None => serde_json::from_str(&l.answers).map_err(oops)?,
    };
    let at_least = match floor_asked {
        Some(f) => {
            changed.push("at_least");
            f.map(String::from)
        }
        None => l.at_least.clone(),
    };
    let (rating, descriptors) = rate(&answers, at_least.as_deref()).map_err(bad)?;
    let rank = RATINGS.iter().position(|r| *r == rating).unwrap_or(LOCKED) as i64;
    let answers = serde_json::to_string(&answers).map_err(oops)?;
    let descriptors = serde_json::to_string(&descriptors).map_err(oops)?;
    crate::site::atomically(&db, || {
        db.execute(
            "UPDATE listings SET title = ?2, summary = ?3, visibility = ?4, rating = ?5, rank = ?6, answers = ?7, at_least = ?8, descriptors = ?9, updated = ?10 WHERE id = ?1",
            params![l.id, title, summary, visibility, rating, rank, answers, at_least, descriptors, now() as i64],
        )
        .map_err(oops)?;
        crate::site::audit(&db, Some(me), "listing.update", &urn, &format!("{} -> {visibility} {rating}", changed.join(",")))
    })?;
    let l = load(&db, l.id).ok_or_else(|| oops(()))?;
    Ok(Json(member_view(&db, &l)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Share {
    /// an account, by name
    name: Option<String>,
    /// or a crew, by URN
    crew: Option<String>,
    share: bool,
}

/// `POST /api/listings/{urn}/shares {name | crew, share}`: shares a listing with an account or a
/// crew, or stops. Shares matter while it is `private`. Needs SetVisibility.
pub(super) async fn share(State(d): State<Directory>, h: HeaderMap, Path(urn): Path<String>, Json(b): Json<Share>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let l = by_urn(&db, &urn)?;
    if !may(&db, me, Action::ViewInternal, l.workspace) {
        return Err(missing());
    }
    if !may(&db, me, Action::SetVisibility, l.workspace) {
        return Err(forbidden("only a content manager shares a listing"));
    }
    let holder = match (&b.name, &b.crew) {
        (Some(n), None) => {
            let (who, _) = crate::people::named(&db, n)?;
            crate::urn::user(&db, who).ok_or_else(|| oops(()))?
        }
        (None, Some(c)) => match crate::urn::find(&db, c) {
            Some((kind, _)) if kind == "crew" => c.clone(),
            _ => return Err(ApiError(StatusCode::NOT_FOUND, "there's no such crew".into())),
        },
        _ => return Err(bad("name an account or a crew")),
    };
    crate::site::atomically(&db, || {
        if b.share {
            let n: i64 = db.query_row("SELECT COUNT(*) FROM listing_shares WHERE listing = ?1", params![l.id], |r| r.get(0)).map_err(oops)?;
            if n >= SHARES_MOST {
                return Err(bad(format!("a listing is shared with at most {SHARES_MOST} accounts and crews")));
            }
            if db.execute("INSERT OR IGNORE INTO listing_shares (listing, holder) VALUES (?1, ?2)", params![l.id, holder]).map_err(oops)? > 0 {
                crate::site::audit(&db, Some(me), "listing.share", &urn, &holder)?;
            }
        } else if db.execute("DELETE FROM listing_shares WHERE listing = ?1 AND holder = ?2", params![l.id, holder]).map_err(oops)? > 0 {
            crate::site::audit(&db, Some(me), "listing.unshare", &urn, &holder)?;
        }
        Ok(())
    })?;
    Ok(Json(member_view(&db, &l)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Feature {
    listing: String,
    featured: bool,
}

/// `POST /api/admin/listings/feature {listing, featured}`: site curation, for site admins and
/// staff.
pub(super) async fn feature(State(d): State<Directory>, h: HeaderMap, Json(b): Json<Feature>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.site_may(&h, &["site_admin", "staff"])?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let l = by_urn(&db, &b.listing)?;
    crate::site::atomically(&db, || {
        db.execute("UPDATE listings SET featured = ?2 WHERE id = ?1", params![l.id, i64::from(b.featured)]).map_err(oops)?;
        crate::site::audit(&db, Some(me), if b.featured { "listing.feature" } else { "listing.unfeature" }, &b.listing, "")
    })?;
    Ok(Json(json!({ "listing": b.listing, "featured": b.featured })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answers(violence: &str, scary: &str, crude: bool) -> Answers {
        Answers { violence: violence.into(), scary: scary.into(), crude_humour: crude, user_chat: false, user_content: false, scripts: false }
    }

    #[test]
    fn the_answers_give_the_rating() {
        assert_eq!(rate(&answers("none", "none", false), None).unwrap().0, "everyone");
        assert_eq!(rate(&answers("mild", "none", false), None).unwrap(), ("everyone", vec!["violence"]));
        assert_eq!(rate(&answers("none", "mild", false), None).unwrap().0, "13_plus");
        assert_eq!(rate(&answers("none", "none", true), None).unwrap().0, "13_plus");
        assert_eq!(rate(&answers("realistic", "none", false), None).unwrap().0, "16_plus");
        assert_eq!(rate(&answers("none", "intense", false), None).unwrap().0, "16_plus");
        assert_eq!(rate(&answers("graphic", "none", false), None).unwrap().0, "18_plus");
    }

    #[test]
    fn a_floor_raises_and_never_lowers() {
        assert_eq!(rate(&answers("none", "none", false), Some("16_plus")).unwrap().0, "16_plus");
        assert_eq!(rate(&answers("graphic", "none", false), Some("everyone")).unwrap().0, "18_plus");
        assert!(rate(&answers("none", "none", false), Some("adults")).is_err());
        assert!(rate(&answers("lots", "none", false), None).is_err());
    }

    #[test]
    fn descriptors_follow_the_answers() {
        let a = Answers { violence: "none".into(), scary: "none".into(), crude_humour: false, user_chat: true, user_content: true, scripts: true };
        assert_eq!(rate(&a, None).unwrap(), ("everyone", vec!["user_chat", "user_content", "scripts"]));
    }
}
