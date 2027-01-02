//! The world's entities (doorways, spawn, an objective, settings) as the server keeps them:
//! in memory by id, with the ones changed since the last write, and an edit log of who
//! changed what. They are written in the same SQLite transaction as the blocks (see
//! `WorldState::flush`), and only forgotten once that transaction has committed.
//!
//! Rows hold postcard data (`vox_core::wire`), the same encoding the wire and the zones use.
//! Loading checks every row again, so a bad row is skipped rather than trusted.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::{Connection, Transaction, params};
use vox_core::{
    ChunkKey, wire,
    entity::{Component, Dest, EntityId, Portal},
    wire::EntityChange,
};

/// The entities of one world, with what is not yet written.
pub(crate) struct Entities {
    pub map: BTreeMap<EntityId, (u64, Component)>,
    /// the id the next new entity gets
    next: u32,
    /// ids changed (or removed) since the last write
    dirty: BTreeSet<EntityId>,
    /// edits since the last write
    log: Vec<EntityEdit>,
    /// set by `seed`, and cleared once the write that records it has committed
    seeded_now: bool,
}

/// One change to an entity: who made it, when, and what it was before and after (None where
/// there was nothing: a new entity has no old, a removed one no new).
pub(crate) struct EntityEdit {
    pub seq: u64,
    pub at: u64,
    pub player: String,
    /// the editor's directory account (None for guests and for the directory's own changes)
    pub account: Option<u64>,
    pub entity: EntityId,
    pub old: Option<Component>,
    pub new: Option<Component>,
}

pub(crate) fn create_tables(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS entities(id INTEGER PRIMARY KEY, zone_x INTEGER NOT NULL, zone_z INTEGER NOT NULL,
             name TEXT NOT NULL, version INTEGER NOT NULL, seq INTEGER NOT NULL, data BLOB NOT NULL);
         CREATE TABLE IF NOT EXISTS entity_edits(seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, player TEXT NOT NULL,
             account INTEGER, entity INTEGER NOT NULL, old BLOB, new BLOB);
         CREATE TABLE IF NOT EXISTS scripts(hash BLOB PRIMARY KEY, source BLOB NOT NULL);
         CREATE TABLE IF NOT EXISTS trigger_state(key TEXT PRIMARY KEY, data TEXT NOT NULL, last_error TEXT, off TEXT);",
    )
    .map_err(|e| e.to_string())?;
    ensure_account_column(db, "entity_edits")
}

/// Adds the `account` column to an edit log written before it existed (`CREATE TABLE IF NOT
/// EXISTS` leaves such a table alone). Old rows keep NULL: no account was recorded for them.
/// The table name comes only from this file's callers, and the statement is picked from a fixed
/// list, so nothing is built from input.
pub(crate) fn ensure_account_column(db: &Connection, table: &str) -> Result<(), String> {
    let alter = match table {
        "edits" => "ALTER TABLE edits ADD COLUMN account INTEGER",
        "entity_edits" => "ALTER TABLE entity_edits ADD COLUMN account INTEGER",
        other => return Err(format!("no edit log named {other}")),
    };
    let has: i64 = db
        .query_row("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = 'account'", params![table], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if has == 0 {
        db.execute_batch(alter).map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Entities {
    pub(crate) fn new() -> Entities {
        Entities { map: BTreeMap::new(), next: 1, dirty: BTreeSet::new(), log: Vec::new(), seeded_now: false }
    }

    /// Reads every entity row. A row that doesn't decode or doesn't validate is skipped and
    /// named on stderr.
    pub(crate) fn load(db: &Connection) -> Result<Entities, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut out = Entities::new();
        let mut q = db.prepare("SELECT id, seq, data FROM entities ORDER BY id").map_err(e)?;
        let rows = q
            .query_map([], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, i64>(1)?, r.get::<_, Vec<u8>>(2)?)))
            .map_err(e)?;
        // the highest id in the table, skipped rows included, so a skipped id is never reused
        let mut highest = 0u32;
        for row in rows {
            let (id, seq, data) = row.map_err(e)?;
            highest = highest.max(id);
            match wire::decode::<Component>(&data) {
                Ok(c) => match c.validate() {
                    Ok(()) => {
                        out.map.insert(EntityId(id), (u64::try_from(seq).unwrap_or(0), c));
                    }
                    Err(why) => tracing::info!("entity {id} isn't valid, skipped: {why}"),
                },
                Err(why) => tracing::warn!("entity {id} can't be read, skipped: {why}"),
            }
        }
        out.next = highest.saturating_add(1);
        Ok(out)
    }

    /// Adds the components of a new world (or of a world that has never had entities): ids in
    /// order, all waiting to be written with the `entities_seeded` mark, no log. The caller
    /// decides whether a world is due this (see `WorldState::open`).
    pub(crate) fn seed(&mut self, components: Vec<Component>) {
        for c in components {
            let id = EntityId(self.next);
            self.next = self.next.saturating_add(1);
            self.map.insert(id, (0, c));
            self.dirty.insert(id);
        }
        self.seeded_now = true;
    }

    /// Places `c` as entity `id`, or as a new entity when `id` is None. Returns its id, or None
    /// when a new id is needed and the counter is at u32::MAX: ids are never reused (a stored
    /// entity may hold one), so the last id is never handed out and the caller refuses the
    /// new entity instead.
    pub(crate) fn put(
        &mut self,
        seq: u64,
        at: u64,
        player: String,
        account: Option<u64>,
        id: Option<EntityId>,
        c: Component,
    ) -> Option<EntityId> {
        let id = match id {
            Some(id) => {
                self.next = self.next.max(id.0.saturating_add(1));
                id
            }
            None => {
                let id = EntityId(self.next);
                self.next = self.next.checked_add(1)?;
                id
            }
        };
        let old = self.map.insert(id, (seq, c.clone())).map(|(_, old)| old);
        self.log.push(EntityEdit { seq, at, player, account, entity: id, old, new: Some(c) });
        self.dirty.insert(id);
        Some(id)
    }

    /// Removes entity `id`, returning what it was (None if there was no such entity).
    pub(crate) fn remove(
        &mut self,
        seq: u64,
        at: u64,
        player: String,
        account: Option<u64>,
        id: EntityId,
    ) -> Option<Component> {
        let (_, old) = self.map.remove(&id)?;
        self.log.push(EntityEdit { seq, at, player, account, entity: id, old: Some(old.clone()), new: None });
        self.dirty.insert(id);
        Some(old)
    }

    /// Drops the entities a level or a place made (its doorways, objectives, spawn, waypoints and
    /// people, and the props and triggers nobody has owned since), keeping the settings and what
    /// editors and builders made: a planet tile whose places changed takes its places' entities
    /// again (`world::open`). Returns how many went. They are deleted by the next write.
    pub(crate) fn drop_authored(&mut self) -> usize {
        let authored = |c: &Component| match c {
            Component::Portal(p) => p.key.is_none(),
            Component::Prop(p) => p.owner.is_none(),
            Component::Trigger(t) => t.owner.is_none(),
            Component::Objective(_) | Component::Spawn(_) | Component::Agent(_) | Component::Waypoint(_) => true,
            Component::Settings(_) | Component::Node(_) | Component::BiomePaint(_) => false,
        };
        let ids: Vec<EntityId> = self.map.iter().filter(|(_, (_, c))| authored(c)).map(|(id, _)| *id).collect();
        for id in &ids {
            self.map.remove(id);
            self.dirty.insert(*id);
        }
        ids.len()
    }

    /// The edit sequence number of the last change to entity `id`.
    pub(crate) fn seq_of(&self, id: EntityId) -> Option<u64> {
        self.map.get(&id).map(|(seq, _)| *seq)
    }

    /// How many entities lie in `zone` (the rules' cap is per zone).
    pub(crate) fn zone_count(&self, zone: vox_format::ZoneKey) -> usize {
        self.map.values().filter(|(_, c)| zone_key(c) == zone).count()
    }

    /// The portals that carry a directory key, for the directory's list (`wanted`, one
    /// component per key): the entity holding each wanted key (the first, if there are two),
    /// and the entities to remove (a key nobody wants, or a repeat of one).
    pub(crate) fn keyed_portals(&self, wanted: &BTreeMap<i64, Component>) -> (BTreeMap<i64, EntityId>, Vec<EntityId>) {
        let mut have = BTreeMap::new();
        let mut stale = Vec::new();
        for (&id, (_, c)) in &self.map {
            let Component::Portal(Portal { key: Some(k), .. }) = c else { continue };
            if wanted.contains_key(k) && !have.contains_key(k) {
                have.insert(*k, id);
            } else {
                stale.push(id);
            }
        }
        (have, stale)
    }

    /// Every entity as a change carrying its last edit number, nearest `from` first: the
    /// settings, then the rest by zone (the zone of `from` first) and distance.
    pub(crate) fn all_from(&self, from: [f32; 3]) -> Vec<EntityChange> {
        let (hx, hz) = zone_at(from);
        let mut keyed: Vec<((u64, f32), EntityChange)> = self
            .map
            .iter()
            .map(|(&id, (seq, c))| {
                let rank = match position(c) {
                    None => (0, 0.0),
                    Some(p) => {
                        let (zx, zz) = zone_of(c);
                        let zones = (zx as i64 - hx as i64).unsigned_abs() + (zz as i64 - hz as i64).unsigned_abs();
                        (zones + 1, (0..3).map(|i| (p[i] - from[i]).powi(2)).sum::<f32>())
                    }
                };
                (rank, EntityChange { seq: *seq, entity: id, component: Some(c.clone()) })
            })
            .collect();
        keyed.sort_by(|((za, da), _), ((zb, db), _)| za.cmp(zb).then(da.total_cmp(db)));
        keyed.into_iter().map(|(_, c)| c).collect()
    }

    /// Makes `ents` the whole set (a restore): entities not in it are removed and the rest are
    /// written in the next flush. Ids keep counting up past the highest, so none is reused.
    /// The `entities_seeded` mark is left alone.
    pub(crate) fn replace(&mut self, ents: BTreeMap<EntityId, (u64, Component)>) {
        self.dirty.extend(self.map.keys().copied());
        self.dirty.extend(ents.keys().copied());
        self.next = self.next.max(ents.keys().next_back().map_or(1, |id| id.0.saturating_add(1)));
        self.map = ents;
    }

    /// Applies the entity edits after `after` and at or before `until` (the log, in edit order)
    /// to `base`: the entities as a snapshot holds them. A logged value that doesn't validate
    /// is an error, since the restore could not then be trusted.
    pub(crate) fn replay(db: &Connection, base: &mut BTreeMap<EntityId, (u64, Component)>, after: u64, until: u64) -> Result<usize, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut q = db.prepare("SELECT seq, entity, new FROM entity_edits WHERE seq > ?1 AND at <= ?2 ORDER BY seq").map_err(e)?;
        let rows = q
            .query_map(params![after as i64, until as i64], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, u32>(1)?, r.get::<_, Option<Vec<u8>>>(2)?))
            })
            .map_err(e)?;
        let mut applied = 0;
        for row in rows {
            let (seq, id, new) = row.map_err(e)?;
            let seq = u64::try_from(seq).map_err(|_| format!("entity edit {seq}: a bad edit number"))?;
            let id = EntityId(id);
            match new {
                None => {
                    base.remove(&id);
                }
                Some(bytes) => {
                    let c: Component = wire::decode(&bytes).map_err(|why| format!("entity edit {seq}: {why}"))?;
                    c.validate().map_err(|why| format!("entity edit {seq}: {why}"))?;
                    base.insert(id, (seq, c));
                }
            }
            applied += 1;
        }
        Ok(applied)
    }

    /// Whether anything is waiting to be written.
    pub(crate) fn changed(&self) -> bool {
        !self.dirty.is_empty() || !self.log.is_empty() || self.seeded_now
    }

    /// Writes the changed entities (or deletes the removed ones), the edit log and, after a
    /// seed, the `entities_seeded` mark, inside the caller's transaction. The mark and the seed
    /// commit together, so a world is never seeded twice. Nothing is forgotten here: call
    /// `written` after the commit.
    pub(crate) fn write(&self, tx: &Transaction) -> Result<(), String> {
        let e = |e: rusqlite::Error| e.to_string();
        if self.seeded_now {
            tx.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('entities_seeded', '1')", []).map_err(e)?;
        }
        for &id in &self.dirty {
            match self.map.get(&id) {
                Some((seq, c)) => {
                    let (zone_x, zone_z) = zone_of(c);
                    tx.execute(
                        "INSERT OR REPLACE INTO entities(id, zone_x, zone_z, name, version, seq, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![id.0, zone_x, zone_z, c.name(), c.version(), *seq as i64, wire::encode(c)],
                    )
                    .map_err(e)?;
                }
                None => {
                    tx.execute("DELETE FROM entities WHERE id = ?1", params![id.0]).map_err(e)?;
                }
            }
        }
        for g in &self.log {
            tx.execute(
                "INSERT OR REPLACE INTO entity_edits(seq, at, player, account, entity, old, new) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    g.seq as i64,
                    g.at as i64,
                    g.player,
                    g.account.map(|a| a as i64),
                    g.entity.0,
                    g.old.as_ref().map(wire::encode),
                    g.new.as_ref().map(wire::encode)
                ],
            )
            .map_err(e)?;
        }
        Ok(())
    }

    /// Forgets what was written. Call only after the transaction committed, so a failed write
    /// keeps it for the next one.
    pub(crate) fn written(&mut self) {
        self.dirty.clear();
        self.log.clear();
        self.seeded_now = false;
    }
}

/// Most trigger state rows a world keeps (scripting.md, Persistence).
pub(crate) const MAX_STATES: usize = 2_048;
/// Most bytes of a trigger's state data (JSON), as scripting.md, Persistence.
pub(crate) const MAX_STATE_DATA: usize = 4 * 1024;
/// Most characters of a trigger's last error; a longer one is cut to this.
pub(crate) const MAX_LAST_ERROR: usize = 200;
/// Most scripts a world holds (scripting.md, Script blobs).
pub(crate) const MAX_SCRIPTS: usize = 64;

/// A trigger's saved state: its data as JSON, its last error, and why it is off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TriggerState {
    pub data: String,
    pub last_error: Option<String>,
    pub off: Option<String>,
}

/// The world's scripts (by name, the hash of their source) and the trigger states (by key), with
/// what is not yet written. Like `Entities`: loaded with every row checked, written in the flush's
/// transaction, and forgotten only after the commit.
pub(crate) struct ScriptStore {
    scripts: BTreeMap<[u8; 16], String>,
    /// scripts added since the last write
    scripts_dirty: BTreeSet<[u8; 16]>,
    /// scripts removed since the last write (a restore replaces the set); written as deletes
    scripts_gone: BTreeSet<[u8; 16]>,
    states: BTreeMap<String, TriggerState>,
    /// keys changed or removed since the last write; a key not in `states` is deleted
    states_dirty: BTreeSet<String>,
}

// the scripts run nowhere yet (scripting.md, B10): until a bead calls these, only the tests do
#[allow(dead_code)]
impl ScriptStore {
    pub(crate) fn new() -> ScriptStore {
        ScriptStore {
            scripts: BTreeMap::new(),
            scripts_dirty: BTreeSet::new(),
            scripts_gone: BTreeSet::new(),
            states: BTreeMap::new(),
            states_dirty: BTreeSet::new(),
        }
    }

    /// Reads the scripts and the trigger states. A row that doesn't check is named on stderr and
    /// left out; it stays in the table.
    pub(crate) fn load(db: &Connection) -> Result<ScriptStore, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut out = ScriptStore::new();
        let mut q = db.prepare("SELECT hash, source FROM scripts").map_err(e)?;
        let rows = q.query_map([], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))).map_err(e)?;
        for row in rows {
            // a row that doesn't read (a hand-edited database) is skipped, as state rows are
            let (hash, source) = match row {
                Ok(r) => r,
                Err(why) => {
                    tracing::info!("a script row doesn't read ({why}): skipped");
                    continue;
                }
            };
            // the name is the hash of the source, so a source that doesn't match it is not the script
            // the name was given to
            let Ok(name) = <[u8; 16]>::try_from(hash.as_slice()) else {
                tracing::warn!("a script's name is not 16 bytes: skipped");
                continue;
            };
            if out.scripts.len() >= MAX_SCRIPTS {
                tracing::info!("the world has more than {MAX_SCRIPTS} scripts: the rest are left out");
                break;
            }
            if let Err(why) = vox_format::script::check(&source) {
                tracing::info!("a script isn't valid ({why}): skipped");
                continue;
            }
            if vox_format::script::hash(&source).0 != name {
                tracing::info!("a script's source doesn't match its name: skipped");
                continue;
            }
            match String::from_utf8(source) {
                Ok(text) => {
                    out.scripts.insert(name, text);
                }
                Err(_) => tracing::info!("a script isn't UTF-8: skipped"),
            }
        }
        let mut q = db.prepare("SELECT key, data, last_error, off FROM trigger_state").map_err(e)?;
        let rows = q
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?))
            })
            .map_err(e)?;
        for row in rows {
            let (key, data, last_error, off) = match row {
                Ok(r) => r,
                Err(why) => {
                    tracing::warn!("a trigger state can't be read ({why}): skipped");
                    continue;
                }
            };
            if let Err(why) = check_state(&data, last_error.as_deref(), off.as_deref()) {
                tracing::info!("trigger state {key} isn't valid ({why}): skipped");
                continue;
            }
            if out.states.len() >= MAX_STATES {
                tracing::info!("the world has more than {MAX_STATES} trigger states: the rest are left out");
                break;
            }
            out.states.insert(key, TriggerState { data, last_error, off });
        }
        Ok(out)
    }

    /// Checks a script and stores it under its name, which it returns. A script already held is
    /// not stored twice. Refused when the source doesn't check or the world has `MAX_SCRIPTS`.
    pub(crate) fn add_script(&mut self, source: &[u8]) -> Result<[u8; 16], String> {
        vox_format::script::check(source).map_err(|e| e.to_string())?;
        let name = vox_format::script::hash(source).0;
        if self.scripts.contains_key(&name) {
            return Ok(name);
        }
        if self.scripts.len() >= MAX_SCRIPTS {
            return Err(format!("the world holds {MAX_SCRIPTS} scripts already"));
        }
        // `check` has accepted it, so it is UTF-8
        let text = std::str::from_utf8(source).map_err(|e| e.to_string())?.to_owned();
        self.scripts.insert(name, text);
        self.scripts_dirty.insert(name);
        Ok(name)
    }

    /// The source of script `name`, if the world holds it.
    pub(crate) fn script(&self, name: &[u8; 16]) -> Option<&str> {
        self.scripts.get(name).map(String::as_str)
    }

    /// The names of the scripts the world holds, in order.
    pub(crate) fn held(&self) -> Vec<[u8; 16]> {
        self.scripts.keys().copied().collect()
    }

    /// Makes the world's scripts exactly `set` (a restore's scripts). A script not in `set` is
    /// removed, and its row goes at the next write; one in `set` is added if it is not held.
    /// Refused, and nothing changes, when `set` has more than `MAX_SCRIPTS` or a source doesn't check.
    pub(crate) fn replace_scripts(&mut self, set: &BTreeMap<[u8; 16], String>) -> Result<(), String> {
        if set.len() > MAX_SCRIPTS {
            return Err(format!("{} scripts, more than the {MAX_SCRIPTS} a world holds", set.len()));
        }
        for (name, text) in set {
            vox_format::script::check(text.as_bytes()).map_err(|e| e.to_string())?;
            if vox_format::script::hash(text.as_bytes()).0 != *name {
                return Err("a script's source doesn't match its name".into());
            }
        }
        let gone: Vec<[u8; 16]> = self.scripts.keys().filter(|n| !set.contains_key(*n)).copied().collect();
        for name in gone {
            self.scripts.remove(&name);
            self.scripts_dirty.remove(&name);
            self.scripts_gone.insert(name);
        }
        for (name, text) in set {
            if !self.scripts.contains_key(name) {
                self.scripts.insert(*name, text.clone());
                self.scripts_dirty.insert(*name);
                self.scripts_gone.remove(name);
            }
        }
        Ok(())
    }

    /// Saves a trigger's state under `key`. Refused when the data or the reason it is off is over
    /// its cap, or when the row would be one past `MAX_STATES`; a last error over `MAX_LAST_ERROR`
    /// characters is cut to that length. A caller counts a refusal and logs the count (once a
    /// minute), so this does not log: a full store would otherwise log on every call.
    pub(crate) fn set_state(&mut self, key: &str, data: &str, last_error: Option<&str>, off: Option<&str>) -> Result<(), String> {
        let last_error = last_error.map(|s| s.chars().take(MAX_LAST_ERROR).collect::<String>());
        check_state(data, last_error.as_deref(), off)?;
        if !self.states.contains_key(key) && self.states.len() >= MAX_STATES {
            return Err(format!("the world keeps at most {MAX_STATES} trigger states"));
        }
        self.states.insert(key.to_owned(), TriggerState { data: data.to_owned(), last_error, off: off.map(str::to_owned) });
        self.states_dirty.insert(key.to_owned());
        Ok(())
    }

    /// The saved state under `key`, if any.
    pub(crate) fn state(&self, key: &str) -> Option<&TriggerState> {
        self.states.get(key)
    }

    /// Drops the state saved under `key`; its row goes at the next write.
    pub(crate) fn remove_state(&mut self, key: &str) {
        if self.states.remove(key).is_some() {
            self.states_dirty.insert(key.to_owned());
        }
    }

    /// Drops the state of every entity trigger (`e<id>`) whose entity is gone or is no longer a
    /// trigger, and of every pack prop row (`p<pack>/<name>/<prop>`) of a pack in `required` whose
    /// prop is gone or is no longer a prop. A row of a pack not in `required` is left alone: a pack
    /// the world no longer requires keeps its state for when it is required again.
    pub(crate) fn prune(&mut self, ents: &Entities, required: &[String]) {
        let orphans: Vec<String> = self
            .states
            .keys()
            .filter(|key| match key.strip_prefix('e') {
                Some(n) => !matches!(n.parse::<u32>().ok().and_then(|id| ents.map.get(&EntityId(id))), Some((_, Component::Trigger(_)))),
                None => match pack_prop_row(key) {
                    Some((pack, prop)) => required.iter().any(|r| r == pack) && !matches!(ents.map.get(&EntityId(prop)), Some((_, Component::Prop(_)))),
                    None => false,
                },
            })
            .cloned()
            .collect();
        for key in orphans {
            self.states.remove(&key);
            self.states_dirty.insert(key);
        }
    }

    /// Whether anything is waiting to be written.
    pub(crate) fn changed(&self) -> bool {
        !self.scripts_dirty.is_empty() || !self.scripts_gone.is_empty() || !self.states_dirty.is_empty()
    }

    /// Writes the new scripts and the changed trigger states (deleting the removed ones), inside
    /// the caller's transaction. Nothing is forgotten here: call `written` after the commit.
    pub(crate) fn write(&self, tx: &Transaction) -> Result<(), String> {
        let e = |e: rusqlite::Error| e.to_string();
        for name in &self.scripts_dirty {
            if let Some(text) = self.scripts.get(name) {
                tx.execute("INSERT OR REPLACE INTO scripts(hash, source) VALUES (?1, ?2)", params![&name[..], text.as_bytes()]).map_err(e)?;
            }
        }
        for name in &self.scripts_gone {
            tx.execute("DELETE FROM scripts WHERE hash = ?1", params![&name[..]]).map_err(e)?;
        }
        for key in &self.states_dirty {
            match self.states.get(key) {
                Some(s) => {
                    tx.execute(
                        "INSERT OR REPLACE INTO trigger_state(key, data, last_error, off) VALUES (?1, ?2, ?3, ?4)",
                        params![key, s.data, s.last_error, s.off],
                    )
                    .map_err(e)?;
                }
                None => {
                    tx.execute("DELETE FROM trigger_state WHERE key = ?1", params![key]).map_err(e)?;
                }
            }
        }
        Ok(())
    }

    /// Forgets what was written. Call only after the transaction committed.
    pub(crate) fn written(&mut self) {
        self.scripts_dirty.clear();
        self.scripts_gone.clear();
        self.states_dirty.clear();
    }
}

/// The pack and prop of a pack prop's row `p<pack>/<name>/<prop>`. A pack id has no '/' and a
/// trigger name has none either (`PackTriggers::parse`), so the row splits in one place; a pack's
/// own row `p<pack>/<name>` has no second '/' and gives none.
fn pack_prop_row(key: &str) -> Option<(&str, u32)> {
    let (head, prop) = key.strip_prefix('p')?.rsplit_once('/')?;
    let (pack, _name) = head.split_once('/')?;
    Some((pack, prop.parse().ok()?))
}

/// Whether a trigger state fits its caps. Used on load (a row over a cap is left out) and on save.
fn check_state(data: &str, last_error: Option<&str>, off: Option<&str>) -> Result<(), String> {
    if data.len() > MAX_STATE_DATA {
        return Err(format!("{} bytes of state data, more than the {MAX_STATE_DATA} allowed", data.len()));
    }
    if last_error.is_some_and(|s| s.chars().count() > MAX_LAST_ERROR) {
        return Err(format!("a last error over {MAX_LAST_ERROR} characters"));
    }
    if off.is_some_and(|s| s.chars().count() > vox_core::trigger::MAX_OFF) {
        return Err(format!("an off reason over {} characters", vox_core::trigger::MAX_OFF));
    }
    Ok(())
}

/// Where an entity is, in blocks (feet). A settings entity has no place.
pub(crate) fn position(c: &Component) -> Option<[f32; 3]> {
    match c {
        Component::Portal(p) => Some(p.at),
        Component::Spawn(s) => Some(s.at),
        Component::Objective(o) => Some(o.at),
        Component::Prop(p) => Some(p.at.map(|c| c as f32 / vox_core::entity::PROP_UNITS_PER_BLOCK as f32)),
        Component::Node(n) => Some(n.at.map(|c| c as f32)),
        // a trigger has a place only when it watches a box: the box's min corner
        Component::Trigger(t) => match &t.watch {
            vox_core::trigger::Watch::Box { min, .. } => Some(min.map(|c| c as f32)),
            _ => None,
        },
        Component::Agent(a) => Some(a.home),
        Component::Waypoint(w) => Some(w.at),
        // a painted biome is kept in the zone of its middle
        Component::BiomePaint(b) => {
            let m = b.middle();
            Some([m[0], 0.0, m[1]])
        }
        Component::Settings(_) => None,
    }
}

/// The zone an entity lies in, by its position (a settings entity has none: zone 0, 0).
pub(crate) fn zone_of(c: &Component) -> (i32, i32) {
    position(c).map_or((0, 0), zone_at)
}

/// The zone an entity is written in in a snapshot (see `zone_of`).
pub(crate) fn zone_key(c: &Component) -> vox_format::ZoneKey {
    let (x, z) = zone_of(c);
    vox_format::ZoneKey { x, z }
}

/// The zone holding a position in blocks: the cell it is in, then the chunk and zone holding that cell.
fn zone_at(at: [f32; 3]) -> (i32, i32) {
    let cell = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let zone = vox_format::zone_of(ChunkKey::of(cell));
    (zone.x, zone.z)
}

/// Where a keyed portal leads, as the directory's rules row says it: the world it leads to (`to`),
/// and for travel the url there (`url`, None: no travel) and where one arrives (`arrive`). Kept
/// beside the entity, since a player portal's destination is a world or a pair, which carry no
/// url of their own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Route {
    pub to: Option<String>,
    pub url: Option<String>,
    pub arrive: [f32; 3],
}

/// A doorway the directory lists for a world (in the level format, with the directory's `key`):
/// the key, the portal entity holding it, and its route. Its destination is the paired portal
/// (`pair`) when there is one, else the world (`to`); a row with neither is dropped. None when
/// there is no key or the doorway is not a valid one. The level format's own reading is used, so
/// a doorway is judged as a level's is. A dropped one is named on stderr with its key and why.
pub(crate) fn from_directory(v: &serde_json::Value) -> Option<(i64, Component, Route)> {
    let Some(key) = v.get("key").and_then(|k| k.as_i64()) else {
        tracing::warn!("a directory portal has no key, dropped: {v}");
        return None;
    };
    let text = serde_json::json!({ "world": { "portals": [v] } }).to_string();
    let portal = match vox_core::level::entities(&text) {
        Ok(list) => list.into_iter().find_map(|c| match c {
            Component::Portal(p) => Some(p),
            _ => None,
        }),
        Err(why) => {
            tracing::warn!("directory portal {key} dropped: {why}");
            return None;
        }
    };
    let Some(portal) = portal else {
        tracing::warn!("directory portal {key} dropped: it needs a position, a level and an arrival");
        return None;
    };
    let to = match (v.get("pair").and_then(|p| p.as_i64()), v.get("to").and_then(|t| t.as_str())) {
        (Some(pair), _) => Dest::Pair { key: pair },
        (None, Some(world)) => Dest::World { world: world.to_string() },
        (None, None) => {
            tracing::warn!("directory portal {key} dropped: it leads nowhere (no world or pair)");
            return None;
        }
    };
    let route = Route {
        to: v.get("to").and_then(|t| t.as_str()).map(String::from),
        url: v.get("url").and_then(|u| u.as_str()).map(String::from),
        arrive: portal.travel().map_or([0.0; 3], |(_, arrive)| arrive),
    };
    Some((key, Component::Portal(Portal { key: Some(key), to, ..portal }), route))
}

/// Changes split into `Entities` messages: at most `wire::ENTITIES_PER_MESSAGE` to a message,
/// and none that would encode over `wire::MAX_MESSAGE`. A change's encoded size adds up exactly
/// inside a message; the header room covers the tag and the count.
pub(crate) fn batches(changes: Vec<EntityChange>) -> Vec<Vec<EntityChange>> {
    const HEADER: usize = 8;
    let mut out = Vec::new();
    let mut cur: Vec<EntityChange> = Vec::new();
    let mut bytes = 0usize;
    for c in changes {
        let n = wire::encode(&c).len();
        if !cur.is_empty() && (cur.len() >= wire::ENTITIES_PER_MESSAGE || bytes + n + HEADER > wire::MAX_MESSAGE) {
            out.push(std::mem::take(&mut cur));
            bytes = 0;
        }
        bytes += n;
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::entity::{Axis, Dest, Portal, Settings, Spawn};

    fn portal(name: &str, at: [f32; 3]) -> Component {
        Component::Portal(Portal {
            name: name.into(),
            at,
            axis: Axis::Z,
            size: [4.0, 6.0],
            yaw: 0.0,
            level: "void".into(),
            to: Dest::Here { arrive: [0.0, 0.0, 0.0] },
            key: None,
        })
    }

    #[test]
    fn entities_persist() {
        let mut db = Connection::open_in_memory().unwrap();
        // the meta table is the world's (WorldState::open makes it); the seed mark goes there
        db.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        create_tables(&db).unwrap();

        let mut e = Entities::new();
        e.seed(vec![
            Component::Settings(Settings { json: r#"{"sky":"earth"}"#.into() }),
            Component::Spawn(Spawn { at: [0.5, 1.0, 0.5], yaw: 0.0 }),
            portal("yard", [0.0, 0.0, -6.0]),
        ]);
        assert!(e.changed());
        // a new portal (id 4) in a zone further out, and the spawn (id 2) removed
        let new = e.put(5, 100, "Ann".into(), Some(7), None, portal("sea", [300.0, 2.0, 40.0])).unwrap();
        assert_eq!(new, EntityId(4));
        assert!(e.remove(6, 101, "Ann".into(), None, EntityId(2)).is_some());
        assert_eq!(e.seq_of(new), Some(5));

        let t = db.transaction().unwrap();
        e.write(&t).unwrap();
        t.commit().unwrap();
        e.written();
        assert!(!e.changed());

        // a bad row is skipped on load: wrong bytes, and a spawn with a non-finite position
        let bad_spawn = wire::encode(&Component::Spawn(Spawn { at: [f32::NAN, 0.0, 0.0], yaw: 0.0 }));
        db.execute(
            "INSERT INTO entities(id, zone_x, zone_z, name, version, seq, data) VALUES (77, 0, 0, 'vox::Portal', 1, 0, x'ff00')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO entities(id, zone_x, zone_z, name, version, seq, data) VALUES (78, 0, 0, 'vox::Spawn', 1, 0, ?1)",
            [bad_spawn],
        )
        .unwrap();

        let back = Entities::load(&db).unwrap();
        assert_eq!(back.map, e.map);
        assert_eq!(back.map.len(), 3);
        assert!(!back.map.contains_key(&EntityId(77)));
        // the skipped rows 77 and 78 count: the next new id is past them, never one of them
        assert_eq!(back.next, 79);

        // the log has the new portal (no old) and the removed spawn (no new)
        let count = |sql: &str| -> i64 { db.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM entity_edits"), 2);
        assert_eq!(count("SELECT count(*) FROM entity_edits WHERE entity = 4 AND old IS NULL AND new IS NOT NULL"), 1);
        assert_eq!(count("SELECT count(*) FROM entity_edits WHERE entity = 2 AND old IS NOT NULL AND new IS NULL"), 1);
        // the zone of the far portal: x 300 is block 300, chunk 9, zone 0; z 40 is chunk 1, zone 0
        assert_eq!(count("SELECT zone_x FROM entities WHERE id = 4"), 0);
        // and a portal at x 600 lands in zone 1
        assert_eq!(zone_of(&portal("far", [600.0, 0.0, 0.0])), (1, 0));
        // the signed-in editor's account is kept with the edit; the removal had none
        assert_eq!(count("SELECT account FROM entity_edits WHERE seq = 5"), 7);
        assert_eq!(count("SELECT count(*) FROM entity_edits WHERE seq = 6 AND account IS NULL"), 1);
    }

    #[test]
    fn edit_logs_gain_the_account_column() {
        let db = Connection::open_in_memory().unwrap();
        // logs as they were before accounts were recorded, with one old row each
        db.execute_batch(
            "CREATE TABLE edits(seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, player TEXT NOT NULL,
                 x INTEGER NOT NULL, y INTEGER NOT NULL, z INTEGER NOT NULL, old INTEGER NOT NULL, new INTEGER NOT NULL);
             INSERT INTO edits VALUES (1, 0, 'Ann', 0, 0, 0, 0, 1);
             CREATE TABLE entity_edits(seq INTEGER PRIMARY KEY, at INTEGER NOT NULL, player TEXT NOT NULL,
                 entity INTEGER NOT NULL, old BLOB, new BLOB);
             INSERT INTO entity_edits VALUES (1, 0, 'Ann', 4, NULL, NULL);",
        )
        .unwrap();
        ensure_account_column(&db, "edits").unwrap();
        create_tables(&db).unwrap();
        // a second open changes nothing
        create_tables(&db).unwrap();
        ensure_account_column(&db, "edits").unwrap();
        let old_block: Option<i64> = db.query_row("SELECT account FROM edits WHERE seq = 1", [], |r| r.get(0)).unwrap();
        let old_entity: Option<i64> = db.query_row("SELECT account FROM entity_edits WHERE seq = 1", [], |r| r.get(0)).unwrap();
        assert_eq!((old_block, old_entity), (None, None));
        assert!(ensure_account_column(&db, "nope").is_err());
    }

    #[test]
    fn ids_are_not_reused_past_the_last() {
        let mut e = Entities::new();
        e.next = u32::MAX;
        assert_eq!(e.put(1, 0, "Ann".into(), None, None, portal("last", [0.0, 0.0, 0.0])), None);
        assert!(e.map.is_empty() && e.log.is_empty() && !e.changed());
        // an explicit id still lands, and the counter stays put (no wrap, no reuse)
        assert_eq!(e.put(2, 0, "Ann".into(), None, Some(EntityId(9)), portal("here", [0.0, 0.0, 0.0])), Some(EntityId(9)));
        assert_eq!(e.put(3, 0, "Ann".into(), None, None, portal("again", [0.0, 0.0, 0.0])), None);
    }

    #[test]
    fn persist_replace_scripts_writes_and_deletes_rows() {
        let mut db = Connection::open_in_memory().unwrap();
        create_tables(&db).unwrap();
        let (a, b) = (b"-- a\n".as_slice(), b"-- b\n".as_slice());
        let (na, nb) = (vox_format::script::hash(a).0, vox_format::script::hash(b).0);
        let mut s = ScriptStore::new();
        s.add_script(a).unwrap();
        let set = |items: &[(&[u8; 16], &[u8])]| -> BTreeMap<[u8; 16], String> {
            items.iter().map(|(n, src)| (**n, String::from_utf8(src.to_vec()).unwrap())).collect()
        };
        // a set with `b` only: `a` goes (never written, so it leaves no row), `b` comes
        s.replace_scripts(&set(&[(&nb, b)])).unwrap();
        assert_eq!(s.held(), vec![nb]);
        assert!(s.script(&na).is_none());
        let t = db.transaction().unwrap();
        s.write(&t).unwrap();
        t.commit().unwrap();
        s.written();
        assert!(!s.changed());
        // a set with `a` again: `a` is written, `b` is deleted
        s.replace_scripts(&set(&[(&na, a)])).unwrap();
        assert!(s.changed());
        let t = db.transaction().unwrap();
        s.write(&t).unwrap();
        t.commit().unwrap();
        s.written();
        let rows: Vec<Vec<u8>> = db.prepare("SELECT hash FROM scripts").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(rows, vec![na.to_vec()]);
        // a set that doesn't check changes nothing
        assert!(s.replace_scripts(&set(&[(&nb, a)])).is_err(), "a name that is not the source's hash was taken");
        assert_eq!(s.held(), vec![na]);
        let over: BTreeMap<[u8; 16], String> = (0..=MAX_SCRIPTS)
            .map(|i| {
                let text = format!("-- {i}\n");
                (vox_format::script::hash(text.as_bytes()).0, text)
            })
            .collect();
        assert!(s.replace_scripts(&over).is_err());
        assert_eq!(s.held(), vec![na]);
    }
}
