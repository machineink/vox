//! The sim tick: fire, water, wet, decay, snow, circuits, reactions, lightning and the weather sent (moved verbatim from world.rs, G2).

use super::*;

impl WorldState {
    /// Set a cell's state (fire's burning, char, snow, a plant's char) and queue the change for
    /// the players who see its chunk. False, with nothing changed, when the value is already that,
    /// when the cell is air, or when the chunk is full (see `ChunkStates::set`).
    ///
    /// Rule: states exist only on non-air blocks. A plant's char and its snow sit on the ground
    /// block under the plant's root, never on the air above it (docs/design/block-state.md §2).
    pub(crate) fn set_cell_state(&mut self, c: vox_core::world::Cell, kind: Kind, value: u16) -> bool {
        if self.world.get(c) == 0 || self.world.state(c, kind) == value {
            return false;
        }
        if self.world.set_state(c, kind, value).is_err() {
            return false;
        }
        self.state_dirty.insert(ChunkKey::of(c));
        // a key queued twice stays one key: the tick sends the value the state has then
        self.pending_states.insert((c, kind as u8));
        // a char is drawn on far tiles as a mood layer (char-decay-and-far-state.md, decision 4)
        if kind == Kind::Char {
            self.far.note_mood(c);
        }
        // a state change can start a reaction here or next to it (block-catalogue.md §9)
        self.reactions.wake(c);
        true
    }

    /// The fire's tick, run by the world thread on every `Tick` before the states go out. Each
    /// `sim::TICK_MS` of wall clock is one sim tick, at most four in a row, so a stall catches up
    /// over a few ticks rather than in one burst. Fire runs only while something burns, and snow
    /// (`snow_one`) and water (`water_one`) run on every tick they are on: each reads the weather.
    /// Char decay (`decay_one`) runs on every tick, with or without weather, as a burnt plant grows
    /// back with no weather at all.
    /// With all of them off nothing runs.
    ///
    /// Determinism: the rules are integers over the tick, the cell and the seed. The weather is
    /// floats, sampled once per chunk per tick and quantised by `Env::from_air`, so the guarantee
    /// is that the rules give the same changes for the same Env sequence (`sim::tests`), and two
    /// servers agree while they see the same weather.
    pub(crate) fn sim_step(&mut self) {
        self.encounters_step();
        // the drops' step (`drops.rs`) rides this clock, so it keeps running while anything lies on the floor
        if !self.cfg.fire && !self.cfg.snow && !self.cfg.wet && !self.cfg.decay && !self.cfg.circuits && !self.cfg.reactions && !self.cfg.water && self.drops.is_idle() {
            // an idle world keeps its clock current, so the next drop's holds are not eaten by catch-up
            self.sim_at = Instant::now();
            return;
        }
        let tick = Duration::from_millis(sim::TICK_MS);
        let (due, paid) = sim_ticks_due(self.sim_at.elapsed());
        self.sim_at += paid;
        // still behind after the catch-up: those ticks are not owed, so the clock starts over
        if self.sim_at.elapsed() >= tick {
            self.sim_at = Instant::now();
        }
        self.sim_run(due);
    }

    /// Puts out every fire: the `Burning` states are cleared (and sent) and the fire set emptied.
    /// Used when a world's settings switch fire off while things burn.
    fn put_out_fires(&mut self) {
        let mut burning = Vec::new();
        for k in self.world.state_chunks() {
            let Some(states) = self.world.states(k) else { continue };
            burning.extend(states.iter().filter(|(_, kind, v)| *kind == Kind::Burning && *v != 0).map(|(idx, _, _)| cell_at(k, idx)));
        }
        for cell in burning {
            self.set_cell_state(cell, Kind::Burning, 0);
        }
        self.fire = sim::Fire::new();
    }

    /// `ticks` sim ticks, without the clock: `sim_step` calls this, and the tests drive it.
    ///
    /// The optional steps (lightning, fire, snow, wetness, decay, water) are skipped while the tick
    /// governor sheds them (`governor`) and while a world's settings switch them off (`Switches`).
    /// The circuits, the reactions and the drops are never skipped: levers and doors must keep
    /// working under load. A skipped tick still counts, so the clock and the dice stay in step.
    pub(crate) fn sim_run(&mut self, ticks: u32) {
        let sw = sim_switches(&self.applied);
        let shed = self.governor.shedding();
        // a fire switched off is put out, as `--fire off` puts out the saved ones at open: left burning
        // and never stepped it would burn forever. A shed fire only waits, so this is not for `shed`.
        if !sw.fire && !self.fire.is_empty() {
            self.put_out_fires();
        }
        let fire = sw.fire && !shed;
        let weather = sw.weather && !shed;
        for _ in 0..ticks {
            self.sim_tick += 1;
            let tick = self.sim_tick;
            // lightning is rolled before the fire's tick, so a strike that lights a block is stepped
            // the same tick it is lit
            // lightning reads the weather's clock, which stops with the weather switch
            if self.cfg.fire && fire && weather {
                self.lightning_one(tick);
            }
            if fire && !self.fire.is_empty() {
                self.sim_one(tick);
            }
            if self.cfg.snow && weather {
                self.snow_one(tick);
            }
            if self.cfg.wet && weather {
                self.wet_one(tick);
            }
            if self.cfg.decay && !shed {
                self.decay_one(tick);
            }
            if self.cfg.water && sw.water && !shed {
                self.water_one(tick);
            }
            if self.cfg.circuits {
                self.circuit_one(tick);
            }
            // after the circuits, so a charge set this tick can light a cell in the same tick
            if self.cfg.reactions {
                self.reaction_one(tick);
            }
            self.drops_step();
        }
    }

    /// The awake sets from the world as it is now, for a world that has just been opened or restored:
    /// neither keeps one, so the reactions waiting on their rolls would otherwise stop (see
    /// `Reactions::rebuild`), and the flowing water would stand still (`water::Water::rebuild`; open
    /// and a restore both come through here). With reactions off nothing runs, so the set stays empty.
    /// A planet's tile reads water only in its edited chunks (`edited_chunks`): its generated sea is
    /// inert until an edit wakes it (water.md section 5), and reading all of it took minutes.
    pub(crate) fn rebuild_reactions(&mut self) -> Result<(), String> {
        self.water = water::Water::default();
        self.water_rain_from = None;
        if self.cfg.water {
            let planet = self.cfg.tile.as_ref().is_some_and(|t| t.planet.is_some());
            let edited: Option<HashSet<ChunkKey>> = if planet { Some(self.edited_chunks()?.into_iter().collect()) } else { None };
            self.water.rebuild(&self.world, &self.rules, &|k| edited.as_ref().is_none_or(|e| e.contains(&k)));
        }
        if !self.cfg.reactions {
            self.reactions = reactions::Reactions::default();
            return Ok(());
        }
        let view = reactions::View { world: &self.world, palette: &self.cfg.palette, rules: &self.rules, table: &self.reaction_table };
        self.reactions.rebuild(&view);
        Ok(())
    }

    /// The reactions' tick (docs/design/block-catalogue.md §9), after the circuits. `Reactions::step`
    /// decides the awake cells from the world as it is now; the changes are applied here. A block
    /// change is an ordinary edit under `REACTION_PLAYER` (logged as "reaction"), as fire's and the
    /// circuit's are; a state is set as a state. A block change is refused inside a claimed plot, and
    /// a reaction lights a cell only when `--fire` is on and the plot allows it; both use the plot
    /// rule with no igniter (`may_burn`). A state change is not gated. A world with no awake cell
    /// does no work.
    pub(super) fn reaction_one(&mut self, tick: u64) {
        if self.reactions.is_empty() {
            return;
        }
        let fire_on = self.cfg.fire && sim_switches(&self.applied).fire;
        let changes = {
            let view = reactions::View { world: &self.world, palette: &self.cfg.palette, rules: &self.rules, table: &self.reaction_table };
            let plots = &self.plots;
            let ignite = |c: [i32; 3]| fire_on && may_burn(plots, c, None);
            let change = |c: [i32; 3]| may_burn(plots, c, None);
            let gate = reactions::Gate { ignite: &ignite, change: &change };
            self.reactions.step(&view, &mut self.fire, tick, self.sim_seed, self.cfg.reaction_cap, &gate)
        };
        let mut applied = Vec::new();
        let mut burnt = Vec::new();
        // block changes per chunk: a chunk changed by more than BULK_CHUNK goes out whole, below
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        for change in changes {
            match change {
                reactions::Change::Block { cell, block } => {
                    let key = ChunkKey::of(cell);
                    // a block change clears the cell's states (`World::set`); wetness goes on with the
                    // block when the new one can hold it, so a dirt top that turns to mud stays wet
                    let wet = self.world.state(cell, Kind::Wet);
                    let Ok(old) = self.world.edit(cell, block) else { continue };
                    if wet > 0 && block != 0 && self.rules.soak_hold(block) > 0 {
                        self.set_cell_state(cell, Kind::Wet, wet);
                    }
                    self.flora.invalidate_column(cell[0], cell[2]);
                    self.seq += 1;
                    self.log.push((self.seq, now_unix(), "reaction".into(), None, cell, old, block));
                    self.dirty.insert(key);
                    self.light_queue_edit(cell);
                    let now_secs = self.started.elapsed().as_secs_f64();
                    self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
                    self.snap_changed.insert(vox_format::zone_of(key));
                    self.reactions.wake(cell);
                    self.water_wake(cell);
                    *per_chunk.entry(key).or_default() += 1;
                    // a block that became air may have been holding a prop up, as a burnt one may
                    if block == 0 && old != 0 {
                        burnt.push(cell);
                    }
                    applied.push(Applied { seq: self.seq, player: wire::REACTION_PLAYER, id: 0, cell, block });
                }
                // a refused state (a full chunk) is not lost: its cell stays awake while its condition holds
                reactions::Change::State { cell, kind, value } => {
                    self.set_cell_state(cell, kind, value);
                }
                reactions::Change::Ignite { cell, value } => {
                    if !self.kindle(cell, value) {
                        self.fire.forget(cell);
                    }
                }
            }
        }
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = applied.into_iter().filter(|a| !bulk.contains(&ChunkKey::of(a.cell))).collect();
        for part in applied.chunks(FIRE_EDITS_PER_MESSAGE) {
            self.broadcast_edits(part.to_vec());
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
        if !burnt.is_empty() {
            self.drop_unsupported("reaction", None, burnt);
        }
    }

    /// A block changed at `c` (a player's, a script's, a reaction's, fire's or a circuit's edit): the
    /// water wakes the cell and its six faces (`water::Water::wake`). With `--water off` nothing is kept.
    pub(super) fn water_wake(&mut self, c: Cell) {
        if self.cfg.water {
            self.water.wake(c);
        }
    }

    /// The water's tick (docs/design/water.md, sections 4 to 6): two passes of the flow over the awake
    /// cells (`water::Water::step`), applied as edits under `WATER_PLAYER`. Not logged to the `edits`
    /// table: the chunks are the saved state. The weather is read once a tick at the world's centre,
    /// as one `Env` a tick, even when no water is awake: rain must be seen to start. Rain rescans the
    /// chunks holding flowing water when it starts, and every 120 ticks while it lasts, so settled
    /// pools take it (section 6).
    pub(super) fn water_one(&mut self, tick: u64) {
        let env = {
            let b = self.world.bounds;
            let centre = [0, 1, 2].map(|i| b.lo[i].saturating_add(b.hi[i]) / 2);
            env_at(self.weather.as_ref(), self.sim_env_override, ChunkKey::of(centre), self.cfg.block_size)
        };
        let raining = env.rain_tenths > 0 && !env.snowing;
        if !raining {
            self.water_rain_from = None;
        } else if self.water_rain_from.is_none_or(|t| tick.saturating_sub(t) >= 120) {
            self.water.queue_flowing(&self.world, &self.rules);
            self.water_rain_from = Some(tick);
        }
        self.water.rescan(&self.world, &self.rules);
        if self.water.is_empty() {
            return;
        }
        self.sim_expose.clear();
        let caps = water::Caps { cells: self.cfg.water_cap, changes: self.cfg.water_changes };
        let changes = {
            let world = &self.world;
            let expose = std::cell::RefCell::new(&mut self.sim_expose);
            let exposed = |c: Cell| sim::exposed_in(world, c, &mut expose.borrow_mut());
            // the plot wall (docs/design/water.md, section 4): water does not flow from outside a
            // plot into it. A plot's own water, and water out of it, flow; this is not `may_burn`
            let plots = &self.plots;
            let enter = |from: Cell, to: Cell| !plots.iter().any(|pl| pl.holds(to) && !pl.holds(from));
            self.water.step(world, &self.rules, tick, self.sim_seed, env, &exposed, &enter, caps)
        };
        let mut applied = Vec::new();
        // block changes per chunk: a chunk changed by more than WATER_BULK_CHUNK goes out whole, below
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        for (cell, block) in changes {
            let key = ChunkKey::of(cell);
            let Ok(_) = self.world.edit(cell, block) else { continue };
            self.flora.invalidate_column(cell[0], cell[2]);
            self.seq += 1;
            // as fire's changes: a changed cell may start a reaction beside it
            self.reactions.wake(cell);
            self.mark_dirty(key);
            self.light_queue_edit(cell);
            let now_secs = self.started.elapsed().as_secs_f64();
            self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
            self.snap_changed.insert(vox_format::zone_of(key));
            *per_chunk.entry(key).or_default() += 1;
            applied.push(Applied { seq: self.seq, player: wire::WATER_PLAYER, id: 0, cell, block });
        }
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > WATER_BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = applied.into_iter().filter(|a| !bulk.contains(&ChunkKey::of(a.cell))).collect();
        for part in applied.chunks(FIRE_EDITS_PER_MESSAGE) {
            self.broadcast_edits(part.to_vec());
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
    }

    /// One tick of fire: `Fire::step` decides every change from the world as it is at the start
    /// of the tick, then the changes are applied in the order it returns. Block changes are
    /// ordinary edits made by the fire (logged as "fire", sent as `FIRE_PLAYER`) at the end of
    /// the tick: as `Edits`, or a chunk whole when it changed by more than `BULK_CHUNK`.
    pub(super) fn sim_one(&mut self, tick: u64) {
        self.sim_expose.clear();
        let changes = {
            let world = &self.world;
            let weather = self.weather.as_ref();
            let (over, block_size) = (self.sim_env_override, self.cfg.block_size);
            let mut env = |k: ChunkKey| env_at(weather, over, k, block_size);
            let expose = &mut self.sim_expose;
            let mut exposed = |c: [i32; 3]| sim::exposed_in(world, c, expose);
            let plots = &self.plots;
            let may = |c: [i32; 3], account: Option<u64>| may_burn(plots, c, account);
            // the two plant closures share the flora cache, so the cell is borrowed for both. A
            // tick's answer for a cell is kept for the rest of the tick: the world does not change
            // while the tick decides (its changes are applied after).
            let flora = std::cell::RefCell::new(&mut self.flora);
            let palette = &self.cfg.palette;
            let skips = self.rules.root_skips();
            type Near = Vec<([i32; 3], Option<sim::Burn>)>;
            let mut near_memo: HashMap<[i32; 3], Near> = HashMap::new();
            let mut plants_near = |c: [i32; 3]| -> Near {
                if let Some(v) = near_memo.get(&c) {
                    return v.clone();
                }
                let anchors = flora.borrow_mut().plants_touching(c, world, palette, &skips);
                let v: Near = anchors
                    .into_iter()
                    .map(|a| {
                        let burn = flora.borrow_mut().plant_at_anchor(a, world, palette, &skips).and_then(|p| sim::plant_burn(p.species));
                        (a, burn)
                    })
                    .collect();
                near_memo.insert(c, v.clone());
                v
            };
            let mut plant_cells = |a: [i32; 3]| -> Option<(sim::Burn, std::sync::Arc<[[i32; 3]]>)> {
                let mut f = flora.borrow_mut();
                let p = f.plant_at_anchor(a, world, palette, &skips)?;
                Some((sim::plant_burn(p.species)?, p.cells.clone()))
            };
            self.fire.step(world, &self.rules, tick, self.sim_seed, self.cfg.fire_cap, &mut env, &mut exposed, &may, &mut plants_near, &mut plant_cells)
        };
        // the igniters of the blocks this tick's burnouts take to air: `step` has forgotten them
        let mut burnt_by: HashMap<[i32; 3], Option<u64>> = self.fire.take_burnt_air().into_iter().collect();
        let mut applied = Vec::new();
        let mut burnt = Vec::new();
        let mut refused = 0usize;
        // block changes per chunk: a chunk changed by more than BULK_CHUNK goes out whole, below
        let mut per_chunk: HashMap<ChunkKey, usize> = HashMap::new();
        for change in changes {
            match change {
                sim::Change::Burning { cell, value } => {
                    // refused (a full chunk): the fire is not kept either, so it is not burning
                    if !self.kindle(cell, value) {
                        self.fire.forget(cell);
                        refused += 1;
                    }
                }
                sim::Change::Char { cell, value } => {
                    if !self.set_cell_state(cell, Kind::Char, u16::from(value)) {
                        refused += 1;
                    }
                }
                sim::Change::PlantChar { cell, value } => {
                    if !self.set_cell_state(cell, Kind::PlantChar, u16::from(value)) {
                        refused += 1;
                    }
                }
                sim::Change::Clear { cell } => {
                    self.set_cell_state(cell, Kind::Burning, 0);
                }
                sim::Change::Block { cell, block } => {
                    let key = ChunkKey::of(cell);
                    let Ok(old) = self.world.edit(cell, block) else {
                        refused += 1;
                        continue;
                    };
                    // a fire that burns out takes back what its igniter added there: burning the
                    // leaves a player placed counts as breaking them. Fire lit by nobody charges nobody.
                    if let Some(Some(a)) = burnt_by.remove(&cell) {
                        self.net.count(a, old, block);
                    }
                    self.flora.invalidate_column(cell[0], cell[2]);
                    self.seq += 1;
                    self.log.push((self.seq, now_unix(), "fire".into(), None, cell, old, block));
                    self.reactions.wake(cell);
                    self.water_wake(cell);
                    self.mark_dirty(key);
                    self.light_queue_edit(cell);
                    let now_secs = self.started.elapsed().as_secs_f64();
                    self.far.edit(cell, |c| self.world.get(c), &self.cfg.far_classes, now_secs);
                    self.snap_changed.insert(vox_format::zone_of(key));
                    *per_chunk.entry(key).or_default() += 1;
                    if old != 0 {
                        burnt.push(cell);
                    }
                    applied.push(Applied { seq: self.seq, player: wire::FIRE_PLAYER, id: 0, cell, block });
                }
            }
        }
        // at most every 120 ticks (a minute): a full chunk would otherwise log every tick
        if refused > 0 && tick.saturating_sub(self.sim_logged_at) >= 120 {
            self.sim_logged_at = tick;
            tracing::warn!("{}: fire: {refused} change(s) refused at tick {tick} (a full chunk, or a block that would not change)", self.cfg.name);
        }
        // as a build does (`build_step`): a chunk changed by more than BULK_CHUNK goes out whole,
        // with its states; the rest go out as Edits, in order
        let bulk: HashSet<ChunkKey> = per_chunk.iter().filter(|(_, n)| **n > BULK_CHUNK).map(|(k, _)| *k).collect();
        let applied: Vec<Applied> = applied.into_iter().filter(|a| !bulk.contains(&ChunkKey::of(a.cell))).collect();
        for part in applied.chunks(FIRE_EDITS_PER_MESSAGE) {
            self.broadcast_edits(part.to_vec());
        }
        let mut whole: Vec<ChunkKey> = bulk.into_iter().collect();
        whole.sort();
        for key in whole {
            self.broadcast_chunk(key);
        }
        // what fire burnt away may have been holding a prop up, as a player's edit may
        if !burnt.is_empty() {
            self.drop_unsupported("fire", None, burnt);
        }
    }

    /// The wetness's tick (docs/design/block-state.md §4): the sweep reads the same chunks as the
    /// snow sweep (wet.rs) and returns the wetness values that changed, applied as `Wet` states. As
    /// snow, a world with no weather has none to make or dry.
    pub(super) fn wet_one(&mut self, tick: u64) {
        if self.weather.is_none() && self.sim_env_override.is_none() {
            return;
        }
        self.sim_expose.clear();
        let changes = {
            let world = &self.world;
            let weather = self.weather.as_ref();
            let (over, block_size) = (self.sim_env_override, self.cfg.block_size);
            let mut env = |k: ChunkKey| env_at(weather, over, k, block_size);
            let expose = &mut self.sim_expose;
            let mut exposed = |c: vox_core::world::Cell| sim::exposed_in(world, c, expose);
            self.wet.step(world, &self.rules, tick, self.sim_seed, &mut env, &mut exposed)
        };
        // wetness the sweep held back (a chunk past its wet limit), then the states a full chunk refuses
        let mut refused = self.wet.take_refused();
        for (cell, value) in changes {
            // a full chunk refuses its new wetness: the cell keeps what it had, and the sweep tries
            // again on its next read of the chunk
            if !self.set_cell_state(cell, Kind::Wet, value) {
                refused += 1;
            }
        }
        self.wet_refused += refused;
        if refused > 0 && tick.saturating_sub(self.wet_logged_at) >= 120 {
            self.wet_logged_at = tick;
            tracing::warn!("{}: wet: {refused} change(s) refused at tick {tick} (a full chunk)", self.cfg.name);
        }
    }

    /// The char decay's tick (docs/design/char-decay-and-far-state.md, C1 to C2): the sweep reads
    /// the chunks as the snow and wet sweeps do and returns the new `PlantChar` value of each burnt
    /// plant that changed. A value of 0 removes the state. Unlike snow and wetness this runs
    /// without weather, as a burnt plant grows back in a world with none.
    pub(super) fn decay_one(&mut self, tick: u64) {
        for (cell, value) in self.decay.step(&self.world, tick, self.sim_seed) {
            // a full chunk refuses its value: the cell keeps what it had, and the passes this read
            // counted are not kept (a refused value is not retried before the chunk's next read)
            self.set_cell_state(cell, Kind::PlantChar, value);
        }
    }

    /// The circuit's tick (docs/design/block-catalogue.md §8), after wetness. The solver reads the
    /// blocks, their wetness and their charge as they are now, and its changes are applied as
    /// `Charged` states. A sink that is a door panel opens while its grid holds charge and shuts
    /// when it does not, by edits under `CIRCUIT_PLAYER`. A world with no circuit part in its
    /// palette has nothing to solve.
    ///
    /// Before the solve, the parts that read the world are settled, so a change counts in the same
    /// tick: a pressed button that is due goes up, a plate goes down while a player's feet are on it
    /// (`works::stands_on`) and up when none are, and a sensor is listed while a player is within
    /// `works::near_sensor`. Everything depends on the players' last poses and the tick only.
    pub(super) fn circuit_one(&mut self, tick: u64) {
        if self.circuit_scan.is_empty() {
            return;
        }
        let CircuitScan { mut sources, sinks, plates, buttons, sensors } = self.circuit_parts();
        let mut applied = Vec::new();
        let mut released: HashSet<[i32; 3]> = HashSet::new();
        // a timer is kept only while its button is still pressed; a pressed button with none (a
        // world just opened) is released next tick
        self.button_timers.retain(|c, _| buttons.binary_search_by_key(c, |b| b.0).is_ok());
        for &(c, up) in &buttons {
            let due = *self.button_timers.entry(c).or_insert(tick + works::BUTTON_TICKS - 1);
            if due > tick {
                continue;
            }
            self.button_timers.remove(&c);
            if let Some(a) = self.circuit_swap(c, up) {
                applied.push(a);
                released.insert(c);
            }
        }
        // a witness presses nothing: its feet are not on a plate (witness.md section 3)
        let feet: Vec<[f32; 3]> = self.players.values().filter(|p| !p.witness).filter_map(|p| p.at).collect();
        for &(c, pressed, other) in &plates {
            let down = feet.iter().any(|f| works::stands_on(*f, c));
            if down == pressed {
                continue;
            }
            if let Some(a) = self.circuit_swap(c, other) {
                applied.push(a);
                if down {
                    sources.push(c);
                } else {
                    released.insert(c);
                }
            }
        }
        if !released.is_empty() {
            sources.retain(|c| !released.contains(c));
        }
        sources.extend(sensors.into_iter().filter(|c| feet.iter().any(|f| works::near_sensor(*f, *c))));
        let changes = circuit::solve(&CircuitView { world: &self.world }, &self.circuit_rules, &sources, tick, &mut self.circuit_timers);
        // The cap bounds the charges set this tick; clears always go, so no charge outlives its
        // source. A charge over the cap stays in the solver's reach, so the next tick sets it.
        let cap = self.cfg.circuit_cap;
        let mut charges = 0usize;
        let mut refused = 0usize;
        for change in changes {
            match change {
                circuit::Change::Charge { cell, strength } => {
                    if charges == cap {
                        continue;
                    }
                    charges += 1;
                    // a full chunk refuses the state: this cell stays uncharged (cells past it in another
                    // chunk can still charge); the solver offers it again
                    if !self.set_cell_state(cell, Kind::Charged, strength) {
                        refused += 1;
                    }
                }
                circuit::Change::Clear { cell } => {
                    self.set_cell_state(cell, Kind::Charged, 0);
                }
            }
        }
        if refused > 0 {
            self.circuit_refused += refused;
            if !self.circuit_noted {
                self.circuit_noted = true;
                tracing::warn!("{}: circuits: a charge was refused at tick {tick} (a full chunk); further refusals are not logged", self.cfg.name);
            }
        }
        // A door is one grid: it is open while any sink in it is charged. Each grid is done once.
        let mut done: HashSet<[i32; 3]> = HashSet::new();
        for &sink in &sinks {
            if done.contains(&sink) {
                continue;
            }
            let grid = works::door_grid(sink, |c| self.block_name(c));
            let open = sinks.iter().any(|s| grid.contains(s) && self.world.state(*s, Kind::Charged) > 0);
            for c in grid {
                done.insert(c);
                let Some(to) = self.block_name(c).and_then(|n| works::set_open(n, open)) else {
                    continue;
                };
                let Some(id) = self.cfg.palette.iter().position(|p| *p == to).and_then(|i| u16::try_from(i + 1).ok()) else {
                    continue;
                };
                if id == self.world.get(c) {
                    continue;
                }
                // the swap clears the cell's states; its charge is the solver's, so it is set again
                let charged = self.world.state(c, Kind::Charged);
                if let Some(a) = self.circuit_swap(c, id) {
                    applied.push(a);
                    if charged > 0 {
                        self.set_cell_state(c, Kind::Charged, charged);
                    }
                }
            }
        }
        if !applied.is_empty() {
            self.broadcast_edits(applied);
        }
    }

    /// One block swap the circuit makes (a door panel), as a player's edit is made: logged as
    /// "circuit", sent as `CIRCUIT_PLAYER`. None when the world refuses it.
    pub(super) fn circuit_swap(&mut self, c: [i32; 3], block: u16) -> Option<Applied> {
        let old = self.world.edit(c, block).ok()?;
        self.flora.invalidate_column(c[0], c[2]);
        self.seq += 1;
        self.log.push((self.seq, now_unix(), "circuit".into(), None, c, old, block));
        self.reactions.wake(c);
        self.water_wake(c);
        self.dirty.insert(ChunkKey::of(c));
        self.light_queue_edit(c);
        let now_secs = self.started.elapsed().as_secs_f64();
        self.far.edit(c, |k| self.world.get(k), &self.cfg.far_classes, now_secs);
        self.snap_changed.insert(vox_format::zone_of(ChunkKey::of(c)));
        Some(Applied { seq: self.seq, player: wire::CIRCUIT_PLAYER, id: 0, cell: c, block })
    }

    /// The cells the circuit tick lists: sources and generators (on while their block is their
    /// part), the logic parts (a clock of inverters runs with no source), the sinks that are door
    /// panels, the plates and pressed buttons (with the id they swap to), and the sensors (listed
    /// by the caller only while a player is near). Every list is sorted, so the solve does not
    /// depend on the order of the chunks.
    pub(super) fn circuit_parts(&self) -> CircuitScan {
        let mut sources = Vec::new();
        let mut sinks = Vec::new();
        let mut plates = Vec::new();
        let mut buttons = Vec::new();
        let mut sensors = Vec::new();
        let size = vox_core::world::CHUNK;
        // the ids worth a look: the circuit parts, plates and buttons. A chunk whose palette has none
        // is skipped whole, and a cell is looked up only when its id is one. Without this every cell
        // of every chunk was read each tick: on a planet tile (about 17,000 chunks) a tick took longer
        // than the tick, so the world thread never caught up and its host stopped answering
        let mut wanted = vec![false; self.cfg.palette.len() + 1];
        for id in self.circuit_scan.iter().copied().chain(self.presses.ids()) {
            if let Some(w) = wanted.get_mut(usize::from(id)) {
                *w = true;
            }
        }
        let wanted_id = |id: u16| wanted.get(usize::from(id)).copied().unwrap_or(false);
        for key in self.world.chunk_keys() {
            let Some(chunk) = self.world.chunk(key) else {
                continue;
            };
            if chunk.is_empty() || !chunk.palette().any(wanted_id) {
                continue;
            }
            let origin = key.origin();
            for dy in 0..size {
                for dz in 0..size {
                    for dx in 0..size {
                        let c = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                        let block = chunk.get(c);
                        if !wanted_id(block) {
                            continue;
                        }
                        if let Some((pressed, other)) = self.presses.plate(block) {
                            plates.push((c, pressed, other));
                        }
                        if let Some(up) = self.presses.button_up(block) {
                            buttons.push((c, up));
                        }
                        let Some(part) = self.circuit_rules.part(block) else {
                            continue;
                        };
                        match part.kind {
                            circuit::PartKind::Sink => {
                                let door = usize::from(block)
                                    .checked_sub(1)
                                    .and_then(|i| self.cfg.palette.get(i))
                                    .is_some_and(|n| works::panel_open(n).is_some());
                                if door {
                                    sinks.push(c);
                                }
                            }
                            circuit::PartKind::Sensor => sensors.push(c),
                            circuit::PartKind::Conductor => {}
                            _ => sources.push(c),
                        }
                    }
                }
            }
        }
        sources.sort_unstable();
        sinks.sort_unstable();
        plates.sort_unstable_by_key(|p| p.0);
        buttons.sort_unstable_by_key(|b| b.0);
        sensors.sort_unstable();
        CircuitScan { sources, sinks, plates, buttons, sensors }
    }

    /// Light `cell` (a block, or a plant's anchor) with `value` as its `Burning` state. The snow on
    /// it goes too: a burning block holds none (docs/design/block-state.md §2). False when the
    /// state was refused, as `set_cell_state` is.
    pub(super) fn kindle(&mut self, cell: vox_core::world::Cell, value: u16) -> bool {
        if !self.set_cell_state(cell, Kind::Burning, value) {
            return false;
        }
        self.set_cell_state(cell, Kind::Snow, 0);
        true
    }

    /// The snow's tick (docs/design/block-state.md §2): the sweep reads a few chunks (snow.rs) and
    /// returns the depths that changed, which are applied as `Snow` states. A world with no weather
    /// (and no test air) has no snow to make or melt, so it does nothing.
    pub(super) fn snow_one(&mut self, tick: u64) {
        if self.weather.is_none() && self.sim_env_override.is_none() {
            return;
        }
        self.sim_expose.clear();
        let changes = {
            let world = &self.world;
            let weather = self.weather.as_ref();
            let (over, block_size) = (self.sim_env_override, self.cfg.block_size);
            let mut env = |k: ChunkKey| env_at(weather, over, k, block_size);
            // the same exposure cache as fire's, cleared above: a column is scanned once a tick
            let expose = &mut self.sim_expose;
            let mut exposed = |c: vox_core::world::Cell| sim::exposed_in(world, c, expose);
            self.snow.step(world, &self.rules, &mut self.flora, &self.cfg.palette, tick, self.sim_seed, &mut env, &mut exposed)
        };
        let mut refused = 0usize;
        for (cell, depth) in changes {
            // a full chunk refuses its new snow: the cell keeps what it had, and the sweep tries
            // again when it next reads the chunk
            if !self.set_cell_state(cell, Kind::Snow, depth) {
                refused += 1;
            }
        }
        if refused > 0 && tick.saturating_sub(self.snow_logged_at) >= 120 {
            self.snow_logged_at = tick;
            tracing::warn!("{}: snow: {refused} change(s) refused at tick {tick} (a full chunk)", self.cfg.name);
        }
    }

    /// Light the burnable blocks on the six faces of a placed `fire` block, for an igniter who may
    /// build in them (`may_burn`). Only the states are set here; the first changes come on the
    /// next tick. A player's edit calls this, and so do the tests.
    pub(crate) fn ignite_around(&mut self, cell: [i32; 3], account: Option<u64>) {
        if !self.cfg.fire || !sim_switches(&self.applied).fire {
            return;
        }
        for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
            let nb = [cell[0] + d[0], cell[1] + d[1], cell[2] + d[2]];
            if !may_burn(&self.plots, nb, account) {
                continue;
            }
            let Some(sim::Change::Burning { cell: at, value }) = self.fire.ignite(nb, account, &self.world, &self.rules, self.sim_tick, self.sim_seed) else {
                continue;
            };
            if !self.kindle(at, value) {
                self.fire.forget(at);
            }
        }
        // the grown plants that touch the fire block light too, at their anchors (the plot rule is
        // checked there, and a charred plant does not catch: `ignite_plant` refuses it)
        let anchors = {
            let skips = self.rules.root_skips();
            self.flora.plants_touching(cell, &self.world, &self.cfg.palette, &skips)
        };
        for anchor in anchors {
            if !may_burn(&self.plots, anchor, account) {
                continue;
            }
            let burn = {
                let skips = self.rules.root_skips();
                self.flora.plant_at_anchor(anchor, &self.world, &self.cfg.palette, &skips).and_then(|p| sim::plant_burn(p.species))
            };
            let Some(burn) = burn else { continue };
            let Some(sim::Change::Burning { cell: at, value }) = self.fire.ignite_plant(anchor, account, &self.world, &self.rules, burn, self.sim_tick, self.sim_seed) else {
                continue;
            };
            if !self.kindle(at, value) {
                self.fire.forget(at);
            }
        }
    }

    /// The lightning over a planet tile's centre now, in strikes per km² a minute; None when this
    /// world is not a planet's tile, or its air has no forcing (only a planet tile's air has one).
    pub(super) fn tile_lightning(&self) -> Option<f32> {
        let tile = self.cfg.tile.as_ref().filter(|t| t.planet.is_some())?;
        let w = self.weather.as_ref()?;
        let f = w.forcing.as_ref()?;
        // a tile's own cells are centred on 0, so its centre is map (at * TILE, at * TILE)
        let centre = tile.at.map(|v| v.saturating_mul(vox_core::terrain::TILE));
        Some(f.sky.sky(centre[0], centre[1], f.t0 + w.time).lightning)
    }

    /// One second of lightning on a planet tile (`docs/design/planet.md`, "Severe weather in the
    /// game"; ADR 0008 decision 9). The expected strikes a second are the sky's lightning times the
    /// tile's area, at most `MAX_STRIKES`. Each strike lands on a seeded column in the tile's bounds,
    /// on its top block. A block that burns is lit with no starter, by the fire's own rules, and only
    /// where the plot rule lets anyone burn (`may_burn` with no account): a plot never burns from
    /// lightning. Runs only with fire and weather on.
    pub(super) fn lightning_one(&mut self, tick: u64) {
        if !tick.is_multiple_of(LIGHTNING_EVERY) {
            return;
        }
        let Some(lightning) = self.tile_lightning() else { return };
        let side_km = f64::from(vox_core::terrain::TILE) * f64::from(vox_core::BLOCK_M) / 1000.0;
        // `max` takes the other value for a NaN, so a NaN reading is no lightning
        let per_second = f64::from(lightning.max(0.0)) * side_km * side_km / 60.0;
        let (lo, hi) = (self.world.bounds.lo, self.world.bounds.hi);
        let span = |a: i32, b: i32| (i64::from(b) - i64::from(a)).clamp(1, i64::from(u32::MAX)) as u32;
        let (wx, wz) = (span(lo[0], hi[0]), span(lo[2], hi[2]));
        let seed = self.sim_seed;
        for strike in 0..MAX_STRIKES {
            // strike k happens with the part of a whole strike that is left over after k strikes
            let chance = (per_second - f64::from(strike)).clamp(0.0, 1.0);
            // compared with a 32-bit roll, so a chance far below one in 65,536 a second can still strike
            if u64::from(lightning_roll(seed, tick, strike, SALT_STRIKE)) >= (chance * 4_294_967_296.0) as u64 {
                continue;
            }
            let x = lo[0].saturating_add((lightning_roll(seed, tick, strike, SALT_COL_X) % wx) as i32);
            let z = lo[2].saturating_add((lightning_roll(seed, tick, strike, SALT_COL_Z) % wz) as i32);
            let Some(top) = self.world.ground(x, z, hi[1].saturating_sub(1)) else { continue };
            let cell = [x, top - 1, z];
            if may_burn(&self.plots, cell, None)
                && let Some(sim::Change::Burning { cell: at, value }) = self.fire.ignite(cell, None, &self.world, &self.rules, tick, seed)
                && !self.kindle(at, value)
            {
                self.fire.forget(at);
            }
            self.tell_struck(cell, tick);
        }
    }

    /// Tells each player within `LIGHTNING_NEAR` of a strike at `cell` that lightning struck nearby,
    /// at most once every `LIGHTNING_TELL_TICKS` ticks each: a storm strikes often, and one line
    /// each time would flood the chat.
    pub(super) fn tell_struck(&mut self, cell: [i32; 3], tick: u64) {
        let c = cell.map(|v| v as f32 + 0.5);
        let near = self.blocks(LIGHTNING_NEAR_M);
        for p in self.players.values_mut() {
            // a witness is not struck-warned: it is not in the world's game (witness.md section 3)
            if p.witness {
                continue;
            }
            let Some(at) = p.at else { continue };
            let d2: f32 = (0..3).map(|i| (at[i] - c[i]).powi(2)).sum();
            if d2 > near * near || p.struck_told.is_some_and(|t| tick.saturating_sub(t) < LIGHTNING_TELL_TICKS) {
                continue;
            }
            p.struck_told = Some(tick);
            let _ = Self::send_to(&p.tx, &ToClient::Notice { text: "Lightning struck nearby".into() });
        }
    }

    pub(crate) fn send_weather(&mut self) {
        self.keyframe_at = Instant::now();
        let Some(w) = &self.weather else { return };
        let m = ToClient::Weather(Box::new(w.keyframe()));
        self.broadcast(&m, None);
    }
}
