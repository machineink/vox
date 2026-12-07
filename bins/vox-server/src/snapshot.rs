//! Snapshots of the world (vox-format): zones that changed since the last one (and the regions
//! they are in), as blobs in
//! the store, every few minutes and on closing; kept a week, with the edit log trimmed to match.
//! And restoring: to a snapshot, or to any moment (a snapshot plus the edits after it). And dropping a
//! removed content pack's range for good (`--drop-pack`, docs/design/content-packs.md, d).

#[allow(unused_imports)]
use super::*;
use crate::entities;
use vox_core::entity::{Component, EntityId};
use vox_format::{Zone, ZoneKey, zone_of};

/// Where snapshots are kept: plain files, or an Oxen repository (a commit per snapshot, and
/// history older than a week squashed away).
pub enum SnapStore {
    Dir(vox_format::DirStore),
    Oxen(vox_format::OxenStore),
}

impl SnapStore {
    /// The store in `dir`; with an `oxen` binary, an Oxen repository there (a folder of plain
    /// snapshots from before is taken in as its first commit).
    pub fn open(dir: &std::path::Path, oxen: Option<&std::path::Path>) -> Result<SnapStore, String> {
        match oxen {
            Some(bin) => vox_format::OxenStore::open(dir, bin).map(SnapStore::Oxen).map_err(|e| format!("snapshots: {e}")),
            None => Ok(SnapStore::Dir(vox_format::DirStore::new(dir))),
        }
    }
}

impl vox_format::BlobStore for SnapStore {
    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), vox_format::Error> {
        match self {
            SnapStore::Dir(s) => s.put(key, bytes),
            SnapStore::Oxen(s) => s.put(key, bytes),
        }
    }
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, vox_format::Error> {
        match self {
            SnapStore::Dir(s) => s.get(key),
            SnapStore::Oxen(s) => s.get(key),
        }
    }
    fn delete(&self, key: &str) -> Result<(), vox_format::Error> {
        match self {
            SnapStore::Dir(s) => s.delete(key),
            SnapStore::Oxen(s) => s.delete(key),
        }
    }
    fn list(&self, prefix: &str) -> Result<Vec<String>, vox_format::Error> {
        match self {
            SnapStore::Dir(s) => s.list(prefix),
            SnapStore::Oxen(s) => s.list(prefix),
        }
    }
    fn commit(&self, at: u64, note: &str) -> Result<(), vox_format::Error> {
        match self {
            SnapStore::Dir(s) => s.commit(at, note),
            SnapStore::Oxen(s) => s.commit(at, note),
        }
    }
    fn squash(&self, cutoff: u64) -> Result<usize, vox_format::Error> {
        match self {
            SnapStore::Dir(s) => s.squash(cutoff),
            SnapStore::Oxen(s) => s.squash(cutoff),
        }
    }
}

/// Which state to go back to.
#[derive(Clone, Debug)]
pub enum Restore {
    /// a snapshot by id, or "latest"
    Snapshot(String),
    /// the world as it was at this unix time: the snapshot before it, then the edits up to it
    At(u64),
}

impl WorldState {
    /// The hashes of the scripts the world holds, sorted as a manifest keeps them.
    fn script_hashes(&self) -> Vec<vox_format::Hash> {
        let mut out: Vec<vox_format::Hash> = self.scripts.held().into_iter().map(vox_format::Hash).collect();
        out.sort();
        out
    }

    /// The zones to write: all of them, or the ones changed since the last snapshot. Each holds
    /// its chunks and the entities whose position is in it.
    fn zones_to_write(&self, all: bool) -> Result<Vec<Zone>, String> {
        // a zone's chunk keys and its entities, gathered before the zone is encoded
        type Parts = (Vec<ChunkKey>, Vec<(EntityId, Component)>);
        let mut by_zone: HashMap<ZoneKey, Parts> = HashMap::new();
        // a planet's tile writes only its edited chunks: its generated ground is made on every open
        let planet = self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some());
        let keys = if planet { self.edited_chunks()? } else { self.world.keys() };
        for k in keys {
            let z = zone_of(k);
            if all || self.snap_changed.contains(&z) {
                by_zone.entry(z).or_default().0.push(k);
            }
        }
        for (id, (_, c)) in &self.entities.map {
            let z = entities::zone_key(c);
            if all || self.snap_changed.contains(&z) {
                by_zone.entry(z).or_default().1.push((*id, c.clone()));
            }
        }
        // a changed zone with nothing left in it: written empty, so it's dropped
        for z in &self.snap_changed {
            by_zone.entry(*z).or_default();
        }
        let palette = self.cfg.palette.len() as u16;
        Ok(by_zone
            .into_iter()
            .map(|(z, (ks, es))| {
                let mut zone = Zone::from_chunks(z, palette, ks.iter().filter_map(|k| self.world.chunk(*k).map(|c| (*k, c))));
                zone.entities = es;
                // a chunk's light goes with it when the pass lit it for the chunk as it is now (`light_of`);
                // a stale light is left out, so a read of this zone lights that chunk again
                zone.light = Some(zone.chunks.iter().filter_map(|(k, v, _)| self.light_of(*k, *v).map(|l| (*k, l.encode()))).collect());
                zone
            })
            .collect())
    }

    /// The chunks a planet's tile keeps: the rows of its `chunks` table (the edited chunks, as the
    /// last flush left them) and the chunks changed since. Its generated ground is not among them.
    /// Call it before the world is replaced: it reads the world's chunks.
    pub(super) fn edited_chunks(&self) -> Result<Vec<ChunkKey>, String> {
        let mut keys: HashSet<ChunkKey> = self.dirty.iter().copied().collect();
        let mut q = self.db.prepare("SELECT x, y, z FROM chunks").map_err(|e| e.to_string())?;
        let rows = q.query_map([], |r| Ok(ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?]))).map_err(|e| e.to_string())?;
        for row in rows {
            keys.insert(row.map_err(|e| e.to_string())?);
        }
        Ok(keys.into_iter().filter(|k| self.world.chunk(*k).is_some()).collect())
    }

    /// Take a snapshot now if anything changed (or none has been taken), then keep a week's.
    pub(super) fn snapshot(&mut self) -> Result<(), String> {
        self.last_snapshot = Instant::now();
        let Some(snaps) = &self.snaps else { return Ok(()) };
        // a script added or removed with no zone changed is a change too: the manifest names the
        // scripts the world holds, so it is compared with the last snapshot's
        let scripts_moved = self.snap_prev.as_ref().is_none_or(|p| p.scripts != self.script_hashes());
        if !self.snap_full && self.snap_changed.is_empty() && !scripts_moved {
            return Ok(());
        }
        let zones = self.zones_to_write(self.snap_full)?;
        let prev = if self.snap_full { None } else { self.snap_prev.as_ref() };
        let now = unix_now();
        let identity = self.packs.as_ref().and_then(|p| p.identity());
        // each script's source goes to the store (kept while a snapshot names it, see prune)
        let mut scripts = Vec::new();
        for name in self.scripts.held() {
            let text = self.scripts.script(&name).ok_or("a held script is missing")?;
            scripts.push(snaps.put_script(text.as_bytes()).map_err(|e| e.to_string())?);
        }
        let extra = vox_format::Extra { packs: identity, scripts };
        let m = match snaps.take_with(prev, &zones, now, self.seq, self.cfg.palette.len() as u16, &extra) {
            Ok(m) => m,
            Err(e) => {
                // a snapshot builds on the last one's region blobs; if one of those can't be
                // read, the next snapshot holds every zone instead, so snapshots don't stop
                self.snap_full = true;
                return Err(e.to_string());
            }
        };
        tracing::info!("snapshot {}: {} regions ({} zones written)", m.id, m.regions.len(), zones.len());
        let (gone, blobs) = snaps.prune(now, self.cfg.keep_snapshots).map_err(|e| e.to_string())?;
        if gone > 0 {
            tracing::warn!("dropped {gone} snapshots older than a week ({blobs} blobs)");
        }
        if let SnapStore::Oxen(o) = &snaps.store {
            let commits = o.log().map(|l| l.len()).unwrap_or(0);
            tracing::info!("oxen history: {commits} commits");
        }
        // the edit log only needs to reach back to the oldest snapshot kept
        if let Some(oldest) = snaps.list().map_err(|e| e.to_string())?.first() {
            let _ = self.db.execute("DELETE FROM edits WHERE seq <= ?1", params![oldest.seq as i64]);
            let _ = self.db.execute("DELETE FROM entity_edits WHERE seq <= ?1", params![oldest.seq as i64]);
        }
        self.snap_prev = Some(m);
        self.snap_changed.clear();
        self.snap_full = false;
        Ok(())
    }

    /// Go back: first a snapshot of how things are (so the restore can be undone), then the
    /// chosen state written over the world, then a snapshot of that. Run with the world closed.
    pub(super) fn restore(&mut self, which: &Restore) -> Result<String, String> {
        if self.snaps.is_none() {
            return Err("no snapshots for this world (--snapshots)".into());
        }
        // what we're leaving
        self.snap_full = self.snap_full || self.snap_prev.is_none();
        self.snapshot()?;
        let Some(snaps) = &self.snaps else { unreachable!() };
        let (m, until) = match which {
            Restore::Snapshot(id) if id == "latest" => (snaps.latest().map_err(|e| e.to_string())?.ok_or("no snapshots yet")?, None),
            Restore::Snapshot(id) => (snaps.get(id).map_err(|e| e.to_string())?, None),
            Restore::At(t) => (snaps.at_or_before(*t).map_err(|e| e.to_string())?.ok_or("no snapshot that early (they're kept a week)")?, Some(*t)),
        };
        // the snapshot's scripts are read before anything is changed: one that is missing stops the
        // restore, as a missing zone does
        if m.scripts.len() > crate::entities::MAX_SCRIPTS {
            return Err(format!("snapshot {}: more than {} scripts", m.id, crate::entities::MAX_SCRIPTS));
        }
        let mut scripts: std::collections::BTreeMap<[u8; 16], String> = std::collections::BTreeMap::new();
        for h in &m.scripts {
            let bytes = snaps.script(h).map_err(|e| format!("snapshot {}: {e}", m.id))?;
            let text = String::from_utf8(bytes).map_err(|_| format!("snapshot {}: script {h:?} isn't UTF-8", m.id))?;
            scripts.insert(h.0, text);
        }
        // the merged ids' count, not the base's: a snapshot holds pack ids, and `World::put_chunk`
        // refuses an id past `kinds`
        let kinds = self.world.kinds;
        let mut world = World::new(self.cfg.bounds, kinds);
        let now_packs = self.packs.as_ref().and_then(|p| p.identity());
        if m.packs != now_packs {
            tracing::warn!("snapshot {} was taken with other packs than this world requires now: cells of a pack that is not required draw as missing", m.id);
        }
        // a planet's tile is made as open makes it (its ground and places); the snapshot's chunks go
        // over that, and the snapshot holds only the edited ones
        let planet = self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some());
        if planet {
            crate::world::planet_ground(&self.cfg, &mut world)?;
        }
        // the entities are exactly those the snapshot's zones hold (each entity is in one zone).
        // A snapshot from before entities existed holds none, so the world's entities are kept.
        let has_entities = m.entities;
        if !has_entities {
            tracing::info!("snapshot {} predates entities: the world's current entities are kept", m.id);
        }
        let mut ents: std::collections::BTreeMap<EntityId, (u64, Component)> = std::collections::BTreeMap::new();
        let mut snap_keys: Vec<ChunkKey> = Vec::new();
        // each zone's light, with the version of its chunk when the zone was written (checked below)
        let mut snap_light: Vec<(ChunkKey, u32, vox_core::light::ChunkLight)> = Vec::new();
        for z in snaps.zones(&m).map_err(|e| e.to_string())? {
            let versions: HashMap<ChunkKey, u32> = z.chunks.iter().map(|(k, v, _)| (*k, *v)).collect();
            for (k, l) in z.decode_light().map_err(|e| e.to_string())? {
                if let Some(v) = versions.get(&k) {
                    snap_light.push((k, *v, l));
                }
            }
            for (k, c) in z.decode_chunks().map_err(|e| e.to_string())? {
                snap_keys.push(k);
                world.put_chunk(k, c);
            }
            if !has_entities {
                continue;
            }
            for (id, c) in z.entities {
                if ents.insert(id, (m.seq, c)).is_some() {
                    return Err(format!("entity {} is in two zones of snapshot {}", id.0, m.id));
                }
            }
        }
        // a snapshot from before quarter-metre blocks holds half-metre ones: converted as the world
        // itself was (crate::rescale)
        if crate::rescale::older(&self.db, m.taken_at) {
            let k = vox_core::rescale::FROM_HALF_METRE;
            let old: Vec<_> = world.keys().into_iter().filter_map(|key| world.chunk(key).map(|c| (key, c.clone()))).collect();
            world = World::new(self.cfg.bounds, kinds);
            for (key, c) in vox_core::rescale::chunks(old, k) {
                world.put_chunk(key, c);
            }
            for (_, c) in ents.values_mut() {
                *c = vox_core::rescale::component(c, k);
            }
            tracing::info!("snapshot {} is from before quarter-metre blocks: converted", m.id);
        }
        // then the edits after the snapshot, up to the moment: blocks, and entities
        let mut replayed = 0;
        let mut replayed_keys: Vec<ChunkKey> = Vec::new();
        if let Some(t) = until {
            let mut q = self
                .db
                .prepare("SELECT x, y, z, new FROM edits WHERE seq > ?1 AND at <= ?2 ORDER BY seq")
                .map_err(|e| e.to_string())?;
            let rows = q
                .query_map(params![m.seq as i64, t as i64], |r| Ok(([r.get::<_, i32>(0)?, r.get(1)?, r.get(2)?], r.get::<_, u16>(3)?)))
                .map_err(|e| e.to_string())?;
            for row in rows {
                let (c, b) = row.map_err(|e| e.to_string())?;
                world.set(c, b);
                replayed_keys.push(ChunkKey::of(c));
                replayed += 1;
            }
            if has_entities {
                entities::Entities::replay(&self.db, &mut ents, m.seq, t)?;
            }
        }
        // every chunk that was or is now: rewritten (or removed) on the next flush. A planet's tile
        // stores only its edited chunks, so it keeps the snapshot's and the replayed edits' (both in
        // `world`). A chunk edited before and not among them is generated ground again: its row is
        // removed, not written (a row would make it look edited). Only the kept chunks are dirty.
        // The forgotten chunks' zones are changed too, so their snapshot zone is rewritten.
        let (kept, zones, forget): (HashSet<ChunkKey>, HashSet<ChunkKey>, Vec<ChunkKey>) = if planet {
            let kept: HashSet<ChunkKey> = snap_keys.into_iter().chain(replayed_keys).collect();
            let forget: Vec<ChunkKey> = self.edited_chunks()?.into_iter().filter(|k| !kept.contains(k)).collect();
            let zones = kept.iter().chain(&forget).copied().collect();
            (kept, zones, forget)
        } else {
            let mut touched: HashSet<ChunkKey> = self.world.keys().into_iter().collect();
            touched.extend(world.keys());
            (touched.clone(), touched, Vec::new())
        };
        // States are not in snapshots: fire and weather re-derive them, so a restore clears them.
        // The chunks that held any (in the world being left) get their rows removed by the next
        // flush; the new world has none in memory.
        let stateful = self.world.state_chunks();
        self.world = world;
        // the light the zones kept is served where its chunk is still the version it was written at (a
        // replayed edit made it stale). The rest is lit by a pass, which is owed now: the absent chunks
        // of the bounds take light from it too. The pass's map replaces this one when it lands.
        self.light = Default::default();
        self.light_versions.clear();
        self.light_cols.reset();
        for (k, v, l) in snap_light {
            if self.world.chunk(k).is_some_and(|c| c.version == v) {
                self.light.insert(k, l);
                self.light_versions.insert(k, v);
            }
        }
        self.state_dirty.extend(stateful);
        self.pending_states.clear();
        // the timers are in memory only: the restored world runs them from empty, as a reopen does
        // (block-catalogue.md, section 8, "Persistence")
        self.circuit_timers = vox_core::circuit::Timers::default();
        self.button_timers.clear();
        // the far tiles were built from the old blocks: they are built again from the new ones
        self.far.clear();
        // so are the agents' nav layers
        self.agents.agents.clear_layers();
        if planet {
            // a dirty chunk that was forgotten must not be written back by the flush below
            self.dirty.clear();
        }
        self.dirty.extend(kept);
        for k in &zones {
            self.snap_changed.insert(zone_of(*k));
        }
        // and every zone an entity was in, before or after (the entities table is rewritten in
        // the same flush transaction as the chunks)
        if has_entities {
            let zones: HashSet<ZoneKey> = self.entities.map.values().chain(ents.values()).map(|(_, c)| entities::zone_key(c)).collect();
            self.snap_changed.extend(zones);
            self.entities.replace(ents);
            // the props' footprint index follows the entities it was built from
            self.props.index_all(self.entities.map.iter().map(|(id, (_, c))| (*id, c)));
        }
        // the objective and the settings come from the entities, which may now be the old ones
        self.refresh_from_entities();
        // and the table is emptied in the flush below, in the same transaction as the blocks: a
        // row whose blob didn't read at open was never in memory, and the flag clears only once the
        // flush has committed
        // the rows of chunks that went back to generated ground go now, in their own transaction
        // (the flush writes only dirty chunks)
        if !forget.is_empty() {
            let t = self.db.transaction().map_err(|e| e.to_string())?;
            for k in &forget {
                t.execute("DELETE FROM chunks WHERE x = ?1 AND y = ?2 AND z = ?3", params![k.0[0], k.0[1], k.0[2]])
                    .map_err(|e| e.to_string())?;
            }
            t.commit().map_err(|e| e.to_string())?;
        }
        // the world's scripts are the snapshot's: a script added since is removed, one removed since
        // comes back (its row is written by the flush below)
        // a snapshot without entities (older than entities in snapshots) keeps the world's entities,
        // so it keeps their scripts too
        if m.entities {
            self.scripts.replace_scripts(&scripts)?;
        }
        // the awake set is rebuilt from the restored blocks (no states survive a restore)
        self.rebuild_reactions()?;
        self.clear_state_table = true;
        self.flush()?;
        self.snapshot()?;
        let what = match (until, has_entities) {
            (Some(t), true) => format!("restored to {t} (snapshot {} and {replayed} edits after it)", m.id),
            (Some(t), false) => format!("restored to {t} (snapshot {} and {replayed} edits after it; entities kept)", m.id),
            (None, true) => format!("restored snapshot {}", m.id),
            (None, false) => format!("restored snapshot {} (entities kept)", m.id),
        };
        tracing::info!("{what}");
        Ok(what)
    }
}

impl WorldState {
    /// Make every cell in a removed pack's range air, for good. Run with the world closed, like
    /// `restore`. Refused without a snapshot store, and while the pack is still required. A snapshot
    /// is taken first, so the drop can be undone with `--restore`; the range stays reserved (marked
    /// `dropped` in the `packs` row), so an older snapshot's ids keep their meaning.
    pub(super) fn drop_pack(&mut self, id: &str) -> Result<String, String> {
        if self.snaps.is_none() {
            return Err("no snapshots for this world (--snapshots): a drop can't be undone without one".into());
        }
        let Some(entry) = self.packs.as_ref().and_then(|p| p.entries.iter().find(|e| e.id == id)) else {
            return Err(format!("this world has never held a pack `{id}`"));
        };
        match entry.state {
            packs::State::Required => return Err(format!("pack `{id}` is still required: take it out of the world's settings first")),
            packs::State::Dropped => return Ok(format!("pack `{id}` was already dropped")),
            packs::State::Removed => {}
        }
        let range = entry.offset..entry.offset + vox_core::pack::RANGE;
        // what we're leaving
        self.snap_full = self.snap_full || self.snap_prev.is_none();
        self.snapshot()?;
        let (mut cells, mut chunks) = (0usize, 0usize);
        for k in self.world.keys() {
            let o = k.origin();
            let mut hit = Vec::new();
            if let Some(c) = self.world.chunk(k).filter(|c| !c.is_empty()) {
                let n = vox_core::world::CHUNK;
                for y in 0..n {
                    for z in 0..n {
                        for x in 0..n {
                            let cell = [o[0] + x, o[1] + y, o[2] + z];
                            if range.contains(&usize::from(c.get(cell))) {
                                hit.push(cell);
                            }
                        }
                    }
                }
            }
            if hit.is_empty() {
                continue;
            }
            // through `World::set`, so the states at those cells go with the blocks
            for cell in &hit {
                self.world.set(*cell, 0);
            }
            cells += hit.len();
            chunks += 1;
            // the flush writes the chunk, and removes its `chunk_state` row if nothing is left
            self.dirty.insert(k);
            self.snap_changed.insert(zone_of(k));
        }
        if let Some(p) = &mut self.packs {
            for e in p.entries.iter_mut().filter(|e| e.id == id) {
                e.state = packs::State::Dropped;
            }
        }
        // the far tiles were built from the old blocks
        self.far.clear();
        // the flush returns early when no chunk changed; this makes it write the `packs` row
        // anyway, in the same transaction as the chunks
        self.settings_unsaved = true;
        self.flush()?;
        self.snapshot()?;
        let what = format!("dropped pack `{id}`: {cells} cells in {chunks} chunks are air now");
        tracing::info!("{what}");
        Ok(what)
    }
}

/// Restore a world (closed) from its snapshots.
pub fn restore(cfg: Config, which: Restore) -> Result<String, String> {
    let mut s = WorldState::open(cfg)?;
    s.restore(&which)
}

/// A world's snapshots, newest last: (id, taken at, what it holds, such as "2 regions, 9 zones").
/// A snapshot whose region blobs can't be read is still listed, saying so.
pub fn list_snapshots(dir: &std::path::Path, oxen: Option<&std::path::Path>) -> Result<Vec<(String, u64, String)>, String> {
    let snaps = vox_format::Snapshots::new(SnapStore::open(dir, oxen)?);
    let mut out = Vec::new();
    for m in snaps.list().map_err(|e| e.to_string())? {
        let holds = match snaps.zone_hashes(&m) {
            Ok(z) if m.format < vox_format::store::MANIFEST_FORMAT => format!("{} zones (from before regions)", z.len()),
            Ok(z) => format!("{} regions, {} zones", m.regions.len(), z.len()),
            Err(e) => format!("{} regions, unreadable: {e}", m.regions.len()),
        };
        out.push((m.id, m.taken_at, holds));
    }
    Ok(out)
}
