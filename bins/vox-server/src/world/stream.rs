//! Streaming by view: chunk messages, broadcasts of states, light and chunks, borrowed ground past a tile's edge, and the paced send each tick (moved verbatim from world.rs, G2 B11).

use super::*;

/// One view's walk past a planet tile's bounds (`stream_borrowed`): its centre, its walking heading
/// (None for a watcher or a player standing still) and the chunks it wants past the bounds.
type ViewWalk = (ChunkKey, Option<[f32; 2]>, Vec<ChunkKey>);

impl WorldState {
    /// What this world allows a view.
    pub(crate) fn limits(&self) -> interest::Limits {
        interest::Limits::new(self.cfg.view_radius_m, self.cfg.view_rings)
    }

    /// A chunk as a message, its encoding kept until the chunk changes.
    pub(crate) fn chunk_message(&self, key: ChunkKey) -> Option<ToClient> {
        // past a planet tile's bounds, the chunk is borrowed (`borrowed`); it is encoded and cached
        // as the tile's own are, which is safe because the same key always makes the same ground
        let c = match self.world.chunk(key) {
            Some(c) => c,
            None => match self.borrowed.get(&key) {
                Some(made) => made.as_ref()?,
                None => {
                    // queued, but its ground is not kept: a wanted chunk is not dropped (see
                    // `trim_borrowed`), so this is a backstop. Make it now rather than send nothing;
                    // it is not kept here (this is `&self`), and the next pass keeps it if a view wants it
                    let c = borrowed_chunk(&self.cfg, &self.neighbour_chunks, key)?;
                    return Some(ToClient::Chunk { key, version: c.version, data: c.encode() });
                }
            },
        };
        let mut cache = self.encoded.borrow_mut();
        let data = match cache.get(&key) {
            Some((v, data)) if *v == c.version => data.clone(),
            _ => {
                let data = c.encode();
                cache.insert(key, (c.version, data.clone()));
                data
            }
        };
        Some(ToClient::Chunk { key, version: c.version, data })
    }

    /// A chunk's states as a message, sent right after its `Chunk` when it has any (protocol 13).
    /// Not cached: a chunk has few states, and they change far less often than its blocks.
    pub(crate) fn chunk_state_message(&self, key: ChunkKey) -> Option<ToClient> {
        let s = self.world.states(key).filter(|s| !s.is_empty())?;
        Some(ToClient::ChunkState { key, data: s.encode() })
    }

    /// A chunk's light as a message, sent right after its `Chunk` (protocol 18, light.md 2.6). Nothing
    /// is sent when no pass has lit the chunk's current version, or when it is lit uniform open (sky 15,
    /// block 0): the client has no light for a chunk it was not sent, and it reads that as open, so the
    /// message would say nothing. Uniform dark (0, 0) is sent, because sealed rock must not read as open
    /// sky. Not cached: a chunk's light moves with its edits, and most of it is one byte.
    pub(crate) fn chunk_light_message(&self, key: ChunkKey) -> Option<ToClient> {
        self.light_message(key, false)
    }

    /// The light of a chunk lit uniform open, as a message. `chunk_light_message` leaves it out because a
    /// client sent nothing reads open, but a client that already holds other light for the chunk (it was
    /// dark under a roof that has since gone) keeps drawing that until something replaces it.
    /// `broadcast_light` goes only to holders, so it sends this too. None when no pass has lit the
    /// chunk's current version.
    pub(crate) fn chunk_light_message_for_holders(&self, key: ChunkKey) -> Option<ToClient> {
        self.light_message(key, true)
    }

    /// The message behind both: with `send_open` a uniform open chunk is encoded, and a blob too big for
    /// one message goes as uniform open (a holder would otherwise keep its stale light).
    fn light_message(&self, key: ChunkKey, send_open: bool) -> Option<ToClient> {
        let version = self.world.chunk(key)?.version;
        let light = self.light_of(key, version)?;
        if light.is_uniform() && light.get(0) == (15, 0) && !send_open {
            return None;
        }
        let data = light.encode();
        // the message is the tag, the key (three varints of at most five bytes) and the blob's length
        // varint: under 32 bytes. A message past `MAX_MESSAGE` is not sent: the receiver's frame limit
        // would close the link. A blob that long (almost every cell a run of its own) is sent open.
        const HEADER: usize = 32;
        if data.len() + HEADER > wire::MAX_MESSAGE {
            tracing::warn!("light for {}: chunk {key:?} is too big for one message ({} bytes); it is sent open", self.cfg.name, data.len());
            if !send_open {
                return None;
            }
            return Some(ToClient::ChunkLight { key, data: vox_core::light::ChunkLight::uniform(15, 0).encode() });
        }
        Some(ToClient::ChunkLight { key, data })
    }

    /// A chunk to one player, then its light and its states if it has them. False if the player is gone.
    pub(crate) fn send_chunk(tx: &mpsc::Sender<Message>, m: &ToClient, light: Option<&ToClient>, states: Option<&ToClient>) -> bool {
        Self::send_to(tx, m) && light.is_none_or(|l| Self::send_to(tx, l)) && states.is_none_or(|s| Self::send_to(tx, s))
    }

    /// The queued state changes, once per tick, to each player and watcher who sees the chunk each
    /// change is in: the same test as edits (`Interest::wants_edit`), and everyone without a view.
    /// Each change carries the state's value now, so a state a block change cleared since it was
    /// queued goes out as 0. At most `STATE_PER_TICK` keys a tick, in cell order. Nothing is sent
    /// when nothing is queued.
    pub(crate) fn broadcast_states(&mut self) {
        if self.pending_states.is_empty() {
            return;
        }
        let keys: Vec<(vox_core::world::Cell, u8)> = self.pending_states.iter().take(STATE_PER_TICK).copied().collect();
        for key in &keys {
            self.pending_states.remove(key);
        }
        let changes: Vec<StateChange> = keys
            .iter()
            .filter_map(|&(cell, kind)| {
                let kind = Kind::from_u8(kind)?;
                Some(StateChange { cell, kind: kind as u8, value: self.world.state(cell, kind) })
            })
            .collect();
        let for_view = |i: &mut Interest, changes: &[StateChange]| -> Vec<StateChange> {
            let mut out = Vec::new();
            for ch in changes {
                let k = ChunkKey::of(ch.cell);
                if i.wants_edit(k) {
                    i.mark_sent(k);
                    out.push(*ch);
                }
            }
            out
        };
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let mine = match p.interest.as_mut() {
                None => changes.clone(),
                Some(i) => for_view(i, &changes),
            };
            if !mine.is_empty() && !Self::send_states(&p.tx, &mine) {
                gone.push(*conn);
            }
        }
        for (conn, tx) in &self.watchers {
            let mine = match self.watcher_interest.get_mut(conn) {
                None => changes.clone(),
                Some(i) => for_view(i, &changes),
            };
            if !mine.is_empty() && !Self::send_states(tx, &mine) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// `changes` as `ToClient::State` messages, each at most the wire's cap. False if the player
    /// can't be sent them.
    pub(crate) fn send_states(tx: &mpsc::Sender<Message>, changes: &[StateChange]) -> bool {
        changes.chunks(wire::MAX_STATE_CHANGES).all(|part| Self::send_to(tx, &ToClient::State(part.to_vec())))
    }

    /// The light of the chunks a column has just lit, to everyone holding them. Without this a
    /// player who already has a chunk keeps the open light it was served with until something else
    /// resends the chunk, which is how the first build of this feature drew a lamp that lit nothing
    /// (the reviewer of bead `vox-lo1.30` found it). The blocks do not change, so only the light
    /// goes out. A chunk whose light is uniform open goes too: a holder may hold dark light from before a roof
    /// came off, and the open light replaces it (`chunk_light_message_for_holders`).
    pub(crate) fn broadcast_light(&mut self, keys: &[ChunkKey]) {
        let mut gone = Vec::new();
        for key in keys {
            let Some(m) = self.chunk_light_message_for_holders(*key) else { continue };
            for (conn, p) in self.players.iter_mut() {
                let holds = p.interest.as_ref().is_none_or(|i| i.holds(*key));
                if holds && !Self::send_to(&p.tx, &m) {
                    gone.push(*conn);
                }
            }
            for (conn, tx) in &self.watchers {
                let holds = self.watcher_interest.get(conn).is_none_or(|i| i.holds(*key));
                if holds && !Self::send_to(tx, &m) {
                    gone.push(*conn);
                }
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// A whole chunk again (after a big build) to everyone who sees it.
    pub(crate) fn broadcast_chunk(&mut self, key: ChunkKey) {
        let Some(m) = self.chunk_message(key) else { return };
        let light = self.chunk_light_message(key);
        let states = self.chunk_state_message(key);
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let wanted = p.interest.as_mut().is_none_or(|i| {
                let w = i.wants_edit(key) || i.holds(key);
                if w {
                    i.mark_sent(key);
                }
                w
            });
            if wanted && !Self::send_chunk(&p.tx, &m, light.as_ref(), states.as_ref()) {
                gone.push(*conn);
            }
        }
        for (conn, tx) in &self.watchers {
            let wanted = self.watcher_interest.get_mut(conn).is_none_or(|i| {
                let w = i.wants_edit(key) || i.holds(key);
                if w {
                    i.mark_sent(key);
                }
                w
            });
            if wanted && !Self::send_chunk(tx, &m, light.as_ref(), states.as_ref()) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// A planet tile's ground past its bounds, for the views that want it (ADR 0008 decision 6,
    /// docs/design/planet.md "Layer A"). A view whose wanted chunks past the bounds are all made and
    /// queued (`Interest::outside_done`) costs nothing here, so a tick with everyone standing still
    /// walks no view. The views that moved, or still wait for chunks, are walked once: their chunks
    /// not made yet are made, nearest any such view first, for as long as this tick's time lasts (at
    /// least one). Then each of those views is queued the made chunks it wants, which go out like the
    /// tile's own. With no view at all, nothing borrowed is kept. A tile with no planet has none of this.
    pub(crate) fn stream_borrowed(&mut self) {
        if !self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            return;
        }
        let bounds = self.cfg.bounds;
        let has_view = self.players.values().any(|p| p.interest.is_some()) || !self.watcher_interest.is_empty();
        if !has_view {
            self.forget_borrowed();
            return;
        }
        self.read_offline();
        // one walk per view that needs it: (centre, its walking heading, the chunks it wants past the
        // bounds), or None for a view that is done. In the same order as the views are visited below.
        // A watcher has no heading; a player's comes from its fresh velocity (`walk_heading`).
        let now = self.started.elapsed().as_secs_f64();
        let per_view: Vec<Option<ViewWalk>> = self
            .players
            .values()
            .filter_map(|p| p.interest.as_ref().map(|i| (i, self.walk_heading(p, now))))
            .chain(self.watcher_interest.values().map(|i| (i, None)))
            .map(|(i, h)| (!i.outside_done()).then(|| (i.centre(), h, i.wanted_outside(bounds))))
            .collect();
        if per_view.iter().all(Option::is_none) {
            return;
        }
        let near = Self::nearest(per_view.iter().flatten().map(|(c, h, keys)| (*c, *h, keys.as_slice())));
        let mut need: Vec<(i64, ChunkKey)> =
            near.iter().filter(|&(k, _)| !self.borrowed.contains_key(k)).map(|(k, d)| (*d, *k)).collect();
        need.sort_unstable();
        let started = Instant::now();
        for (n, (_, k)) in need.into_iter().enumerate() {
            // at least one is made each tick, so a view always gets some
            if n > 0 && started.elapsed() >= BORROWED_PER_TICK {
                break;
            }
            let c = borrowed_chunk(&self.cfg, &self.neighbour_chunks, k);
            self.borrowed.insert(k, c);
        }
        if self.borrowed.len() > BORROWED_MOST {
            let all = self.wanted_outside_all();
            self.trim_borrowed(BORROWED_MOST, &all);
        }
        // the made chunks with blocks, each view taking the ones it wants (`queue` skips what it
        // holds or has queued). A view is done once every chunk it wants is made; one the time ran
        // out before makes the view come round again next tick.
        let borrowed = &self.borrowed;
        let views = self.players.values_mut().filter_map(|p| p.interest.as_mut()).chain(self.watcher_interest.values_mut());
        for (i, entry) in views.zip(per_view) {
            let Some((_, _, keys)) = entry else { continue };
            let ready: Vec<ChunkKey> = keys.iter().copied().filter(|k| matches!(borrowed.get(k), Some(Some(_)))).collect();
            if !ready.is_empty() {
                i.queue(ready);
            }
            i.set_outside_done(keys.iter().all(|k| borrowed.contains_key(k)));
        }
    }

    /// The order each chunk is made in, from the nearest view that wants it (`front_first_key`):
    /// `views` are each a view's centre, its walking heading and the chunks it wants.
    pub(crate) fn nearest<'a>(views: impl Iterator<Item = (ChunkKey, Option<[f32; 2]>, &'a [ChunkKey])>) -> HashMap<ChunkKey, i64> {
        let mut near: HashMap<ChunkKey, i64> = HashMap::new();
        for (c, h, keys) in views {
            for k in keys {
                let d = front_first_key(c, h, *k);
                near.entry(*k).and_modify(|e| *e = (*e).min(d)).or_insert(d);
            }
        }
        near
    }

    /// A player's walking heading: the unit direction of its horizontal velocity, from a pose no more
    /// than `POSE_STALE` old (as `check_prepare` reads it), when it is faster than `STILL_BELOW_M`.
    /// None for a player standing still or with no fresh pose.
    pub(crate) fn walk_heading(&self, p: &Player, now: f64) -> Option<[f32; 2]> {
        match p.last_pose {
            Some((_, t)) if now - t <= POSE_STALE => {}
            _ => return None,
        }
        let [x, _, z] = p.velocity;
        let speed = (x * x + z * z).sqrt();
        if !speed.is_finite() || speed <= self.blocks(STILL_BELOW_M) {
            return None;
        }
        Some([x / speed, z / speed])
    }

    /// Every view's wanted chunks past the bounds, with the distance to the nearest view: the set a
    /// trim must keep. Walks every view, so it is only taken when the cap is passed.
    pub(crate) fn wanted_outside_all(&self) -> HashMap<ChunkKey, i64> {
        let bounds = self.cfg.bounds;
        let lists: Vec<(ChunkKey, Vec<ChunkKey>)> = self
            .players
            .values()
            .filter_map(|p| p.interest.as_ref())
            .chain(self.watcher_interest.values())
            .map(|i| (i.centre(), i.wanted_outside(bounds)))
            .collect();
        Self::nearest(lists.iter().map(|(c, keys)| (*c, None, keys.as_slice())))
    }

    /// Drops every borrowed chunk and its encoding: with no view, none is wanted.
    pub(crate) fn forget_borrowed(&mut self) {
        let mut encoded = self.encoded.borrow_mut();
        for (k, _) in self.borrowed.drain() {
            encoded.remove(&k);
        }
    }

    /// Drops the borrowed chunks no view wants (`wanted`: every view's chunks past the bounds, with
    /// their distances) until `most` are left, with their encodings; the farthest from every view go
    /// first. A wanted chunk is never dropped. A view that wants one again would make it again on
    /// every tick, and a queued key could be left with nothing to send. So above `most` only the
    /// unwanted go, and a cap below the wanted count drops what it can and no more.
    pub(crate) fn trim_borrowed(&mut self, most: usize, wanted: &HashMap<ChunkKey, i64>) {
        if self.borrowed.len() <= most {
            return;
        }
        let centres: Vec<ChunkKey> = self
            .players
            .values()
            .filter_map(|p| p.interest.as_ref())
            .chain(self.watcher_interest.values())
            .map(|i| i.centre())
            .collect();
        let mut unwanted: Vec<(i64, ChunkKey)> = self
            .borrowed
            .keys()
            .filter(|k| !wanted.contains_key(*k))
            .map(|k| (centres.iter().map(|c| interest::dist2(*k, *c)).min().unwrap_or(i64::MAX), *k))
            .collect();
        unwanted.sort_unstable();
        let drop = self.borrowed.len() - most;
        for (_, k) in unwanted.into_iter().rev().take(drop) {
            self.borrowed.remove(&k);
            self.encoded.borrow_mut().remove(&k);
        }
    }

    /// Chunks queued for those who stream by view, paced to each one's budget, then the far tiles
    /// (see [`WorldState::stream_far`]). Run every tick; edits and poses never wait behind these.
    pub(crate) fn stream_step(&mut self) {
        let dt = self.streamed_at.elapsed().as_secs_f64();
        self.streamed_at = Instant::now();
        let now = self.started.elapsed().as_secs_f64();
        self.want_step();
        self.stream_borrowed();
        let waiting = self.players.values().any(|p| p.interest.as_ref().is_some_and(|i| i.has_pending()))
            || self.watcher_interest.values().any(|i| i.has_pending());
        if waiting {
            self.stream_chunks(dt);
        }
        self.stream_far(dt, now);
    }

    /// The chunks part of [`WorldState::stream_step`].
    pub(crate) fn stream_chunks(&mut self, dt: f64) {
        // a chunk's size as last encoded, or a guess for one not encoded yet: a chunk of one block
        // throughout (buried rock, most of a view) is a few bytes, anything else is taken as 2 KB.
        // What was really sent (the chunk, its light and its states) is charged after, so the pace
        // follows the real bytes whatever the guess.
        let sizes: HashMap<ChunkKey, usize> = self.encoded.borrow().iter().map(|(k, (_, d))| (*k, d.len())).collect();
        let (world, borrowed) = (&self.world, &self.borrowed);
        let size = |k: ChunkKey| {
            sizes.get(&k).copied().unwrap_or_else(|| {
                let c = world.chunk(k).or_else(|| borrowed.get(&k).and_then(Option::as_ref));
                if c.is_some_and(|c| c.heap_bytes() == 0) { UNIFORM_CHUNK_BYTES } else { GUESSED_CHUNK_BYTES }
            })
        };
        // a chunk is up to three messages (its blocks, light and states): never more than the
        // connection's queue has room for, with room kept for edits, poses and voice
        let most = |tx: &mpsc::Sender<Message>| (tx.capacity().saturating_sub(QUEUE_KEEP) / 3).min(CHUNKS_PER_TICK);
        let mut out: Vec<ChunkSends> = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            if let Some(i) = p.interest.as_mut() {
                let keys = i.take_paced_most(dt, size, most(&p.tx));
                if !keys.is_empty() {
                    out.push((p.tx.clone(), *conn, false, keys.into_iter().map(|k| (k, size(k))).collect()));
                }
            }
        }
        for (conn, i) in self.watcher_interest.iter_mut() {
            let Some(tx) = self.watchers.get(conn) else { continue };
            let keys = i.take_paced_most(dt, size, most(tx));
            if !keys.is_empty() {
                out.push((tx.clone(), *conn, true, keys.into_iter().map(|k| (k, size(k))).collect()));
            }
        }
        let mut gone = Vec::new();
        for (tx, conn, watcher, keys) in out {
            // the bytes sent past what the pace was charged (or, negative, short of it)
            let mut extra = 0i64;
            for (k, charged) in keys {
                let light = self.chunk_light_message(k);
                let states = self.chunk_state_message(k);
                let Some(m) = self.chunk_message(k) else { continue };
                let sent = [Some(&m), light.as_ref(), states.as_ref()].into_iter().flatten().map(payload_len).sum::<usize>();
                extra += sent as i64 - charged as i64;
                if !Self::send_chunk(&tx, &m, light.as_ref(), states.as_ref()) {
                    gone.push(conn);
                    break;
                }
            }
            let interest = if watcher { self.watcher_interest.get_mut(&conn) } else { self.players.get_mut(&conn).and_then(|p| p.interest.as_mut()) };
            if let Some(i) = interest {
                i.charge(extra as f64);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }
}

/// The order borrowed ground is made in (`stream_borrowed`): a chunk's squared distance in chunks from
/// a view's centre, less `HEAD_BIAS` for each chunk it lies ahead along the view's heading (a unit
/// vector in x and z), so the ground a walker walks towards is made first. With no heading it is the
/// plain distance. Whole units, as the sort wants integers.
pub(crate) fn front_first_key(centre: ChunkKey, heading: Option<[f32; 2]>, k: ChunkKey) -> i64 {
    let d2 = interest::dist2(k, centre);
    let Some([hx, hz]) = heading else { return d2 };
    let ahead = (k.0[0] as f64 - centre.0[0] as f64) * hx as f64 + (k.0[2] as f64 - centre.0[2] as f64) * hz as f64;
    (d2 as f64 - HEAD_BIAS * ahead).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(x: i32, z: i32) -> ChunkKey {
        ChunkKey([x, 0, z])
    }

    #[test]
    fn front_first_east_heading_makes_the_chunks_ahead_first() {
        let centre = chunk(0, 0);
        let east = Some([1.0, 0.0]);
        // three chunks east of the walker before two chunks west of it
        assert!(front_first_key(centre, east, chunk(3, 0)) < front_first_key(centre, east, chunk(-2, 0)));
    }

    #[test]
    fn front_first_without_heading_is_plain_distance() {
        let centre = chunk(5, 5);
        let keys = [chunk(8, 5), chunk(5, 1), chunk(2, 2), chunk(6, 7), chunk(5, 5), chunk(-3, 9)];
        let mut by_score = keys.to_vec();
        by_score.sort_by_key(|k| (front_first_key(centre, None, *k), k.0));
        let mut by_distance = keys.to_vec();
        by_distance.sort_by_key(|k| (interest::dist2(*k, centre), k.0));
        assert_eq!(by_score, by_distance);
    }
}
