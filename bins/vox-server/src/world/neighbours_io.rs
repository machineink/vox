//! Planet tiles' borders over the neighbour link: dirty margins, the rows a neighbour wants, borders in and out, offline reads and plans (moved verbatim from world.rs, G2 B14).

use super::*;

impl WorldState {
    /// Marks chunk `k` changed by an edit: saved at the next flush, and when it lies in a planet tile's
    /// margin, or in a rectangle a neighbour asked for (`want_in`), sent to the neighbours at the next
    /// tick (`send_border_edits`).
    pub(crate) fn mark_dirty(&mut self, k: ChunkKey) {
        self.dirty.insert(k);
        if self.planet_tile().is_some() && (!margin_dirs(k).is_empty() || self.want_from.values().any(|r| in_want(*r, k))) {
            self.border_dirty.insert(k);
        }
    }

    /// This world's tile, when it is a planet's: only then are its margins and borders in use.
    pub(crate) fn planet_tile(&self) -> Option<&vox_core::terrain::Tile> {
        self.cfg.tile.as_ref().filter(|t| t.planet.is_some())
    }

    /// Chunk `k` of this tile as a border chunk: its key in map chunk coordinates, its version, and
    /// its data. Air (or a chunk not in the world) has no data, which tells the neighbour to empty
    /// its copy.
    pub(crate) fn border_chunk(&self, at: [i32; 2], k: ChunkKey) -> vox_core::neighbour::BorderChunk {
        let c = self.world.chunk(k);
        let data = c.filter(|c| !c.is_empty()).map(|c| c.encode()).unwrap_or_default();
        vox_core::neighbour::BorderChunk { key: map_key(at, k), version: c.map_or(0, |c| c.version), data }
    }

    /// Queues the margin chunks `keys` to the neighbours they face, as borders (a corner chunk faces
    /// two), and each chunk to the neighbours whose asked rectangle holds it (`want_in`). `only` names
    /// one neighbour (a link that just came up); None sends to every neighbour. Queued with the links,
    /// so the order is kept and a neighbour not linked yet gets them later.
    pub(crate) fn send_borders(&self, keys: impl IntoIterator<Item = ChunkKey>, only: Option<&str>) {
        let Some(tile) = self.planet_tile() else { return };
        let mut to: HashMap<String, Vec<vox_core::neighbour::BorderChunk>> = HashMap::new();
        for k in keys {
            // a neighbour both ways is sent the chunk once
            let mut ids: Vec<String> = margin_dirs(k).into_iter().filter_map(|d| tile.next(d)).map(|n| n.id()).collect();
            ids.extend(self.want_from.iter().filter(|(_, r)| in_want(**r, k)).map(|(id, _)| id.clone()));
            ids.sort();
            ids.dedup();
            for id in ids {
                if only.is_some_and(|o| o != id) {
                    continue;
                }
                to.entry(id).or_default().push(self.border_chunk(tile.at, k));
            }
        }
        for (id, chunks) in to {
            for b in neighbours::split_border(tile.at, chunks) {
                // false: not a neighbour now, so there is nothing to send it to
                self.links.send_border(&id, b);
            }
        }
    }

    /// The margin chunks edited since the last tick go to the neighbours they face.
    pub(crate) fn send_border_edits(&mut self) {
        if self.border_dirty.is_empty() {
            return;
        }
        let keys: Vec<ChunkKey> = self.border_dirty.drain().collect();
        self.send_borders(keys, None);
    }

    /// The keys of the saved chunks in `rect` (this tile's own keys, both ends inclusive): what a
    /// neighbour that asks for `rect` is sent (`want_in`). Parameterised, as `margin_rows`.
    pub(crate) fn rect_rows(&self, rect: [[i32; 2]; 2]) -> Result<Vec<ChunkKey>, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut q = self
            .db
            .prepare("SELECT x, y, z FROM chunks WHERE x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4")
            .map_err(e)?;
        let rows = q
            .query_map(params![rect[0][0], rect[0][1], rect[1][0], rect[1][1]], |r| Ok(ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?])))
            .map_err(e)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(e)
    }

    /// A `Want` a linked neighbour sent (neighbours.rs): the rectangle of this tile's chunks it asks
    /// for, and so the edits in it are sent to it as they are made (planet-edges E4d). A `Want` with no
    /// rectangle clears the last one. The sender must be the tile across one of this tile's edges, as
    /// the link names it, and `wants::sane` checks the rectangle; a refused `Want` is logged and changes
    /// nothing. A new rectangle sends the edits in it that are already made, saved or not yet saved.
    pub(crate) fn want_in(&mut self, from: String, want: vox_core::neighbour::Want) {
        let Some(tile) = self.planet_tile().cloned() else {
            return tracing::warn!("{}: a want from {from} dropped: this world is not a planet's tile", self.cfg.name);
        };
        let named = vox_core::terrain::EDGES.iter().any(|(_, d)| tile.next(*d).is_some_and(|n| n.id() == from && n.at == want.from));
        if !named {
            return tracing::warn!("{}: a want from {from} dropped: it is not a neighbour's tile", self.cfg.name);
        }
        if want.rect.is_none() {
            self.want_from.remove(&from);
            return;
        }
        let Some(rect) = wants::sane(&want, want.from, &tile) else {
            return tracing::warn!("{}: a want from {from} dropped: its rectangle is not one this tile can send", self.cfg.name);
        };
        if self.want_from.get(&from) == Some(&rect) {
            return;
        }
        self.want_from.insert(from.clone(), rect);
        let mut keys: HashSet<ChunkKey> = match self.rect_rows(rect) {
            Ok(rows) => rows.into_iter().collect(),
            Err(err) => {
                tracing::warn!("{}: couldn't read the chunks {from} asked for: {err}", self.cfg.name);
                HashSet::new()
            }
        };
        keys.extend(self.dirty.iter().copied().filter(|k| in_want(rect, *k)));
        self.send_borders(keys, Some(&from));
    }

    /// The keys of the saved chunks in a planet tile's margins (the `chunks` table's rows there).
    pub(crate) fn margin_rows(&self) -> Result<Vec<ChunkKey>, String> {
        let e = |e: rusqlite::Error| e.to_string();
        let mut q = self
            .db
            .prepare("SELECT x, y, z FROM chunks WHERE (x BETWEEN ?1 AND ?2) OR (x BETWEEN ?3 AND ?4) OR (z BETWEEN ?1 AND ?2) OR (z BETWEEN ?3 AND ?4)")
            .map_err(e)?;
        let rows = q.query_map(params![12, 15, -16, -13], |r| Ok(ChunkKey([r.get(0)?, r.get(1)?, r.get(2)?]))).map_err(e)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(e)
    }

    /// A neighbour's link came up (neighbours.rs). If it is the tile across one of our edges, the
    /// edited chunks in the margin facing it go to it: the saved ones and any not saved yet.
    pub(crate) fn link_up(&mut self, id: String) {
        tracing::info!("{}: link up with {id}", self.cfg.name);
        // a new link starts from nothing: the neighbour holds none of this tile's players yet (ghosts.rs)
        self.exporter.forget_link(&id);
        // nothing is asked of it until `want_step` asks again on its next step. The edits kept from
        // the old rectangle go now: with nothing asked, `want_step` would not forget them.
        self.asked.remove(&id);
        let dirs: Vec<[i32; 2]> = match self.planet_tile() {
            Some(t) => vox_core::terrain::EDGES.iter().map(|&(_, d)| d).filter(|&d| t.next(d).is_some_and(|n| n.id() == id)).collect(),
            None => Vec::new(),
        };
        for d in dirs {
            self.forget_unasked(d, None);
        }
        if self.planet_tile().is_none() {
            return;
        }
        let mut keys: HashSet<ChunkKey> = self.dirty.iter().copied().collect();
        match self.margin_rows() {
            Ok(rows) => keys.extend(rows),
            Err(err) => tracing::warn!("{}: couldn't read the margins to send to {id}: {err}", self.cfg.name),
        }
        self.send_borders(keys, Some(&id));
    }

    /// A border a linked neighbour sent (neighbours.rs), or a neighbour's margin read from its
    /// database (`read_offline`). Its chunks become this tile's ground past the shared edge (the
    /// `borrowed` chunks, over the generated ground) once they pass: the sender is the tile across an
    /// open edge, the chunk lies in its margin facing this tile, and it lands just outside this tile's
    /// own bounds (within 4 chunks), or it lies in the rectangle this tile asked the sender for
    /// (`want_step`). Anything else is dropped with a log, never a panic.
    pub(crate) fn border_in(&mut self, from: String, border: vox_core::neighbour::Border) {
        let Some(tile) = self.planet_tile().cloned() else {
            return tracing::warn!("{}: a border from {from} dropped: this world is not a planet's tile", self.cfg.name);
        };
        // the directions from this tile to the sender (two when a planet is two tiles across)
        let sides: Vec<[i32; 2]> = vox_core::terrain::EDGES
            .iter()
            .map(|(_, d)| *d)
            .filter(|d| tile.next(*d).is_some_and(|n| n.id() == from && n.at == border.from))
            .collect();
        if sides.is_empty() {
            return tracing::warn!("{}: a border from {from} dropped: it is not a neighbour's tile", self.cfg.name);
        }
        let c = i64::from(vox_core::world::CHUNK);
        let span = i64::from(tile.planet.as_ref().map_or(1, |p| p.size[0])) * c;
        let (sx0, sz0) = (i64::from(border.from[0]) * c, i64::from(border.from[1]) * c);
        let (ox, oz) = (i64::from(tile.at[0]) * c, i64::from(tile.at[1]) * c);
        let mut changed = Vec::new();
        let (mut dropped, mut over_cap) = (0usize, 0usize);
        // the chunk rows this tile has: nothing above or below them can ever be wanted
        let rows = chunk_y(self.cfg.bounds);
        // what this tile asked the sender for, in the sender's own keys (`wants::from_map` undoes the
        // map keys' wrap); None when it asked for nothing
        let asked = self.asked.get(&from).map(|r| wants::from_map(*r, border.from, tile.planet.as_ref().map(|p| p.size[0])));
        for bc in border.chunks {
            if !rows.contains(&bc.key[1]) {
                dropped += 1;
                continue;
            }
            // the chunk in the sender's own keys: in its margin facing us, which is the side we are
            // on from it, turned round
            let (sx, sz) = (wrap(i64::from(bc.key[0]) - sx0, span), i64::from(bc.key[2]) - sz0);
            let facing = sides.iter().any(|d| in_margin([-d[0], -d[1]], [sx, sz]));
            // a chunk the receiver asked for (`want_step`) is the rectangle's to say, not the margin's
            let asked_here = asked.is_some_and(|r| in_rect(r, [sx, sz]));
            // the chunk in this tile's keys, nearest copy across the wrap, just outside its bounds
            let (kx, kz) = (wrap(i64::from(bc.key[0]) - ox, span), i64::from(bc.key[2]) - oz);
            let near = |v: i64| (-20..=19).contains(&v);
            let outside = |v: i64| !(-16..=15).contains(&v);
            // and along the edge it must stay within the sender's own tile (a north neighbour can't
            // speak for the diagonal tile's ground)
            let own = |v: i64| (-16..=15).contains(&v);
            let along = sides.iter().all(|d| if d[0] != 0 { own(sz) } else { own(sx) });
            let fits = if asked_here {
                // the rectangle is the near part, and both axes stay on the sender's own tile
                own(sx) && own(sz)
            } else {
                facing && along && near(kx) && near(kz) && (outside(kx) || outside(kz))
            };
            if !fits {
                dropped += 1;
                continue;
            }
            let key = ChunkKey([kx as i32, bc.key[1], kz as i32]);
            // the same chunk again (a reconnect, or the offline read every minute) changes nothing:
            // checked before decoding, which is the costly part
            if self.neighbour_chunks.get(&key).is_some_and(|old| old.version == bc.version) {
                continue;
            }
            // empty data is air: the neighbour emptied the chunk
            let chunk = if bc.data.is_empty() {
                let mut air = Chunk::filled(0);
                air.version = bc.version;
                air
            } else {
                match Chunk::decode(&bc.data, bc.version) {
                    Ok(chunk) => chunk,
                    Err(err) => {
                        dropped += 1;
                        tracing::warn!("{}: a chunk from {from} is garbled and was dropped: {err}", self.cfg.name);
                        continue;
                    }
                }
            };
            if self.neighbour_chunks.len() >= NEIGHBOUR_CHUNKS_MOST && !self.neighbour_chunks.contains_key(&key) {
                over_cap += 1;
                continue;
            }
            self.encoded.borrow_mut().remove(&key);
            self.neighbour_chunks.insert(key, chunk.clone());
            self.borrowed.insert(key, Some(chunk));
            changed.push(key);
        }
        if dropped > 0 {
            tracing::warn!("{}: {dropped} chunk(s) from {from} were not in the margin facing this tile or in the rectangle it asked for, and were dropped", self.cfg.name);
        }
        if over_cap > 0 {
            tracing::info!("{}: {over_cap} chunk(s) from {from} dropped: {NEIGHBOUR_CHUNKS_MOST} neighbours' chunks are kept at most", self.cfg.name);
        }
        // a view that was sent the old ground is sent the new one
        for k in changed {
            for i in self.players.values_mut().filter_map(|p| p.interest.as_mut()).chain(self.watcher_interest.values_mut()) {
                i.resend(k);
            }
        }
    }

    /// Asks each linked neighbour for the chunks past its edge that this tile's views reach
    /// (planet-edges E4c). At most once a second: the union of the views' squares in the neighbour's
    /// region, rounded out and clamped to it (`wants.rs`), sent as a `Want` in map keys when it
    /// differs from what was last asked. A changed rectangle forgets what it no longer holds
    /// (`forget_unasked`). A neighbour whose link is down is not asked; its `asked` entry stays, for
    /// the offline read (E4e).
    pub(crate) fn want_step(&mut self) {
        let Some(tile) = self.planet_tile().cloned() else { return };
        if self.asked_at.elapsed() < WANT_EVERY {
            return;
        }
        self.asked_at = Instant::now();
        let linked: HashSet<String> = self.links.list().into_iter().filter(|n| n.linked).map(|n| n.world).collect();
        // a planet two tiles wide has the same neighbour on both sides: it is asked once, for the side
        // listed first (two-wide planets are not handled beyond this)
        let mut asked_ids: HashSet<String> = HashSet::new();
        for (_, d) in vox_core::terrain::EDGES {
            let Some(n) = tile.next(d) else { continue };
            let id = n.id();
            if !linked.contains(&id) || !asked_ids.insert(id.clone()) {
                continue;
            }
            let region = wants::region_of(d);
            let own = self
                .players
                .values()
                .filter_map(|p| p.interest.as_ref())
                .chain(self.watcher_interest.values())
                .filter_map(|i| i.reach_in(region))
                .reduce(wants::union)
                .map(|r| wants::round_out(r, wants::ROUND))
                .and_then(|r| wants::clamp(r, region));
            let asked = own.map(|r| wants::to_map(r, tile.at));
            if asked == self.asked.get(&id).copied() {
                continue;
            }
            // the wire's corners: `[lo, hi]`, each `[x, z]`
            let rect = asked.map(|r| [[r[0][0], r[1][0]], [r[0][1], r[1][1]]]);
            // false: not a neighbour now, or refused; the same rectangle is asked again next step
            if !self.links.put_want(&id, vox_core::neighbour::Want { from: tile.at, rect }) {
                continue;
            }
            match asked {
                Some(r) => self.asked.insert(id, r),
                None => self.asked.remove(&id),
            };
            self.forget_unasked(d, asked);
        }
    }

    /// Forgets the edited chunks past this tile's edge toward neighbour `d` that the rectangle `asked`
    /// (map keys; None: nothing) no longer holds, and that are not in that neighbour's margin (which
    /// it always sends). They go from `neighbour_chunks`, `borrowed` and the encodings, and a view
    /// that holds one is sent it again, so the ground there is made as this tile makes it. Only the
    /// neighbour's own edits are looked at: the generated ground does not depend on what is asked.
    pub(crate) fn forget_unasked(&mut self, d: [i32; 2], asked: Option<[[i32; 2]; 2]>) {
        let Some(tile) = self.planet_tile() else { return };
        let region = wants::region_of(d);
        let own = asked.map(|r| wants::from_map(r, tile.at, tile.planet.as_ref().map(|p| p.size[0])));
        // a tile's width in chunks, to take a key from this tile's keys to the neighbour's
        let per = i64::from(vox_core::terrain::TILE / vox_core::world::CHUNK);
        let gone: Vec<ChunkKey> = self
            .neighbour_chunks
            .keys()
            .copied()
            .filter(|k| {
                let key = [k.0[0], k.0[2]];
                let sender = [i64::from(k.0[0]) - i64::from(d[0]) * per, i64::from(k.0[2]) - i64::from(d[1]) * per];
                wants::holds(region, key) && !own.is_some_and(|r| wants::holds(r, key)) && !in_margin([-d[0], -d[1]], sender)
            })
            .collect();
        for k in &gone {
            self.neighbour_chunks.remove(k);
            self.borrowed.remove(k);
            self.encoded.borrow_mut().remove(k);
        }
        if gone.is_empty() {
            return;
        }
        for i in self.players.values_mut().filter_map(|p| p.interest.as_mut()).chain(self.watcher_interest.values_mut()) {
            for k in &gone {
                if i.holds(*k) {
                    i.resend(*k);
                }
            }
        }
    }

    /// A neighbouring tile with no link up has its margin's edits read from its database, once and
    /// then every [`OFFLINE_EVERY`] (ADR 0008 decision 7). Read-only and parameterised, and only where
    /// the file exists; each read goes in as a border would (`border_in`), so it is checked the same
    /// way. A missing or locked database is logged once and is not an error.
    pub(crate) fn read_offline(&mut self) {
        let Some(dir) = self.cfg.tile_dir.clone() else { return };
        let Some(tile) = self.planet_tile().cloned() else { return };
        if self.offline_at.is_some_and(|t| t.elapsed() < OFFLINE_EVERY) {
            return;
        }
        self.offline_at = Some(Instant::now());
        let linked: HashSet<String> = self.links.list().into_iter().filter(|n| n.linked).map(|n| n.world).collect();
        for (_, d) in vox_core::terrain::EDGES {
            let Some(n) = tile.next(d) else { continue };
            let id = n.id();
            // another shard's tile has no database here (shard.rs)
            if linked.contains(&id) || !crate::shard::owned(&id, self.cfg.shard) {
                continue;
            }
            // the neighbour's margin facing us lies on the far side from `d`; what this tile asked it
            // for (`asked`, kept while the link is down) is read too, in its own keys
            let (is_x, lo, hi) = margin_span([-d[0], -d[1]]);
            let path = dir.join(format!("{}-{}.db", n.at[0], n.at[1]));
            let rect = self.asked.get(&id).map(|r| wants::from_map(*r, n.at, tile.planet.as_ref().map(|p| p.size[0])));
            match read_margin(&path, n.at, is_x, lo, hi, rect) {
                Ok(Some(chunks)) => self.border_in(id, vox_core::neighbour::Border { from: n.at, chunks }),
                Ok(None) => {
                    if self.offline_logged.insert(id.clone()) {
                        tracing::warn!("{}: no database for {id} to read its edges from ({})", self.cfg.name, path.display());
                    }
                }
                Err(err) => {
                    if self.offline_logged.insert(id.clone()) {
                        tracing::warn!("{}: couldn't read {id}'s database for its edges: {err}", self.cfg.name);
                    }
                }
            }
        }
    }

    /// Work out this world's neighbours (neighbours.rs) and hand them to the link task if they
    /// changed: the tiles over its open edges, and where its doorways lead.
    pub(crate) fn send_plan(&mut self) {
        self.plan_at = Instant::now();
        let (Some(plan), Some(base)) = (&self.plan, &self.cfg.link_base) else { return };
        let tiles: Vec<String> = match &self.cfg.tile {
            Some(tile) => vox_core::terrain::EDGES
                .iter()
                .filter(|(name, _)| self.edge_open(name))
                .filter_map(|(_, d)| tile.next(*d))
                .map(|next| next.id())
                .collect(),
            None => Vec::new(),
        };
        let mut urls: Vec<String> = self
            .entities
            .map
            .values()
            .filter_map(|(_, c)| match c {
                Component::Portal(p) => self.travel_of(p)?.0,
                _ => None,
            })
            .collect();
        urls.sort();
        urls.dedup();
        let next = neighbours::plan(&tiles, &urls, base, self.cfg.link_hosted, self.cfg.shard);
        plan.send_if_modified(|now| {
            let changed = *now != next;
            if changed {
                *now = next;
            }
            changed
        });
    }
}
