//! Content packs: the directory's registry of them, the gate on which worlds may require which,
//! and the routes world servers fetch them from (docs/design/content-packs.md, sections h and i).
//!
//! A pack is a zip an account uploads. The directory runs every rule of section i on it
//! (`vox_format::pack::unpack`) and refuses a bad file at once. A good one is **pending** until a
//! moderator marks it **approved** or **rejected**; approval is per hash (the BLAKE3 of the
//! pack's `pack.json`), so a changed file is a new upload and needs a new approval. A pack id
//! belongs to the account that first uploaded it, and one id and version is one hash.
//!
//! - Players (signed in): `POST /api/packs` (the raw zip, `Content-Type: application/zip`, at most
//!   `vox_format::pack::ZIP_MAX` bytes; the type and the session are checked before the body is
//!   read, and an account has one upload at a time: a second gets 429), `GET /api/packs` (yours; a moderator's list also has the
//!   packs waiting for review), `GET /api/packs/{blake3}`, `POST /api/packs/review` (moderators
//!   only, never for their own pack: there is no self-approval).
//! - Anyone: `GET /api/packs/{blake3}/files/{path}`, an approved pack's files (below).
//! - World servers and the host (with the world secret): `GET /api/world/pack/{blake3}` is the
//!   zip and `GET /api/world/pack/{blake3}/{path}` one of its unpacked files. The edge refuses
//!   `/api/world/*` from outside.
//!
//! The gate: a world's required packs arrive in its report (`game::Report::packs`) and are checked
//! by [`gate`]. A public world, which is any the directory lists, may require approved packs
//! only. A pending pack may be required only by an unlisted world its uploader owns and is the
//! only authority in. A rejected pack may stay in a world that already required it (the world then
//! shows `needs_review` on `GET /api/worlds` until its owner drops it) but no other world may
//! take it. A report that breaks the gate is not refused: the rest of it is processed as usual,
//! the stored list stays as it was, the directory logs why, and the answer carries
//! `"packs_refused": "<why>"`, so a world's presence and earnings don't stop over its list. The
//! gate runs at each report: v1 has no separate route to set a world's list. The owner sets it in
//! the world's Settings (the editor), the world server reports it, and the gate judges it there.
//! The directory also gives each world's packs (`id`, `version`, `blake3`, a
//! `vox_core::wire::PackSource`) in the travel answer and the world list, so a client can fetch
//! what it lacks before a hop; the id ranges (`PackRef`) come from the world it joins.
//!
//! A pending pack in its uploader's own unlisted world can only happen once unlisted worlds with
//! owners exist (today only atlas tiles are unlisted, and nothing gives them owners but the
//! database). The tests make that case by writing the owner row by hand.
//!
//! Where packs live. The vox.fail container's disk is wiped at every restart and only SQLite is
//! kept (Litestream to R2), so the zip of each upload is a blob in the database
//! (`pack_blobs(blake3, zip)`), written in the same transaction as the `packs` row. The unpacked
//! files are a cache under `--packs-dir` (see [`Directory::set_packs_dir`]), `<blake3>/`;
//! [`ensure_unpacked`] makes the folder again from the blob when it is missing.
//!
//! The public route `GET /api/packs/{blake3}/files/{path}` (`pack.json` included) needs no
//! session and serves the files of an **approved** pack only; any other pack answers 404, as an
//! unknown one does. The name is the hash, so the answer is `immutable` and cached for a year.
//! This is the URL clients fetch packs from. The `p/<blake3>` keys the Worker reads from R2 at
//! `/dl/p/...` are not populated: nothing syncs to them yet, and this module has no R2 client.
//! Moderators are made by the operators (`--pack-moderator <name>`,
//! [`Directory::add_pack_moderator`]).

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::Mutex,
};

use axum::{
    Json,
    extract::{Path, Request, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use vox_core::wire::{MAX_PACKS, PackSource};

use crate::{ApiError, Directory, Res, bad, json_only, now};

/// Packs an account may have waiting for review at once, so uploads can't fill the disk.
pub const MAX_PENDING: i64 = 20;

fn no(code: StatusCode, s: impl Into<String>) -> ApiError {
    ApiError(code, s.into())
}

fn oops<E>(_: E) -> ApiError {
    no(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again")
}

fn missing() -> ApiError {
    no(StatusCode::NOT_FOUND, "there's no such pack")
}

/// A pack's name: the 64 lower-case hex digits of the BLAKE3 of its `pack.json`.
fn hash_ok(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// One pack a world requires, as the directory tells it: the wire's range-less form (the world
/// server works out the id range, `offset` and `count` of `vox_core::wire::PackRef`, itself).
pub type PackReq = PackSource;

/// Accounts with an upload under way, by the packs folder they upload to (one directory's own).
/// One at a time each, so a person can't queue many 16 MiB bodies behind `packs_busy`.
static UPLOADING: Mutex<Option<HashSet<(PathBuf, u64)>>> = Mutex::new(None);

/// Holds an account's upload slot until dropped.
struct Slot(PathBuf, u64);

impl Slot {
    fn take(dir: &std::path::Path, account: u64) -> Res<Slot> {
        let mut busy = UPLOADING.lock().unwrap_or_else(|e| e.into_inner());
        if !busy.get_or_insert_with(HashSet::new).insert((dir.to_path_buf(), account)) {
            return Err(no(StatusCode::TOO_MANY_REQUESTS, "you're uploading a pack already: wait for it to finish"));
        }
        Ok(Slot(dir.to_path_buf(), account))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(busy) = UPLOADING.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            busy.remove(&(std::mem::take(&mut self.0), self.1));
        }
    }
}

#[derive(Deserialize)]
struct Meta {
    id: String,
    version: String,
}

impl Directory {
    /// Where packs are kept (`vox-directory --packs-dir`). Set once, before serving; until then
    /// the pack routes answer 503.
    pub fn set_packs_dir(&self, dir: PathBuf) {
        let _ = self.0.packs_dir.set(dir);
    }

    fn packs_dir(&self) -> Res<PathBuf> {
        self.0.packs_dir.get().cloned().ok_or_else(|| no(StatusCode::SERVICE_UNAVAILABLE, "packs aren't taken here"))
    }

    /// Make `name` a pack moderator (from the operators).
    pub fn add_pack_moderator(&self, name: &str) -> Result<String, String> {
        let db = self.0.db.lock().unwrap_or_else(|e| e.into_inner());
        let (id, name) = crate::people::named(&db, name).map_err(|e| e.1)?;
        db.execute("INSERT OR IGNORE INTO pack_moderators (account) VALUES (?1)", params![id as i64]).map_err(|e| e.to_string())?;
        Ok(format!("{name} reviews packs"))
    }
}

pub(crate) fn is_moderator(db: &Connection, account: u64) -> Res<bool> {
    let found = db.query_row("SELECT 1 FROM pack_moderators WHERE account = ?1", params![account as i64], |_| Ok(())).optional().map_err(oops)?;
    Ok(found.is_some())
}

/// A pack's row as the API shows it.
fn row_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "blake3": r.get::<_, String>(0)?,
        "id": r.get::<_, String>(1)?,
        "version": r.get::<_, String>(2)?,
        "state": r.get::<_, String>(3)?,
        "size": r.get::<_, i64>(4)?,
        "created": r.get::<_, i64>(5)?,
        "owner": r.get::<_, String>(6)?,
    }))
}

const COLUMNS: &str = "p.blake3, p.id, p.version, p.state, p.size, p.created, a.name";

/// One thing a pack adds to how players look, as the directory keeps it (`pack_look`).
struct LookRow {
    kind: &'static str,
    item: String,
    slot: String,
    label: String,
}

/// The wardrobe items, characters and emotes the unpacked pack in `dir` carries, from its three
/// look files (the pack has passed `check_dir`, which has already read and checked them).
fn look_rows(dir: &std::path::Path) -> Result<Vec<LookRow>, String> {
    use vox_dist::pack::{CHARACTERS_JSON, EMOTES_JSON, PackManifest, WARDROBE_JSON};
    let bytes = std::fs::read(dir.join("pack.json")).map_err(|e| e.to_string())?;
    let (m, _) = PackManifest::parse(&bytes).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    // a pack with look parts is a collection the launcher offers; its season is for display only
    if m.has_look_parts() {
        rows.push(LookRow { kind: "collection", item: "-".into(), slot: m.season.clone().unwrap_or_default(), label: m.name.clone() });
    }
    // a pack with look parts only is marked, so that no world can require it (ADR 0022, 3)
    if !m.has_world_parts() {
        rows.push(LookRow { kind: "lookonly", item: "-".into(), slot: String::new(), label: String::new() });
    }
    let has = |p: &str| m.files.iter().any(|f| f.path == p);
    if has(WARDROBE_JSON) {
        let b = std::fs::read(dir.join(WARDROBE_JSON)).map_err(|e| e.to_string())?;
        for i in vox_dist::look::parse_wardrobe(&b).map_err(|e| e.to_string())? {
            rows.push(LookRow { kind: "wardrobe", item: i.id, slot: i.slot, label: i.label });
        }
    }
    if has(CHARACTERS_JSON) {
        let b = std::fs::read(dir.join(CHARACTERS_JSON)).map_err(|e| e.to_string())?;
        for c in vox_dist::look::parse_characters(&b).map_err(|e| e.to_string())? {
            rows.push(LookRow { kind: "character", item: c.id, slot: String::new(), label: c.label });
        }
    }
    if has(EMOTES_JSON) {
        let b = std::fs::read(dir.join(EMOTES_JSON)).map_err(|e| e.to_string())?;
        for e in vox_dist::look::parse_emotes(&b).map_err(|e| e.to_string())? {
            rows.push(LookRow { kind: "emote", item: e.id, slot: String::new(), label: e.label });
        }
    }
    Ok(rows)
}

/// `GET /api/collections`: the approved packs with look parts, for the launcher's Collections
/// page. Public: approved packs are public (their files are served to anyone). Newest first.
pub(crate) async fn collections(State(d): State<Directory>) -> Res<Json<Value>> {
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = db
        .prepare(
            "SELECT p.blake3, p.id, p.version, p.size, p.created, c.label, c.slot,
                    (SELECT COUNT(*) FROM pack_look l WHERE l.blake3 = p.blake3 AND l.kind = 'wardrobe'),
                    (SELECT COUNT(*) FROM pack_look l WHERE l.blake3 = p.blake3 AND l.kind = 'character'),
                    (SELECT COUNT(*) FROM pack_look l WHERE l.blake3 = p.blake3 AND l.kind = 'emote'),
                    EXISTS (SELECT 1 FROM pack_look l WHERE l.blake3 = p.blake3 AND l.kind = 'lookonly')
             FROM packs p JOIN pack_look c ON c.blake3 = p.blake3 AND c.kind = 'collection'
             WHERE p.state = 'approved' ORDER BY p.created DESC, p.blake3 LIMIT 200",
        )
        .map_err(oops)?;
    let rows = st
        .query_map([], |r| {
            Ok(json!({
                "blake3": r.get::<_, String>(0)?, "id": r.get::<_, String>(1)?, "version": r.get::<_, String>(2)?,
                "size": r.get::<_, i64>(3)?, "created": r.get::<_, i64>(4)?, "name": r.get::<_, String>(5)?,
                "season": r.get::<_, String>(6)?,
                "items": r.get::<_, i64>(7)?, "characters": r.get::<_, i64>(8)?, "emotes": r.get::<_, i64>(9)?,
                "look_only": r.get::<_, i64>(10)? != 0,
            }))
        })
        .map_err(oops)?;
    Ok(Json(json!({ "collections": rows.flatten().collect::<Vec<_>>() })))
}

/// What an account may wear from a pack: the slot of `item` (`wardrobe`), or a non-empty string
/// for a `character`, if the pack `pack` with exactly this hash is approved and holds it. A
/// sideloaded pack that claims the same ids has another hash and gets nothing here (ADR 0022,
/// decision 5).
pub(crate) fn look_slot(db: &Connection, pack: &str, item: &str, hash: &str, kind: &str) -> Option<String> {
    if !hash_ok(hash) {
        return None;
    }
    db.query_row(
        "SELECT l.slot FROM pack_look l JOIN packs p ON p.blake3 = l.blake3
         WHERE l.blake3 = ?1 AND p.id = ?2 AND l.kind = ?3 AND l.item = ?4 AND p.state = 'approved'",
        params![hash, pack, kind, item],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .map(|s| if s.is_empty() { "character".to_string() } else { s })
}

/// A pack was rejected: take its items off every account that wears them, and put back the
/// default character for anyone who is one of its characters.
fn strip_rejected(db: &Connection, hash: &str) -> rusqlite::Result<()> {
    let mark = format!("@{hash}");
    let mut st = db.prepare("SELECT account, model, wear FROM characters WHERE wear LIKE ?1 OR model LIKE ?1")?;
    let rows: Vec<(i64, String, String)> =
        st.query_map(params![format!("%{mark}%")], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.flatten().collect();
    for (account, model, wear) in rows {
        let wear: Vec<String> = serde_json::from_str(&wear).unwrap_or_default();
        let kept: Vec<&String> = wear.iter().filter(|w| !w.ends_with(&mark)).collect();
        let model = if model.ends_with(&mark) { "models/blue.glb".to_string() } else { model };
        db.execute(
            "UPDATE characters SET model = ?1, wear = ?2 WHERE account = ?3",
            params![model, serde_json::to_string(&kept).unwrap_or_default(), account],
        )?;
    }
    Ok(())
}

/// Remove what an upload left on disk (a refused pack's folder).
fn discard(dir: &std::path::Path, hash: &str) {
    let _ = std::fs::remove_dir_all(dir.join(hash));
}

/// Put an unpacked pack in the registry as pending, or say it already is (the same account sent
/// it again), with its zip in `pack_blobs` in the same transaction. Refuses a pack id someone
/// else holds, a version already taken, and a long queue.
fn register(d: &Directory, me: u64, hash: &str, meta: &Meta, zip: &[u8], look: &[LookRow]) -> Res<Value> {
    let mut db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let tx = db.transaction().map_err(oops)?;
    let known: Option<i64> = tx.query_row("SELECT owner FROM packs WHERE blake3 = ?1", params![hash], |r| r.get(0)).optional().map_err(oops)?;
    if let Some(owner) = known {
        if owner as u64 != me {
            return Err(no(StatusCode::CONFLICT, "that pack is registered already"));
        }
    } else {
        let waiting: i64 = tx
            .query_row("SELECT COUNT(*) FROM packs WHERE owner = ?1 AND state = 'pending'", params![me as i64], |r| r.get(0))
            .map_err(oops)?;
        if waiting >= MAX_PENDING {
            return Err(bad(format!("you have {MAX_PENDING} packs waiting for review: wait for some to be reviewed")));
        }
        let held: Option<i64> =
            tx.query_row("SELECT owner FROM packs WHERE id = ?1 AND owner != ?2 LIMIT 1", params![meta.id, me as i64], |r| r.get(0)).optional().map_err(oops)?;
        if held.is_some() {
            return Err(no(StatusCode::CONFLICT, format!("the pack id {} is someone else's", meta.id)));
        }
        let same: Option<i64> = tx
            .query_row("SELECT 1 FROM packs WHERE id = ?1 AND version = ?2", params![meta.id, meta.version], |r| r.get(0))
            .optional()
            .map_err(oops)?;
        if same.is_some() {
            return Err(no(StatusCode::CONFLICT, format!("{} version {} exists already: give the changed pack a new version", meta.id, meta.version)));
        }
        tx.execute(
            "INSERT INTO packs (blake3, id, version, owner, state, size, created) VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?6)",
            params![hash, meta.id, meta.version, me as i64, zip.len() as i64, now() as i64],
        )
        .map_err(oops)?;
        crate::urn::of(&tx, "pack", hash).ok_or_else(|| oops(()))?;
        for r in look {
            tx.execute(
                "INSERT OR IGNORE INTO pack_look (blake3, kind, item, slot, label) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![hash, r.kind, r.item, r.slot, r.label],
            )
            .map_err(oops)?;
        }
    }
    // also for a pack sent again: the same hash unpacks to the same files, so the blob that is there stays
    tx.execute("INSERT OR IGNORE INTO pack_blobs (blake3, zip) VALUES (?1, ?2)", params![hash, zip]).map_err(oops)?;
    let out = tx
        .query_row(&format!("SELECT {COLUMNS} FROM packs p JOIN accounts a ON a.id = p.owner WHERE p.blake3 = ?1"), params![hash], row_json)
        .map_err(oops)?;
    tx.commit().map_err(oops)?;
    Ok(out)
}

/// Upload a pack: the body is the zip. Checked and unpacked at once; it then waits for a moderator.
/// The type and the session come first and the body after, so a caller who isn't signed in
/// makes the server read nothing.
pub(crate) async fn upload(State(d): State<Directory>, req: Request) -> Res<Json<Value>> {
    let h = req.headers().clone();
    // not JSON, but as safe: a page on another site can't send this type without asking first
    let zip = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/zip"));
    if !zip {
        return Err(no(StatusCode::UNSUPPORTED_MEDIA_TYPE, "send the zip as application/zip"));
    }
    let (me, _) = d.who(&h)?;
    crate::email::require(&d, me)?;
    let dir = d.packs_dir()?;
    let _slot = Slot::take(&dir, me)?;
    let body = axum::body::to_bytes(req.into_body(), vox_format::pack::ZIP_MAX)
        .await
        .map_err(|_| no(StatusCode::PAYLOAD_TOO_LARGE, format!("a pack zip is at most {} bytes, and it must arrive whole", vox_format::pack::ZIP_MAX)))?;
    // `unpack` wants its folder to itself
    let _one_at_a_time = d.0.packs_busy.lock().await;
    let (hash, path) = {
        let (dir, body) = (dir.clone(), body.clone());
        tokio::task::spawn_blocking(move || vox_format::pack::unpack(&body, &dir))
            .await
            .map_err(oops)?
            .map_err(|e| bad(format!("that pack is refused: {e}")))?
    };
    let meta: Meta = std::fs::read(path.join("pack.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(|| no(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong: try again"))?;
    let look = look_rows(&path).map_err(|e| bad(format!("that pack is refused: {e}")))?;
    let done = register(&d, me, &hash, &meta, &body, &look);
    if done.is_err() {
        let known = {
            let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
            db.query_row("SELECT 1 FROM packs WHERE blake3 = ?1", params![hash], |_| Ok(())).optional().ok().flatten().is_some()
        };
        if !known {
            discard(&dir, &hash);
        }
    }
    done.map(Json)
}

/// Your packs; for a moderator, also the ones waiting for review.
pub(crate) async fn mine(State(d): State<Directory>, h: HeaderMap) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let list = |sql: String, who: Option<i64>| -> Res<Vec<Value>> {
        let mut st = db.prepare(&sql).map_err(oops)?;
        let rows = match who {
            Some(w) => st.query_map(params![w], row_json),
            None => st.query_map([], row_json),
        }
        .map_err(oops)?;
        Ok(rows.flatten().collect())
    };
    let mut out = json!({
        "packs": list(
            format!("SELECT {COLUMNS} FROM packs p JOIN accounts a ON a.id = p.owner WHERE p.owner = ?1 ORDER BY p.created DESC, p.blake3"),
            Some(me as i64),
        )?,
    });
    if is_moderator(&db, me)? {
        out["review"] = json!(list(
            format!("SELECT {COLUMNS} FROM packs p JOIN accounts a ON a.id = p.owner WHERE p.state = 'pending' ORDER BY p.created, p.blake3"),
            None,
        )?);
    }
    Ok(Json(out))
}

/// One pack: its uploader and moderators see it in any state, everyone else only once approved.
pub(crate) async fn show(State(d): State<Directory>, h: HeaderMap, Path(hash): Path<String>) -> Res<Json<Value>> {
    let (me, _) = d.who(&h)?;
    if !hash_ok(&hash) {
        return Err(missing());
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    let (owner, state): (i64, String) =
        db.query_row("SELECT owner, state FROM packs WHERE blake3 = ?1", params![hash], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(oops)?.ok_or_else(missing)?;
    if owner as u64 != me && state != "approved" && !is_moderator(&db, me)? {
        return Err(missing());
    }
    let out = db
        .query_row(&format!("SELECT {COLUMNS} FROM packs p JOIN accounts a ON a.id = p.owner WHERE p.blake3 = ?1"), params![hash], row_json)
        .map_err(oops)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
pub(crate) struct Review {
    blake3: String,
    /// `approved` or `rejected`
    state: String,
}

/// A moderator's decision on a pack. Not on their own pack.
pub(crate) async fn review(State(d): State<Directory>, h: HeaderMap, Json(r): Json<Review>) -> Res<Json<Value>> {
    json_only(&h)?;
    let (me, _) = d.who(&h)?;
    if !matches!(r.state.as_str(), "approved" | "rejected") {
        return Err(bad("a review is approved or rejected"));
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    if !is_moderator(&db, me)? {
        return Err(no(StatusCode::FORBIDDEN, "only moderators review packs"));
    }
    if !hash_ok(&r.blake3) {
        return Err(missing());
    }
    let owner: i64 = db.query_row("SELECT owner FROM packs WHERE blake3 = ?1", params![r.blake3], |r| r.get(0)).optional().map_err(oops)?.ok_or_else(missing)?;
    if owner as u64 == me {
        return Err(no(StatusCode::FORBIDDEN, "you can't review your own pack"));
    }
    db.execute("UPDATE packs SET state = ?1, reviewer = ?2, reviewed = ?3 WHERE blake3 = ?4", params![r.state, me as i64, now() as i64, r.blake3]).map_err(oops)?;
    if r.state == "rejected" {
        strip_rejected(&db, &r.blake3).map_err(oops)?;
    }
    let out = db
        .query_row(&format!("SELECT {COLUMNS} FROM packs p JOIN accounts a ON a.id = p.owner WHERE p.blake3 = ?1"), params![r.blake3], row_json)
        .map_err(oops)?;
    Ok(Json(out))
}

// ---- the gate

/// May `world` require `reqs`? See the module's docs for the rules. Malformed lists are 400,
/// packs the world may not have are 403.
pub(crate) fn gate(d: &Directory, db: &Connection, world: &str, reqs: &[PackReq]) -> Res<()> {
    if reqs.len() > MAX_PACKS {
        return Err(bad(format!("a world requires at most {MAX_PACKS} packs")));
    }
    let mut ids = HashSet::new();
    let mut hashes = HashSet::new();
    if !reqs.iter().all(|q| ids.insert(q.id.as_str()) && hashes.insert(q.blake3.as_str())) {
        return Err(bad("a pack is listed twice"));
    }
    // the wire's own rules for what a client will take (`PackSource::valid`, as `sane_sources`
    // applies them), so the directory never passes on a list a client would refuse
    if let Some(q) = reqs.iter().find(|q| !q.valid()) {
        return Err(bad(format!("{} isn't a pack reference: check its id, version and hash", q.id)));
    }
    let listed = d.0.worlds.iter().any(|w| w.id == world);
    for q in reqs {
        let row: Option<(String, String, i64, String)> = db
            .query_row("SELECT id, version, owner, state FROM packs WHERE blake3 = ?1", params![q.blake3], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()
            .map_err(oops)?;
        let Some((id, version, owner, state)) = row else {
            return Err(bad(format!("the directory has no pack {} with that hash", q.id)));
        };
        if id != q.id || version != q.version {
            return Err(bad(format!("{} version {} isn't the pack with that hash", q.id, q.version)));
        }
        let look_only: bool = db
            .query_row("SELECT 1 FROM pack_look WHERE blake3 = ?1 AND kind = 'lookonly'", params![q.blake3], |_| Ok(()))
            .optional()
            .map_err(oops)?
            .is_some();
        if look_only {
            return Err(bad(format!("{} only changes how things look, so a world can't require it", q.id)));
        }
        let allowed = match state.as_str() {
            "approved" => true,
            // only the uploader's own private world: unlisted, they own it and nobody else edits it
            "pending" => {
                !listed && crate::editors::owner_of(db, world)? == Some(owner as u64) && crate::editors::editor_ids(db, world)?.is_empty()
            }
            // a world that has it already keeps it (marked "needs review"); no other takes it
            _ => db
                .query_row("SELECT 1 FROM world_packs WHERE world = ?1 AND blake3 = ?2", params![world, q.blake3], |_| Ok(()))
                .optional()
                .map_err(oops)?
                .is_some(),
        };
        if !allowed {
            let why = if state == "pending" {
                "isn't approved yet: only its uploader's own private world may require it"
            } else {
                "isn't approved"
            };
            return Err(no(StatusCode::FORBIDDEN, format!("pack {} {why}", q.id)));
        }
    }
    Ok(())
}

/// A world's report names the packs it requires: check them, and keep the list.
pub(crate) fn set_required(d: &Directory, db: &Connection, world: &str, reqs: &[PackReq]) -> Res<()> {
    gate(d, db, world, reqs)?;
    db.execute("DELETE FROM world_packs WHERE world = ?1", params![world]).map_err(oops)?;
    for q in reqs {
        db.execute("INSERT INTO world_packs (world, blake3) VALUES (?1, ?2)", params![world, q.blake3]).map_err(oops)?;
    }
    Ok(())
}

/// The packs `world` requires, as of its last report, and whether any has been rejected since.
pub(crate) fn required_of(db: &Connection, world: &str) -> Res<(Vec<PackReq>, bool)> {
    let mut st = db
        .prepare("SELECT p.id, p.version, p.blake3, p.state FROM world_packs w JOIN packs p ON p.blake3 = w.blake3 WHERE w.world = ?1 ORDER BY p.id")
        .map_err(oops)?;
    let rows = st
        .query_map(params![world], |r| Ok((PackReq { id: r.get(0)?, version: r.get(1)?, blake3: r.get(2)? }, r.get::<_, String>(3)?)))
        .map_err(oops)?;
    let mut list = Vec::new();
    let mut review = false;
    for (q, state) in rows.flatten() {
        review |= state == "rejected";
        list.push(q);
    }
    Ok((list, review))
}

// ---- what world servers and the host fetch

/// Is `hash` a registered pack? Any state: a world that has it needs its files.
fn registered(d: &Directory, hash: &str) -> Res<()> {
    if !hash_ok(hash) {
        return Err(missing());
    }
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    db.query_row("SELECT 1 FROM packs WHERE blake3 = ?1", params![hash], |_| Ok(())).optional().map_err(oops)?.ok_or_else(missing)
}

fn bytes_of(content_type: &'static str, bytes: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, content_type)], bytes).into_response()
}

/// The pack's zip, as uploaded, from the database.
fn blob_of(d: &Directory, hash: &str) -> Res<Vec<u8>> {
    let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
    db.query_row("SELECT zip FROM pack_blobs WHERE blake3 = ?1", params![hash], |r| r.get(0)).optional().map_err(oops)?.ok_or_else(missing)
}

/// The pack's unpacked folder, made again from its blob when it is missing (a restart wipes the
/// container's disk). `unpack` runs every check of section i once more and gives the same hash.
/// One at a time with uploads, which share `unpack`'s folder. `hash` must be a registered pack's.
pub(crate) async fn ensure_unpacked(d: &Directory, hash: &str) -> Res<PathBuf> {
    let dir = d.packs_dir()?;
    let folder = dir.join(hash);
    let ready = |f: &std::path::Path| std::fs::symlink_metadata(f.join("pack.json")).is_ok_and(|m| m.file_type().is_file());
    if ready(&folder) {
        return Ok(folder);
    }
    let _one_at_a_time = d.0.packs_busy.lock().await;
    // another request may have made it while this one waited
    if ready(&folder) {
        return Ok(folder);
    }
    let zip = blob_of(d, hash)?;
    let (got, path) = tokio::task::spawn_blocking(move || vox_format::pack::unpack(&zip, &dir))
        .await
        .map_err(oops)?
        .map_err(|e| {
            tracing::warn!("vox-directory: pack {hash} can't be unpacked from its blob: {e}");
            oops(e)
        })?;
    if got != hash {
        tracing::info!("vox-directory: pack {hash}'s blob unpacks to {got}");
        return Err(oops(()));
    }
    Ok(path)
}

/// The file `path` (`pack.json`, `blocks/tiles/stone.png`, …) of an unpacked pack, if it is one a
/// pack may hold: plain names only, never `..`, as the pack rules allow nothing else.
fn file_in(folder: PathBuf, path: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = path.split('/').collect();
    let plain = |s: &&str| !s.is_empty() && *s != "." && *s != ".." && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
    if parts.len() > 3 || !parts.iter().all(plain) {
        return None;
    }
    Some(parts.iter().fold(folder, |p, s| p.join(s)))
}

/// Read `file` if it is a regular file: not a link, not a folder.
async fn read_regular(file: PathBuf) -> Res<Vec<u8>> {
    tokio::task::spawn_blocking(move || {
        let regular = std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_file());
        if regular { std::fs::read(file).ok() } else { None }
    })
    .await
    .map_err(oops)?
    .ok_or_else(missing)
}

/// The pack's zip.
pub(crate) async fn world_zip(State(d): State<Directory>, h: HeaderMap, Path(hash): Path<String>) -> Res<Response> {
    d.from_world(&h)?;
    registered(&d, &hash)?;
    let bytes = blob_of(&d, &hash)?;
    Ok(bytes_of("application/zip", bytes))
}

/// One of a pack's unpacked files (`pack.json`, `blocks/tiles/stone.png`, …).
pub(crate) async fn world_file(State(d): State<Directory>, h: HeaderMap, Path((hash, path)): Path<(String, String)>) -> Res<Response> {
    d.from_world(&h)?;
    registered(&d, &hash)?;
    let file = file_in(ensure_unpacked(&d, &hash).await?, &path).ok_or_else(missing)?;
    Ok(bytes_of("application/octet-stream", read_regular(file).await?))
}

// ---- what everyone fetches

/// What a file's name says it is. Anything a pack may hold that isn't listed is bytes.
fn type_of(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("png") => "image/png",
        Some("wav") => "audio/wav",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

/// One file of an approved pack, for anyone: no session. A pack that is pending, rejected or
/// unknown is the same 404. The name is the hash, so the file never changes.
pub(crate) async fn public_file(State(d): State<Directory>, Path((hash, path)): Path<(String, String)>) -> Res<Response> {
    if !hash_ok(&hash) {
        return Err(missing());
    }
    let approved = {
        let db = d.0.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT 1 FROM packs WHERE blake3 = ?1 AND state = 'approved'", params![hash], |_| Ok(())).optional().map_err(oops)?.is_some()
    };
    if !approved {
        return Err(missing());
    }
    let file = file_in(ensure_unpacked(&d, &hash).await?, &path).ok_or_else(missing)?;
    let bytes = read_regular(file).await?;
    Ok((
        [
            (header::CONTENT_TYPE, type_of(&path)),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response())
}
