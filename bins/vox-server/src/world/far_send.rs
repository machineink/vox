//! Far tiles for each player: what to send, the bounds and caps, building a tile off the world thread (moved verbatim from world.rs, G2 B13; `crate::far` is the tile store itself).

use super::*;

impl WorldState {
    /// Far tiles for those who stream by view (docs/design/far-field-octree.md). Every held tile
    /// anyone wants is touched first, so eviction leaves it alone. Then at most one tile not yet
    /// held is built, the nearest to its player's view centre (a build over [`far::SLOW_BUILD`]
    /// skips the next tick). Then each one's paced share goes out. A connection that can't keep up
    /// is left, as with chunks.
    pub(crate) fn stream_far(&mut self, dt: f64, now: f64) {
        if self.players.values().all(|p| p.far.is_none()) && self.watcher_far.is_empty() {
            return;
        }
        let tick = self.far.next_tick();
        let chunk_y = chunk_y(self.cfg.bounds);
        // the mood layers of the tiles whose chars changed, before they are sent. `now` is the clock
        // `edit` (`now_secs`) and `take_paced` use: `started.elapsed()` in `stream_step`.
        self.far.flush_mood(&self.world, chunk_y.clone(), &self.cfg.far_classes, now);
        for f in self.players.values().filter_map(|p| p.far.as_ref()).chain(self.watcher_far.values()) {
            f.touch_held(&mut self.far, tick);
        }
        if self.far.may_build() {
            let picked = {
                let interests: Vec<&FarInterest> =
                    self.players.values().filter_map(|p| p.far.as_ref()).chain(self.watcher_far.values()).collect();
                // the tie-break starts at a different player each tick
                far::pick_build(&interests, &self.far, tick as usize, now).map(|key| {
                    let mates = far::column_mates(&interests, &self.far, key, now);
                    // the distances are only needed for the planet caps (`make_room_under`, `make_room_remote`)
                    let dists = if self.far_held_cap().is_some() {
                        far::wanted_dists(&interests)
                    } else {
                        std::collections::HashMap::new()
                    };
                    (key, mates, dists)
                })
            };
            if let Some((key, mut mates, dists)) = picked {
                // on a planet world the held tiles are capped; a build with no room waits until the view moves
                let via_thread = self.far_events.is_some() && self.far_tile_is_remote(key);
                let room = match self.far_held_cap() {
                    None => true,
                    Some(_) if via_thread => self.far.make_room_remote(far::MAX_REMOTE_BYTES, key, &mut mates, &dists),
                    Some(cap) => self.far.make_room_under(cap, key, &mut mates, &dists),
                };
                if room {
                    if via_thread {
                        // past the world's own bounds: built on a thread, a few at once in the process. A
                        // tile not started now is still not held, so it is picked again next tick
                        self.start_far_build(key, mates, now);
                    } else {
                        let started = Instant::now();
                        let built = self.far.ensure(
                            key,
                            |k| self.world.chunk(k),
                            chunk_y.clone(),
                            &self.cfg.far_classes,
                            tick,
                        );
                        if built {
                            self.far.build_mood(key, &self.world, chunk_y.clone(), &self.cfg.far_classes);
                        }
                        self.far.note_build(started.elapsed());
                    }
                }
            }
        }
        let mut gone = Vec::new();
        for (conn, p) in self.players.iter_mut() {
            let Some(f) = p.far.as_mut() else { continue };
            let tiles = f.take_paced(dt, now, &mut self.far);
            if !Self::send_tiles(&p.tx, tiles) {
                gone.push(*conn);
            }
        }
        for (conn, f) in self.watcher_far.iter_mut() {
            let Some(tx) = self.watchers.get(conn) else { continue };
            let tiles = f.take_paced(dt, now, &mut self.far);
            if !Self::send_tiles(tx, tiles) {
                gone.push(*conn);
            }
        }
        for conn in gone {
            self.leave(conn);
        }
    }

    /// The bounds far tiles are worked out in (`far::FarInterest`). On a planet tile they reach over
    /// the map round it (ADR 0008 decision 6): the planet wraps east to west, so any x is ground, and
    /// north and south are the map's edges, in this tile's blocks (its own bounds are -512..512 round
    /// its centre, see `planet_ground`). Other worlds keep their bounds.
    pub(crate) fn far_bounds(&self) -> Bounds {
        let Some(t) = self.cfg.tile.as_ref().filter(|t| t.planet.is_some()) else { return self.cfg.bounds };
        let (north, south) = planet_rows(t.size, t.at);
        Bounds { lo: [-(1 << 20), self.cfg.bounds.lo[1], north], hi: [1 << 20, self.cfg.bounds.hi[1], south] }
    }

    /// The most tree-held far tiles at once on a planet world (`far::MAX_HELD_PLANET_TILES`); None on
    /// other worlds. The remote tiles of a planet world are capped by bytes (`far::MAX_REMOTE_BYTES`).
    pub(crate) fn far_held_cap(&self) -> Option<usize> {
        self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()).then_some(far::MAX_HELD_PLANET_TILES)
    }

    /// The distance of each far tile the players and watchers want to their nearest (`far::wanted_dists`).
    pub(crate) fn far_dists(&self) -> std::collections::HashMap<TileKey, i64> {
        let interests: Vec<&FarInterest> =
            self.players.values().filter_map(|p| p.far.as_ref()).chain(self.watcher_far.values()).collect();
        far::wanted_dists(&interests)
    }

    /// Whether far tile `key` reaches past the world's own bounds on a planet tile. Its ground is then
    /// not all in the world's chunks, so it is built off the world thread (`start_far_build`).
    pub(crate) fn far_tile_is_remote(&self, key: TileKey) -> bool {
        if !self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some()) {
            return false;
        }
        let b = self.cfg.bounds;
        let lo = vox_core::octree::tile_origin(key).map(i64::from);
        let hi = lo.map(|v| v + i64::from(vox_core::octree::TILE_BLOCKS));
        (0..3).any(|i| lo[i] < i64::from(b.lo[i]) || hi[i] > i64::from(b.hi[i]))
    }

    /// Starts the far tiles `key` and `mates` (the others in its (x, z) column that are wanted; see
    /// `far::column_mates`) on one thread, if they are past the world's own bounds (`far_tile_is_remote`).
    /// Tiles that are empty for sure are inserted here, empty, and not built. The world's chunks inside
    /// the job's box are cloned before the thread starts: where the world holds a chunk it is the
    /// ground, and where it holds none the chunk is air. The rest is made on the thread from the planet
    /// (`build_far_column`), and each tile comes back as `Event::FarBuilt`. An edit made after the clone
    /// is caught by `FarField::edit`, which drops that tile's build. A held remote tile due a rebuild is
    /// built the same way, and its result replaces the bytes it holds (`FarField::insert_remote`). Takes a
    /// process-wide build slot (`far::BuildSlot`); with none free nothing is started, and the tile is picked
    /// again later.
    pub(crate) fn start_far_build(&mut self, key: TileKey, mates: Vec<TileKey>, now: f64) {
        let Some(tile) = self.cfg.tile.clone() else { return };
        let Some(planet) = tile.planet.clone() else { return };
        let Some(events) = self.far_events.clone() else { return };
        let bounds = self.cfg.bounds;
        let mut keys = vec![key];
        keys.extend(mates.into_iter().filter(|k| self.far_tile_is_remote(*k)));
        let (empty, keys): (Vec<TileKey>, Vec<TileKey>) =
            keys.into_iter().partition(|k| far_tile_is_empty(&planet, tile.at, bounds, *k));
        let tick = self.far.current_tick();
        for k in empty {
            self.far.insert_built(k, vox_core::octree::Tile::new(k), tick);
        }
        if keys.is_empty() {
            return;
        }
        let Some(slot) = far::BuildSlot::take() else { return };

        let scratch = column_scratch(&planet, tile.at, &keys, bounds);
        let size = vox_core::world::CHUNK;
        let inside = |ck: ChunkKey| {
            (0..3).all(|i| {
                let v = ck.0[i] * size;
                v >= bounds.lo[i] && v + size <= bounds.hi[i]
            })
        };
        let (c0, c1) = (scratch.lo.map(|v| v.div_euclid(size)), scratch.hi.map(|v| v.div_euclid(size)));
        // only the chunks the world holds are cloned (an absent one is air, see `FarJob::own`). A planet's
        // box can have far more keys than the world has chunks, so the world's chunks are walked when there
        // are fewer than the box's keys: a hash lookup for each empty key would cost more than that walk.
        let box_keys: i64 = (0..3).map(|i| (i64::from(c1[i]) - i64::from(c0[i])).max(0)).product();
        let mut own = Vec::new();
        if box_keys <= self.world.chunk_count() as i64 {
            for x in c0[0]..c1[0] {
                for y in c0[1]..c1[1] {
                    for z in c0[2]..c1[2] {
                        let ck = ChunkKey([x, y, z]);
                        if let Some(c) = self.world.chunk(ck).filter(|_| inside(ck)) {
                            own.push((ck, c.clone()));
                        }
                    }
                }
            }
        } else {
            for ck in self.world.chunk_keys() {
                let in_box = (0..3).all(|i| ck.0[i] >= c0[i] && ck.0[i] < c1[i]);
                if let Some(c) = self.world.chunk(ck).filter(|_| in_box && inside(ck)) {
                    own.push((ck, c.clone()));
                }
            }
        }
        for &k in &keys {
            self.far.begin_build(k);
        }
        // a tile whose ground may hold edits (the world's own stored chunks in its box, or a neighbour's
        // edited chunks) is built by this world and never cached (`far::CacheKey::new`)
        let edited: Vec<ChunkKey> = own.iter().map(|(k, _)| *k).chain(self.neighbour_chunks.keys().copied()).collect();
        let cache: Vec<Option<(far::FarCache, far::CacheKey)>> = keys
            .iter()
            .map(|&k| {
                let shared = self.cfg.far_cache.as_ref()?;
                let ck = far::CacheKey::new(planet.seed, planet.size, self.far_id, tile.at, k, edited.iter().copied())?;
                Some((shared.clone(), ck))
            })
            .collect();
        let job = FarJob {
            column: [key[0], key[2]],
            keys: keys.clone(),
            planet,
            at: tile.at,
            scratch,
            own,
            places: self.cfg.places.clone(),
            palette: self.cfg.palette.clone(),
            classes: self.cfg.far_classes.clone(),
            chunk_y: chunk_y(bounds),
            cache,
        };
        let spawned = std::thread::Builder::new().name(format!("far-{}", self.cfg.name)).spawn(move || {
            // the slot is given back when this closure ends, however it ends
            let _slot = slot;
            let keys = job.keys.clone();
            let mut sent = 0;
            // a panic is caught, so each tile not made is reported and backs off rather than being left in flight
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                build_far_column(job, |key, made| {
                    sent += 1;
                    // the world has stopped when this fails, and nothing is left to hold the tile
                    let _ = events.blocking_send(Event::FarBuilt { key, made: Some(made) });
                })
            }));
            if ran.is_err() {
                for &key in &keys[sent..] {
                    let _ = events.blocking_send(Event::FarBuilt { key, made: None });
                }
            }
        });
        if let Err(err) = spawned {
            tracing::warn!("far tile {key:?}: couldn't start its build: {err}");
            for k in keys {
                self.far.build_failed(k, now);
            }
        }
    }

    /// One take of far tiles, in order. False if the connection couldn't keep up.
    pub(crate) fn send_tiles(tx: &mpsc::Sender<Message>, tiles: Vec<(TileKey, u8, Vec<u8>)>) -> bool {
        tiles.into_iter().all(|(key, depth, bytes)| Self::send_to(tx, &ToClient::FarTile { key, depth, bytes }))
    }
}
