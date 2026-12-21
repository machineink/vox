//! The light field's side of the world thread: which columns are in view, feeding the light thread, draining edits, sending lit chunks (moved verbatim from world.rs, G2 B12; crate::light is the light thread itself).

use super::*;

impl WorldState {
    /// The views the light follows: every player's and watcher's centre and radius. A client that sent no
    /// view has none, so the light does not follow it (its chunks are sent as the world is, open where
    /// no column is lit).
    pub(crate) fn light_views(&self) -> Vec<(ChunkKey, u16)> {
        self.players
            .values()
            .filter_map(|p| p.interest.as_ref())
            .chain(self.watcher_interest.values())
            .map(|i| (i.centre(), i.radius()))
            .collect()
    }

    /// The light follows the players (docs/design/light.md, section 2.3a), driven from the tick. When a view
    /// has moved, the columns it wants are queued and the lit columns it has left are let go, with their
    /// light. Then the light thread is started if a column waits, and at most `LIGHT_FEED_PER_TICK` chunks
    /// are copied to it: the copy is the only light work on this thread. Returns the chunks copied. The
    /// light itself is lit on the thread and comes back as `Event::ColumnLit` (`column_lit`).
    pub(crate) fn light_step(&mut self) -> usize {
        let b = self.world.bounds;
        if let Some(gone) = self.light_cols.set_views(self.light_views(), b) {
            for col in gone {
                for k in light::keys_of(col, b) {
                    self.light.remove(k);
                    self.light_versions.remove(&k);
                }
            }
        }
        if !self.light_cols.is_running() {
            if !self.light_cols.wants_worker() {
                return 0;
            }
            // without the event channel (the unit tests, which run no event loop) nothing can come back
            let Some(events) = self.far_events.clone() else { return 0 };
            let rules = self.light_rules.clone();
            let pass = self.light_cols.next_pass();
            match light::start(b, self.world.kinds, rules, pass, events, &self.cfg.name) {
                Ok(tx) => self.light_cols.attach(tx, pass),
                Err(e) => {
                    tracing::info!("light for {}: {e}; the world serves open light", self.cfg.name);
                    self.light_cols.stop();
                    return 0;
                }
            }
        }
        match self.light_cols.feed(&self.world, b, light::LIGHT_FEED_PER_TICK, light::LIGHT_KEYS_PER_TICK) {
            Ok(n) => n,
            Err(()) => {
                tracing::info!("light for {}: its thread stopped; the world serves open light", self.cfg.name);
                self.light_cols.stop();
                0
            }
        }
    }

    /// The tick's work while a world's `"sim": {"light": false}` is set: nothing will light or send, so the
    /// queues are dropped, not left to grow. The light held is dropped too, with the columns' record of
    /// it (as a restore does): an edit made while the switch is off would otherwise leave its chunk
    /// stale inside a column that still counts as lit, and nothing would light it again, so it would
    /// be served as open sky after the switch came back. With the record empty, `light_step` queues
    /// every column in view afresh on the first tick the switch is on, and each is lit and sent again,
    /// paced by `LIGHT_FEED_PER_TICK`. Meanwhile the world serves open light, which fails safe (light.md 2.5).
    pub(crate) fn light_switched_off(&mut self) {
        self.relights = light::Relights::default();
        self.light_sends.clear();
        self.light_cols.reset();
        self.light = Default::default();
        self.light_versions.clear();
    }

    /// Queues the relight of the block that changed at `c` (the world already holds it). Nothing here
    /// waits for the light: the edit is applied and confirmed as it was, and the light follows at the
    /// tick's drain (`light_drain`).
    pub(crate) fn light_queue_edit(&mut self, c: Cell) {
        self.relights.push_edit(c);
    }

    /// Queues the relight of a chunk a fill or a build changed in this batch (once per batch, light.md 2.9).
    pub(crate) fn light_queue_chunk(&mut self, k: ChunkKey) {
        self.relights.push_chunk(k);
    }

    /// The light queue's drain, once a tick, after the tick's edits, scripts and circuits (light.md 2.4):
    /// it spends at most `LIGHT_CELLS_PER_TICK` cells and keeps the rest for the next tick. Nothing in
    /// it waits on a player.
    ///
    /// When a fill settles, every chunk its light moved goes to the players who hold it, once each, as
    /// `ChunkLight` (`broadcast_light`). The send is whole chunks, not `ToClient::Light` batches, on
    /// purpose: a chunk's light is 1,354 to 2,580 bytes measured (light.md 2.8), and a `LightChange` is
    /// about 14 bytes, so a chunk is worth 100 to 180 changed cells. A lamp in a room changes far more
    /// than that, so the batches would cost more bytes for every fill that matters. The cell-level diff
    /// would also need a second copy of every held chunk's light, which `vox_core::light` does not give us
    /// (its fill reports only the chunks it moved). Do not change this to batches without measuring.
    /// Settling, not each tick, is the send point: a chunk's light is served only once its version is
    /// marked. That happens when the queue empties, or for an edit's chunk as soon as no whole relight owes
    /// it and no edit near it waits (`Relights::drain`), so an edit's shadow is not held by a fill's backlog.
    pub(crate) fn light_drain(&mut self) {
        if self.relights.is_empty() {
            return;
        }
        let (edits, rest) = self.relights.drain(&self.world, &self.light_rules, &mut self.light, &mut self.light_versions);
        // An edit's chunks wait in their own queue, ahead of the fills' (`light_send_step`), so a fill's
        // backlog does not hold a player's shadow back. A chunk the fill had queued is taken out of
        // that queue: it goes out once, with the edit's light.
        if !edits.is_empty() {
            let by_edit: std::collections::HashSet<ChunkKey> = edits.iter().copied().collect();
            self.light_sends.retain(|k| !by_edit.contains(k));
            for k in edits {
                if !self.relights.edit_sends.contains(&k) {
                    self.relights.edit_sends.push_back(k);
                }
            }
        }
        // a chunk still waiting with an edit's light goes out once, from that queue
        self.light_sends.extend(rest.into_iter().filter(|k| !self.relights.edit_sends.contains(k)));
    }

    /// The chunks waiting to have their light sent. An edit's chunks go first, at most
    /// `EDIT_SENDS_PER_TICK` a call on top of the rest, so a player's shadow follows the edit within a
    /// tick even while a fill's backlog waits (`light_drain`). The fills' chunks go at most
    /// `LIGHT_SENDS_PER_TICK` a call (the tick makes two): a settled fill can move hundreds of chunks and each send encodes
    /// 32k cells once and the message again per holder, so sending them all at once would be unbounded
    /// work on the world thread — the shape of the two outages of 2026-12-04. Stale light draws fine, so
    /// the queue is simply paced.
    pub(crate) fn light_send_step(&mut self) {
        if self.relights.edit_sends.is_empty() && self.light_sends.is_empty() {
            return;
        }
        let n_edit = self.relights.edit_sends.len().min(light::EDIT_SENDS_PER_TICK);
        let mut batch: Vec<ChunkKey> = self.relights.edit_sends.drain(..n_edit).collect();
        let n = self.light_sends.len().min(light::LIGHT_SENDS_PER_TICK);
        batch.extend(self.light_sends.drain(..n));
        self.broadcast_light(&batch);
    }

    /// The light for chunk `k` if it is the version the pass lit it at, else None: an edit since then
    /// leaves the light stale, and a stale light is never served as the chunk's, nor written to a zone.
    pub(crate) fn light_of(&self, k: ChunkKey, version: u32) -> Option<&vox_core::light::ChunkLight> {
        if self.light_versions.get(&k) != Some(&version) {
            return None;
        }
        self.light.get(k)
    }

    /// The light of cell `c` as the world serves it now. A chunk the pass lit is served from its light
    /// only while it is the version the pass lit (`light_versions`); an absent chunk only while it is
    /// still absent. Anything else, and any chunk no pass has lit, reads open: sky 15, block 0. Open
    /// first is the right way round for an old world, which is a little too bright and settles, where
    /// dark-then-brightening reads as a bug (light.md 2.5).
    #[cfg_attr(not(test), allow(dead_code))] // the wire's light is the next reader (its own bead)
    pub(crate) fn light_at(&self, c: vox_core::world::Cell) -> (u8, u8) {
        let k = ChunkKey::of(c);
        let current = match self.world.chunk(k) {
            Some(ch) => self.light_versions.get(&k) == Some(&ch.version),
            None => !self.light_versions.contains_key(&k),
        };
        match self.light.get(k) {
            Some(l) if current => l.get(light::cell_index(c)),
            _ => (15, 0),
        }
    }

    /// A column's light, back on the world thread (`Event::ColumnLit`). A result from a thread that a restore
    /// dropped is ignored. A chunk is kept only while it is the version the thread copied: one the world has
    /// changed since reads open, and Relights owns its light. A column whose own chunks did not all still
    /// match is asked for again, so it is copied afresh and lit once more.
    pub(crate) fn column_lit(&mut self, pass: u64, col: (i32, i32), chunks: Vec<(ChunkKey, u32, vox_core::light::ChunkLight)>, ok: bool) {
        if !self.light_cols.is_current(pass) {
            return;
        }
        let wanted = self.light_cols.finish(col);
        if !ok {
            tracing::info!("light for {}: column {col:?} panicked; it serves open light", self.cfg.name);
            self.light_cols.fail(col);
            return;
        }
        // An empty answer is not a failure. A column whose chunks are all air has nothing to light:
        // `light_column` lights only the chunks that are really there (vox-core), and a chunk with
        // no light is served open, which is what air is. A panic on the worker comes back as no
        // answer at all, and is handled there.
        let mut again = false;
        let mut kept: Vec<ChunkKey> = Vec::new();
        for (k, v, l) in chunks {
            let kc = (k.0[0], k.0[2]);
            // a neighbour's chunk is kept only if its column is lit; the column's own only if it still wants it
            let take = if kc == col { wanted } else { self.light_cols.is_lit(kc) };
            if !take {
                continue;
            }
            let current = match self.world.chunk(k) {
                Some(c) => c.version == v,
                None => v == light::ABSENT,
            };
            if !current {
                again |= kc == col;
                continue;
            }
            self.light.insert(k, l);
            if v == light::ABSENT {
                self.light_versions.remove(&k);
            } else {
                self.light_versions.insert(k, v);
            }
            kept.push(k);
        }
        if !wanted {
            return;
        }
        if again {
            self.light_cols.requeue(col, self.world.bounds);
        } else {
            self.light_cols.mark_lit(col);
        }
        // the players holding these chunks were served open light while the column was owed
        if !kept.is_empty() {
            self.broadcast_light(&kept);
        }
    }
}
