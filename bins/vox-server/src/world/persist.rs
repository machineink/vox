//! Saving: place marks, the periodic save and the flush to SQLite (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// Writes the entities waiting (the places' agents put at open among them), the places' agent
    /// marks (`agents::places::mark`), the level's hash (`level_hash`), the water a tile took from its
    /// planet (`look_water`, `with_planet_water`) and the edit number in one transaction, so a place's agents
    /// and its mark are saved together or not at all. Only the entities and the number are written
    /// here; the rest of the state follows at the next flush. Nothing is forgotten until the commit.
    pub(super) fn write_place_marks(&mut self, marks: &[String], level_hash: Option<&str>, look_water: Option<&str>) -> Result<(), String> {
        let e = |e: rusqlite::Error| e.to_string();
        let t = self.db.transaction().map_err(e)?;
        self.entities.write(&t)?;
        if let Some(h) = level_hash {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('level_hash', ?1)", [h]).map_err(e)?;
        }
        if let Some(w) = look_water {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('look_water', ?1)", [w]).map_err(e)?;
        }
        for m in marks {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, '1')", [m.as_str()]).map_err(e)?;
        }
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('seq', ?1)", [self.seq.to_string()]).map_err(e)?;
        t.commit().map_err(e)?;
        self.entities.written();
        Ok(())
    }

    pub(crate) fn save(&mut self) {
        if let Err(e) = self.flush() {
            tracing::warn!("couldn't save the world: {e}");
        }
        if self.last_snapshot.elapsed() >= self.cfg.snapshot_every
            && let Err(e) = self.snapshot()
        {
            tracing::warn!("couldn't take a snapshot: {e}");
        }
    }

    /// Write changed chunks, their states, the edit log and the meta rows in one transaction.
    pub(crate) fn flush(&mut self) -> Result<(), String> {
        self.last_flush = Instant::now();
        // a trigger state whose entity has gone is dropped here, so its row is deleted in this
        // transaction (scripting.md, Persistence)
        let required = self.packs.as_ref().map_or_else(Vec::new, |a| a.required_ids());
        self.scripts.prune(&self.entities, &required);
        // a burning fire keeps the sim tick moving, so it is written too (the tick is in the meta rows)
        if self.dirty.is_empty() && self.state_dirty.is_empty() && self.log.is_empty() && !self.entities.changed() && !self.scripts.changed() && !self.settings_unsaved && !self.clear_state_table && self.fire.is_empty() && self.script_tick == self.script_tick_saved && !self.agents.unsaved() && self.seq > 0 && self.pending_level_hash.is_none() {
            return Ok(());
        }
        let e = |e: rusqlite::Error| e.to_string();
        let t = self.db.transaction().map_err(e)?;
        // a restore empties the table first, in this transaction; the rows below (for the chunks
        // that still hold states) are written after it
        if self.clear_state_table {
            t.execute("DELETE FROM chunk_state", []).map_err(e)?;
        }
        // a planet's tile keeps an emptied chunk as a row: its ground is made again on every open,
        // so only a row can say the chunk is air. Other worlds drop an empty chunk's row.
        let keep_empty = self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some());
        for &k in self.dirty.iter() {
            match self.world.chunk(k) {
                Some(c) if keep_empty || !c.is_empty() => {
                    t.execute(
                        "INSERT OR REPLACE INTO chunks(x, y, z, version, data) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![k.0[0], k.0[1], k.0[2], c.version, c.encode()],
                    )
                    .map_err(e)?;
                }
                _ => {
                    t.execute("DELETE FROM chunks WHERE x = ?1 AND y = ?2 AND z = ?3", params![k.0[0], k.0[1], k.0[2]])
                        .map_err(e)?;
                }
            }
        }
        // a chunk whose blocks changed is looked at too: a block change clears its states, so its
        // row may have to go. A chunk with no states has no row.
        let state_keys: HashSet<ChunkKey> = self.dirty.union(&self.state_dirty).copied().collect();
        for &k in state_keys.iter() {
            match self.world.states(k).filter(|s| !s.is_empty()) {
                Some(s) => {
                    t.execute(
                        "INSERT OR REPLACE INTO chunk_state(x, y, z, data) VALUES (?1, ?2, ?3, ?4)",
                        params![k.0[0], k.0[1], k.0[2], s.encode()],
                    )
                    .map_err(e)?;
                }
                None => {
                    t.execute("DELETE FROM chunk_state WHERE x = ?1 AND y = ?2 AND z = ?3", params![k.0[0], k.0[1], k.0[2]])
                        .map_err(e)?;
                }
            }
        }
        for (seq, at, player, account, c, old, new) in self.log.iter() {
            let (seq, at) = (*seq, *at);
            t.execute(
                "INSERT OR REPLACE INTO edits(seq, at, player, account, x, y, z, old, new) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![seq as i64, at as i64, player, account.map(|a| a as i64), c[0], c[1], c[2], old, new],
            )
            .map_err(e)?;
        }
        let palette = serde_json::to_string(&self.cfg.palette).map_err(|e| e.to_string())?;
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('palette', ?1)", [palette]).map_err(e)?;
        // the packs row goes with the chunks, in this transaction: a pack left out of the list
        // keeps its range, and the ids in the chunks never lose their meaning
        if let Some(p) = &self.packs {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('packs', ?1)", [p.row()?]).map_err(e)?;
        }
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('seq', ?1)", [self.seq.to_string()]).map_err(e)?;
        // a world seeded just now: its level's hash comes with the seed (`open`), so a crash before this
        // commit seeds it again rather than keeping the hash without the seed
        if let Some(h) = &self.pending_level_hash {
            t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('level_hash', ?1)", [h.as_str()]).map_err(e)?;
        }
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('sim_tick', ?1)", [self.sim_tick.to_string()]).map_err(e)?;
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('script_tick', ?1)", [self.script_tick.to_string()]).map_err(e)?;
        // the wall time of this save: a planet's tile catches up its weather over the time closed (`catch_up_planet`)
        let saved_at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('saved_at', ?1)", [saved_at.to_string()]).map_err(e)?;
        t.execute("INSERT OR REPLACE INTO meta(key, value) VALUES ('settings', ?1)", [self.settings.clone()]).map_err(e)?;
        self.entities.write(&t)?;
        self.scripts.write(&t)?;
        let agents_written = self.agents.write(&t)?;
        t.commit().map_err(e)?;
        // forget what was written only now: a failed write keeps it for the next flush
        self.dirty.clear();
        self.state_dirty.clear();
        self.clear_state_table = false;
        self.log.clear();
        self.pending_level_hash = None;
        self.entities.written();
        self.scripts.written();
        self.agents.written(agents_written);
        self.script_tick_saved = self.script_tick;
        self.settings_unsaved = false;
        Ok(())
    }
}
